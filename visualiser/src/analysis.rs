//! Variable-Q spectrum of the most recent audio: 36 bins per octave over nine
//! octaves from A0, with bass windows capped at 200 ms. Every bin's window
//! ends at the newest sample, so nothing waits on the long bass windows.

pub use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

pub const F_MIN: f32 = 27.5;
pub const OCTAVES: usize = 9;
pub const BINS_PER_OCTAVE: usize = 36;
pub const N_BINS: usize = OCTAVES * BINS_PER_OCTAVE;
pub const SILENCE_DB: f32 = -140.0;

struct Group {
    n: usize,
    fft: Arc<dyn Fft<f32>>,
    buf: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

struct Bin {
    group: usize,
    first: usize,
    kernel: Vec<Complex32>,
}

pub struct Vqt {
    pub sample_rate: u32,
    /// Samples needed by the longest window.
    pub max_n: usize,
    /// Longest analysis window in seconds; bass bins that want more are capped here.
    pub max_window_s: f32,
    /// Window length as a fraction of what full pitch detail needs (1 = full
    /// detail, 0.25 = four times quicker and four times blurrier).
    pub detail: f32,
    /// How many bins wide each bin's response is: 1 where the window is as
    /// long as the pitch resolution needs, more where it has been shortened.
    pub blur: Vec<f32>,
    /// The part of `blur` caused by the bass window cap alone.
    pub cap_blur: Vec<f32>,
    groups: Vec<Group>,
    bins: Vec<Bin>,
}

impl Vqt {
    pub fn new(sample_rate: u32, max_window_s: f32, detail: f32) -> Self {
        let sr = sample_rate as f64;
        let mut blur = Vec::with_capacity(N_BINS);
        let mut cap_blur = Vec::with_capacity(N_BINS);
        let q = 1.0 / (2f64.powf(1.0 / BINS_PER_OCTAVE as f64) - 1.0);
        let mut planner = FftPlanner::<f32>::new();
        let mut groups: Vec<Group> = Vec::new();
        let mut bins = Vec::with_capacity(N_BINS);

        for b in 0..N_BINS {
            let f = F_MIN as f64 * 2f64.powf(b as f64 / BINS_PER_OCTAVE as f64);
            let wanted = q * detail as f64 * sr / f;
            let len = (wanted.min(max_window_s as f64 * sr).round() as usize).max(32);
            blur.push((q * sr / f / len as f64).max(1.0) as f32);
            cap_blur.push((wanted / len as f64).max(1.0) as f32);
            let n = len.next_power_of_two();
            let group = match groups.iter().position(|g| g.n == n) {
                Some(i) => i,
                None => {
                    let fft = planner.plan_fft_forward(n);
                    let scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
                    groups.push(Group { n, fft, buf: vec![Complex32::default(); n], scratch });
                    groups.len() - 1
                }
            };

            // Hann-windowed complex tone, right-aligned in the frame and scaled
            // so a full-scale sine at the bin centre reads 0 dB.
            let window: Vec<f64> = (0..len)
                .map(|j| 0.5 - 0.5 * (std::f64::consts::TAU * j as f64 / len as f64).cos())
                .collect();
            let sum: f64 = window.iter().sum();
            let mut k = vec![Complex32::default(); n];
            for (j, w) in window.iter().enumerate() {
                let phase = std::f64::consts::TAU * f * j as f64 / sr;
                let a = 2.0 * w / sum;
                k[n - len + j] = Complex32::new((a * phase.cos()) as f32, (a * phase.sin()) as f32);
            }
            groups[group].fft.process(&mut k);

            // Keep only the part of the kernel's spectrum around the bin. At a
            // low sample rate (16 kHz from some Bluetooth headsets) the top bins
            // lie above the highest frequency the audio can hold; they get an
            // empty kernel and read as silence.
            let centre = f * n as f64 / sr;
            let margin = 4.0 * n as f64 / len as f64 + 2.0;
            let first = ((centre - margin).floor().max(0.0) as usize).min(n / 2 + 1);
            let last = ((centre + margin).ceil() as usize).min(n / 2);
            let kernel = if f < sr / 2.0 && first <= last {
                k[first..=last].iter().map(|c| c.conj() / n as f32).collect()
            } else {
                Vec::new()
            };
            bins.push(Bin { group, first, kernel });
        }

        let max_n = groups.iter().map(|g| g.n).max().unwrap_or(0);
        Self { sample_rate, max_n, max_window_s, detail, blur, cap_blur, groups, bins }
    }

    /// Level of each bin in dBFS from `samples` (newest last, at least `max_n` long).
    pub fn analyse(&mut self, samples: &[f32], out_db: &mut [f32]) {
        self.transform(samples);
        for (b, out) in out_db.iter_mut().enumerate() {
            *out = (20.0 * self.bin(b).norm().max(1e-7).log10()).max(SILENCE_DB);
        }
    }

    /// Each bin as a complex value (size and timing), for comparing channels.
    pub fn analyse_complex(&mut self, samples: &[f32], out: &mut [Complex32]) {
        self.transform(samples);
        for (b, out) in out.iter_mut().enumerate() {
            *out = self.bin(b);
        }
    }

    fn bin(&self, b: usize) -> Complex32 {
        let bin = &self.bins[b];
        let spectrum = &self.groups[bin.group].buf[bin.first..bin.first + bin.kernel.len()];
        spectrum.iter().zip(&bin.kernel).map(|(x, k)| x * k).sum()
    }

    fn transform(&mut self, samples: &[f32]) {
        for g in &mut self.groups {
            let tail = &samples[samples.len() - g.n..];
            for (c, s) in g.buf.iter_mut().zip(tail) {
                *c = Complex32::new(*s, 0.0);
            }
            g.fft.process_with_scratch(&mut g.buf, &mut g.scratch);
        }
    }
}

/// Replace each bump in the spectrum with a narrow line at its centre.
///
/// One note lights several neighbouring bins (many more where the bass window
/// cap smears it), but the centre of the bump is still the note. Each local
/// peak is located between bins and redrawn about one bin wide. `everywhere`
/// blends from the original (0) to the sharpened version (1) across the whole
/// spectrum; `bass` does the same only where the cap smears the bins.
pub fn sharpen(levels: &mut [f32], blur: &[f32], cap_blur: &[f32], bass: f32, everywhere: f32, scratch: &mut Vec<f32>) {
    if bass <= 0.0 && everywhere <= 0.0 {
        return;
    }
    let n = levels.len();
    let end = if everywhere > 0.0 {
        n
    } else {
        match cap_blur.iter().rposition(|b| *b > 1.02) {
            Some(last) => (last + 8).min(n),
            None => return,
        }
    };
    scratch.clear();
    scratch.resize(end, 0.0);

    for b in 0..end {
        let level = levels[b];
        if level <= 0.0 {
            continue;
        }
        // A peak is the highest bin within its own main lobe...
        let half = (2.0 * blur[b]).round().max(1.0) as usize;
        let (lo, hi) = (b.saturating_sub(half), (b + half).min(n - 1));
        if (lo..b).any(|i| levels[i] >= level) || (b + 1..=hi).any(|i| levels[i] > level) {
            continue;
        }
        // ...and not a side lobe of a much stronger neighbour (0.3 of the level
        // range is about 18 dB at the default 60 dB range).
        let wide = 2 * half;
        let strongest = levels[b.saturating_sub(wide)..=(b + wide).min(n - 1)].iter().copied().fold(0.0, f32::max);
        if level < strongest - 0.3 {
            continue;
        }
        // Parabola through the peak and its neighbours for the position between bins.
        let left = levels[b.saturating_sub(1)];
        let right = levels[(b + 1).min(n - 1)];
        let curve = left - 2.0 * level + right;
        let offset = if curve < 0.0 { (0.5 * (left - right) / curve).clamp(-0.5, 0.5) } else { 0.0 };
        let centre = b as f32 + offset;
        let (from, to) = (b.saturating_sub(3), (b + 3).min(end - 1));
        for (i, out) in scratch.iter_mut().enumerate().take(to + 1).skip(from) {
            let d = (i as f32 - centre) / 0.8;
            *out = out.max(level * (-0.5 * d * d).exp());
        }
    }

    for b in 0..end {
        let smeared = ((cap_blur[b] - 1.0) / 0.6).clamp(0.0, 1.0);
        levels[b] += (scratch[b] - levels[b]) * (bass * smeared).max(everywhere);
    }
}

/// Level of everything below a cutoff, measured on the waveform over a short
/// window so it reacts far faster than the bass bins of the spectrum.
pub struct BassMeter {
    sample_rate: f32,
    cutoff: f32,
    stages: [Biquad; 2],
    squares: Vec<f64>,
    pos: usize,
    sum: f64,
}

#[derive(Default, Clone, Copy)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn lowpass(&mut self, sample_rate: f32, cutoff: f32, q: f32) {
        let w = std::f32::consts::TAU * cutoff / sample_rate;
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let b1 = (1.0 - w.cos()) / a0;
        self.b = [b1 / 2.0, b1, b1 / 2.0];
        self.a = [-2.0 * w.cos() / a0, (1.0 - alpha) / a0];
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

impl BassMeter {
    /// Measurement window in seconds (1024 samples at 44.1 kHz).
    const WINDOW_S: f32 = 0.0232;

    pub fn new(sample_rate: u32) -> Self {
        let mut m = Self {
            sample_rate: sample_rate as f32,
            cutoff: 0.0,
            stages: [Biquad::default(); 2],
            squares: vec![0.0; (Self::WINDOW_S * sample_rate as f32) as usize],
            pos: 0,
            sum: 0.0,
        };
        m.set_cutoff(150.0);
        m
    }

    pub fn set_cutoff(&mut self, cutoff: f32) {
        if (cutoff - self.cutoff).abs() > 0.01 {
            self.cutoff = cutoff;
            // Fourth-order Butterworth as two second-order stages.
            self.stages[0].lowpass(self.sample_rate, cutoff, 0.541_196_1);
            self.stages[1].lowpass(self.sample_rate, cutoff, 1.306_563);
        }
    }

    /// Feed new samples; returns the current level in dBFS.
    pub fn feed(&mut self, samples: &[f32]) -> f32 {
        for &x in samples {
            let first = self.stages[0].run(x);
            let y = self.stages[1].run(first) as f64;
            self.sum += y * y - self.squares[self.pos];
            self.squares[self.pos] = y * y;
            self.pos = (self.pos + 1) % self.squares.len();
            if self.pos == 0 {
                self.sum = self.squares.iter().sum(); // stop rounding error building up
            }
        }
        let rms = (self.sum.max(0.0) / self.squares.len() as f64).sqrt() as f32;
        (20.0 * rms.max(1e-7).log10()).max(SILENCE_DB)
    }
}

/// Hears kick drums: a sustained bass note or a bass line does not set it
/// off, however loud.
///
/// It listens for the two things a kick has together and a bass note lacks:
/// the low end jumping above where it has just been, and the top of the
/// spectrum jumping in the same instant (the click of the beater). Each bin
/// of a short spectrum is compared with what it has been over the last few
/// frames, so a note that is being held counts for nothing. Nothing is
/// predicted from the tempo: when the kicks stop, so do the hits.
pub struct KickDetector {
    hop: usize,
    hop_s: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    buf: Vec<Complex32>,
    scratch: Vec<Complex32>,
    /// The newest samples, one window's worth, and where the next one goes.
    recent: Vec<f32>,
    pos: usize,
    /// Samples taken in since the last frame.
    waiting: usize,
    /// Bins the kick's body is looked for in, and the bins higher up that
    /// its click is looked for in.
    low: std::ops::Range<usize>,
    wide: std::ops::Range<usize>,
    /// Size of every bin in each of the last `Self::FRAMES` frames.
    history: Vec<f32>,
    /// The loudest any bin has been lately, falling away slowly. Everything
    /// is measured against it, so quiet and loud music are heard alike.
    loudest: f32,
    slot: usize,
    frames: usize,
    /// The detection value over the last half second, and room to sort it in.
    values: Vec<f32>,
    value_slot: usize,
    sorted: Vec<f32>,
    /// The largest detection value lately, falling away over seconds.
    largest: f32,
    /// Whether the detection value has dropped back since the last hit.
    armed: bool,
    since_hit_s: f32,
    /// How many kicks have been heard.
    pub hits: u64,
}

impl KickDetector {
    /// Window in seconds (1024 samples at 48 kHz); a frame is taken every quarter of it.
    const WINDOW_S: f32 = 0.0213;
    /// Frames each bin is compared with (about 48 ms).
    const FRAMES: usize = 9;
    /// How long the detection value's own median is taken over.
    const MEDIAN_S: f32 = 0.5;
    /// Where the kick's body and its click are looked for, in Hz. The click
    /// band starts above the harmonics of a bass note.
    const BODY_HZ: (f32, f32) = (30.0, 150.0);
    const CLICK_HZ: (f32, f32) = (2000.0, 8000.0);
    /// Levels are compressed as ln(1 + gain x level), the loudest bin lately
    /// being 1. The body is compressed lightly, so a kick landing on a loud
    /// bass note still counts for more than a quiet note starting from
    /// silence; the click is compressed hard, so it shows through a busy mix.
    const BODY_GAIN: f32 = 20.0;
    const CLICK_GAIN: f32 = 600.0;
    /// How long the loudest bin lately takes to fade, and the least it can
    /// be (-60 dBFS), so that near silence is not turned up into music.
    const LOUDEST_FALL_S: f32 = 10.0;
    const LOUDEST_FLOOR: f32 = 0.001;
    /// How far a bin must rise above its median to count towards the click.
    const CLICK_RISE: f32 = 0.5;
    /// Hits are sized against the largest lately, which fades over this long.
    const LARGEST_FALL_S: f32 = 6.0;
    const LARGEST_FLOOR: f32 = 0.5;
    /// A hit must stand this far above the usual detection value, and be
    /// this large a share of the largest lately, at the middle sensitivity.
    const OVER_MEDIAN: f32 = 2.0;
    const SHARE_OF_LARGEST: f32 = 0.2;
    /// A hit goes on growing for this long after it is first heard.
    const ATTACK_S: f32 = 0.025;

    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate as f32;
        let n = ((Self::WINDOW_S * sr) as usize).next_power_of_two().max(64);
        let hop = n / 4;
        let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
        // A lopsided window, rising over three quarters of its length and
        // falling over the last, so the newest sound counts soonest. Scaled so
        // a full-scale sine reads 1.
        let rise = n - hop;
        let window: Vec<f32> = (0..n)
            .map(|j| {
                let along = if j < rise { j as f32 / rise as f32 } else { (n - j) as f32 / (n - rise) as f32 };
                0.5 - 0.5 * (std::f32::consts::PI * along).cos()
            })
            .collect();
        let sum: f32 = window.iter().sum();
        let bin = |hz: f32| ((hz * n as f32 / sr) as usize).min(n / 2 - 1);
        let low = bin(Self::BODY_HZ.0) + 1..bin(Self::BODY_HZ.1) + 1;
        let wide = bin(Self::CLICK_HZ.0).max(low.end)..bin(Self::CLICK_HZ.1).max(low.end + 1);
        let values = vec![0.0; (Self::MEDIAN_S * sr / hop as f32) as usize];
        Self {
            hop,
            hop_s: hop as f32 / sr,
            scratch: vec![Complex32::default(); fft.get_inplace_scratch_len()],
            fft,
            window: window.iter().map(|w| 2.0 * w / sum).collect(),
            buf: vec![Complex32::default(); n],
            recent: vec![0.0; n],
            pos: 0,
            waiting: 0,
            history: vec![0.0; Self::FRAMES * wide.end],
            loudest: Self::LOUDEST_FLOOR,
            low,
            wide,
            slot: 0,
            frames: 0,
            sorted: Vec::with_capacity(values.len()),
            values,
            value_slot: 0,
            largest: Self::LARGEST_FLOOR,
            armed: true,
            since_hit_s: f32::MAX,
            hits: 0,
        }
    }

    /// Feed new samples. Returns how hard a kick is landing in them, 0 to 1
    /// against the hardest lately, or 0 if none is. `sensitivity` runs from
    /// 0 (only the hardest kicks) to 1 (anything like one); a new hit is not
    /// counted within `min_interval_s` of the last.
    pub fn feed(&mut self, samples: &[f32], sensitivity: f32, min_interval_s: f32) -> f32 {
        let mut strength: f32 = 0.0;
        for &x in samples {
            self.recent[self.pos] = x;
            self.pos = (self.pos + 1) % self.recent.len();
            self.waiting += 1;
            if self.waiting == self.hop {
                self.waiting = 0;
                strength = strength.max(self.frame(sensitivity, min_interval_s));
            }
        }
        strength
    }

    /// Take in one frame ending at the newest sample.
    fn frame(&mut self, sensitivity: f32, min_interval_s: f32) -> f32 {
        let n = self.recent.len();
        for (j, (c, w)) in self.buf.iter_mut().zip(&self.window).enumerate() {
            *c = Complex32::new(self.recent[(self.pos + j) % n] * w, 0.0);
        }
        self.fft.process_with_scratch(&mut self.buf, &mut self.scratch);

        let bins = self.wide.end;
        let used = |b: &usize| self.low.contains(b) || self.wide.contains(b);
        let peak = (0..bins).filter(used).map(|b| self.buf[b].norm()).fold(0.0, f32::max);
        self.loudest = (self.loudest * (-self.hop_s / Self::LOUDEST_FALL_S).exp()).max(peak).max(Self::LOUDEST_FLOOR);

        // How far each bin stands above where it has been over the last few
        // frames: for the body, the most it has been, since a low note
        // wavers within a window this short; for the click, its median.
        let full = self.frames >= Self::FRAMES;
        let (mut body, mut risen) = (0.0, 0usize);
        let mut past = [0.0f32; Self::FRAMES];
        for b in (0..bins).filter(used) {
            let size = self.buf[b].norm();
            for (f, p) in past.iter_mut().enumerate() {
                *p = self.history[f * bins + b];
            }
            self.history[self.slot * bins + b] = size;
            if !full {
                continue;
            }
            if self.low.contains(&b) {
                let level = |size: f32| (Self::BODY_GAIN * size / self.loudest).ln_1p();
                body += (level(size) - level(past.iter().copied().fold(0.0, f32::max))).max(0.0);
            } else {
                let level = |size: f32| (Self::CLICK_GAIN * size / self.loudest).ln_1p();
                risen += (level(size) - level(median(&mut past)) > Self::CLICK_RISE) as usize;
            }
        }
        self.slot = (self.slot + 1) % Self::FRAMES;
        self.frames += 1;
        let value = body * risen as f32 / self.wide.len() as f32;

        // A hit stands well above both the usual value and a share of the largest lately.
        self.sorted.clear();
        self.sorted.extend_from_slice(&self.values);
        let usual = median(&mut self.sorted);
        let scale = 8f32.powf(0.5 - sensitivity.clamp(0.0, 1.0));
        let threshold = scale * (Self::OVER_MEDIAN * usual + Self::SHARE_OF_LARGEST * self.largest);
        self.values[self.value_slot] = value;
        self.value_slot = (self.value_slot + 1) % self.values.len();
        self.largest = (self.largest * (-self.hop_s / Self::LARGEST_FALL_S).exp()).max(value).max(Self::LARGEST_FLOOR);
        self.since_hit_s += self.hop_s;

        if value <= threshold {
            self.armed = true;
            return 0.0;
        }
        // Fire as soon as the value crosses, without waiting for its peak;
        // the frames just after may raise the strength as the kick comes in.
        if self.armed && self.since_hit_s >= min_interval_s {
            self.armed = false;
            self.since_hit_s = 0.0;
            self.hits += 1;
        }
        // The square root evens out kicks that are alike to the ear but land
        // differently against the bass under them.
        if self.since_hit_s <= Self::ATTACK_S { (value / self.largest).min(1.0).sqrt() } else { 0.0 }
    }
}

/// The middle value of a short list, which it reorders.
fn median(values: &mut [f32]) -> f32 {
    let mid = values.len() / 2;
    *values.select_nth_unstable_by(mid, f32::total_cmp).1
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEAT_S: f32 = 0.5;

    /// Repeatable noise in -1..1.
    struct Noise(u32);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / 8_388_608.0 - 1.0
        }
    }

    /// Add a kick at `at_s`: a tone falling from 150 to 50 Hz that dies away
    /// quickly, with a 3 ms click on the front.
    fn add_kick(out: &mut [f32], sr: u32, at_s: f32, level: f32) {
        let start = (at_s * sr as f32) as usize;
        let mut noise = Noise(start as u32 | 1);
        let mut phase = 0.0f32;
        for i in 0..(0.3 * sr as f32) as usize {
            let Some(o) = out.get_mut(start + i) else { break };
            let t = i as f32 / sr as f32;
            phase += std::f32::consts::TAU * (50.0 + 100.0 * (-t / 0.03).exp()) / sr as f32;
            *o += level * (t / 0.001).min(1.0) * (-t / 0.08).exp() * phase.sin();
            if t < 0.003 {
                *o += level * 0.3 * (1.0 - t / 0.003) * noise.next();
            }
        }
    }

    /// Add a burst of noise that dies away over `fade_s`: a hi-hat, or with
    /// `tone_hz` a snare, which has a pitched body as well.
    fn add_burst(out: &mut [f32], sr: u32, at_s: f32, level: f32, fade_s: f32, tone_hz: Option<f32>) {
        let start = (at_s * sr as f32) as usize;
        let mut noise = Noise(start as u32 | 1);
        let mut last = 0.0;
        for i in 0..(6.0 * fade_s * sr as f32) as usize {
            let Some(o) = out.get_mut(start + i) else { break };
            let t = i as f32 / sr as f32;
            let white = noise.next();
            // The difference between neighbouring samples keeps only the top end.
            let hiss = 0.5 * (white - last);
            last = white;
            let tone = tone_hz.map_or(0.0, |f| (std::f32::consts::TAU * f * t).sin());
            *o += level * (-t / fade_s).exp() * (hiss + tone);
        }
    }

    /// A bass line whose note changes every half beat. `held` runs each note
    /// into the next; otherwise every note is plucked and dies away.
    fn bass_line(sr: u32, seconds: f32, level: f32, held: bool) -> Vec<f32> {
        const NOTES: [f32; 8] = [55.0, 65.41, 49.0, 73.42, 55.0, 82.41, 61.74, 43.65];
        let note_s = BEAT_S / 2.0;
        let mut phase = 0.0f32;
        (0..(seconds * sr as f32) as usize)
            .map(|i| {
                let t = i as f32 / sr as f32;
                let note = (t / note_s) as usize;
                let into = t - note as f32 * note_s;
                // Held notes slide to the next pitch over 10 ms.
                let from = NOTES[(note + NOTES.len() - 1) % NOTES.len()];
                let glide = if held { (into / 0.01).min(1.0) } else { 1.0 };
                let f = from + (NOTES[note % NOTES.len()] - from) * glide;
                phase = (phase + std::f32::consts::TAU * f / sr as f32) % std::f32::consts::TAU;
                let shape = if held { 1.0 } else { (0.5 - 0.5 * (std::f32::consts::PI * (into / 0.005).min(1.0)).cos()) * (-into / 0.05).exp() };
                // A fundamental with a few harmonics, like a bass guitar or a soft synth.
                let tone: f32 = (1..=8).map(|h| (phase * h as f32).sin() * if h == 1 { 1.0 } else { 2.0 / (h * h) as f32 }).sum();
                level * shape * tone
            })
            .collect()
    }

    /// Kicks on every beat from a quarter of a second in until `until_s`,
    /// each a little off the grid so they fall differently against the frames.
    fn kick_times(until_s: f32) -> Vec<f32> {
        (0..).map(|k| 0.25 + k as f32 * BEAT_S + 0.0013 * (k % 5) as f32).take_while(|t| *t < until_s).collect()
    }

    fn with_kicks(mut signal: Vec<f32>, sr: u32, kicks: &[f32], level: f32) -> Vec<f32> {
        for at in kicks {
            add_kick(&mut signal, sr, *at, level);
        }
        signal
    }

    /// Kicks, a held bass line, hi-hats on every quarter beat (louder off the
    /// beat), a snare on every other kick, and a steady wash of mid and
    /// treble under it all, like pads and reverb.
    fn busy_mix(sr: u32, seconds: f32, kicks: &[f32], snare: f32) -> Vec<f32> {
        let mut noise = Noise(7);
        let mut signal = with_kicks(bass_line(sr, seconds, 0.3, true), sr, kicks, 0.6);
        signal.iter_mut().for_each(|s| *s += 0.03 * noise.next());
        for step in 0..(seconds / BEAT_S * 4.0) as usize - 1 {
            let at = 0.25 + step as f32 * BEAT_S / 4.0;
            add_burst(&mut signal, sr, at, if step % 4 == 2 { 0.2 } else { 0.08 }, 0.012, None);
            if step % 8 == 4 && snare > 0.0 {
                add_burst(&mut signal, sr, at, snare, 0.05, Some(190.0));
            }
        }
        signal
    }

    /// When each hit was reported, in seconds, feeding a little at a time.
    fn hits(signal: &[f32], sr: u32, min_interval_s: f32) -> Vec<f32> {
        let mut detector = KickDetector::new(sr);
        let mut times = Vec::new();
        let mut at = 0;
        for chunk in signal.chunks(32) {
            let before = detector.hits;
            let strength = detector.feed(chunk, 0.5, min_interval_s);
            at += chunk.len();
            if detector.hits > before {
                assert!(strength > 0.0 && strength <= 1.0);
                times.push(at as f32 / sr as f32);
            }
        }
        times
    }

    /// Every kick is heard within 15 ms, and nothing else is.
    fn assert_only_kicks(heard: &[f32], kicks: &[f32]) {
        for kick in kicks {
            assert!(heard.iter().any(|t| (0.0..=0.015).contains(&(t - kick))), "kick at {kick} s missed; heard {heard:?}");
        }
        assert_eq!(heard.len(), kicks.len(), "extra hits: heard {heard:?}, kicks {kicks:?}");
    }

    #[test]
    fn kicks_over_a_held_bass_line() {
        for sr in [44_100, 48_000, 96_000] {
            let kicks = kick_times(7.9);
            let signal = with_kicks(bass_line(sr, 8.0, 0.3, true), sr, &kicks, 0.6);
            assert_only_kicks(&hits(&signal, sr, 0.1), &kicks);
        }
    }

    #[test]
    fn kicks_over_a_plucked_bass_line() {
        let kicks = kick_times(7.9);
        let signal = with_kicks(bass_line(48_000, 8.0, 0.3, false), 48_000, &kicks, 0.6);
        assert_only_kicks(&hits(&signal, 48_000, 0.1), &kicks);
    }

    #[test]
    fn quiet_music_works_the_same() {
        let kicks = kick_times(7.9);
        let signal = with_kicks(bass_line(48_000, 8.0, 0.03, true), 48_000, &kicks, 0.06);
        assert_only_kicks(&hits(&signal, 48_000, 0.1), &kicks);
    }

    #[test]
    fn a_bass_line_alone_is_not_a_kick() {
        for held in [true, false] {
            let heard = hits(&bass_line(48_000, 8.0, 0.5, held), 48_000, 0.1);
            assert!(heard.is_empty(), "held {held}: heard {heard:?}");
        }
    }

    #[test]
    fn hits_stop_when_the_kicks_do() {
        for held in [true, false] {
            let kicks = kick_times(4.0);
            let signal = with_kicks(bass_line(48_000, 14.0, 0.3, held), 48_000, &kicks, 0.6);
            assert_only_kicks(&hits(&signal, 48_000, 0.1), &kicks);
        }
    }

    #[test]
    fn hats_and_snares_are_not_kicks() {
        let kicks = kick_times(7.9);
        assert_only_kicks(&hits(&busy_mix(48_000, 8.0, &kicks, 0.15), 48_000, 0.1), &kicks);
        // Nor do the hats and the bass when the drums drop out.
        let kicks = kick_times(4.0);
        assert_only_kicks(&hits(&busy_mix(48_000, 14.0, &kicks, 0.0), 48_000, 0.1), &kicks);
    }

    /// Some Bluetooth headsets run at 16 kHz (or lower), where the top bins
    /// lie above the highest frequency the audio can hold. Those read as
    /// silence and the rest still find their tones.
    #[test]
    fn low_sample_rates_work() {
        for sr in [8_000, 11_025, 16_000, 22_050, 24_000] {
            for detail in [0.25, 1.0] {
                let mut vqt = Vqt::new(sr, 0.2, detail);
                let tone_hz = 440.0;
                let samples: Vec<f32> =
                    (0..vqt.max_n).map(|i| (std::f32::consts::TAU * tone_hz * i as f32 / sr as f32).sin()).collect();
                let mut db = vec![0.0; N_BINS];
                vqt.analyse(&samples, &mut db);
                assert!(db.iter().all(|d| d.is_finite()), "{sr} Hz: {db:?}");
                let loudest = (0..N_BINS).max_by(|a, b| db[*a].total_cmp(&db[*b])).unwrap();
                let a4 = 4 * BINS_PER_OCTAVE; // 440 Hz is four octaves above A0.
                assert!(loudest.abs_diff(a4) <= 1, "{sr} Hz: loudest bin {loudest}, expected {a4}");
                assert!(db[a4] > -1.0, "{sr} Hz: {} dB at the tone", db[a4]);
                let nyquist_bin = ((sr as f32 / 2.0 / F_MIN).log2() * BINS_PER_OCTAVE as f32).ceil() as usize;
                assert!(db[nyquist_bin.min(N_BINS)..].iter().all(|d| *d == SILENCE_DB), "{sr} Hz: bins above the top aren't silent");
            }
        }
        // Kicks are still found at 16 kHz, a few milliseconds later than at
        // 48 kHz because the detector's window is relatively longer there.
        let kicks = kick_times(7.9);
        let signal = with_kicks(bass_line(16_000, 8.0, 0.3, true), 16_000, &kicks, 0.6);
        let heard = hits(&signal, 16_000, 0.1);
        for kick in &kicks {
            assert!(heard.iter().any(|t| (0.0..=0.025).contains(&(t - kick))), "kick at {kick} s missed; heard {heard:?}");
        }
        assert_eq!(heard.len(), kicks.len(), "extra hits: heard {heard:?}, kicks {kicks:?}");
    }

    #[test]
    fn minimum_interval_holds_back_a_second_hit() {
        let sr = 48_000;
        let signal = with_kicks(vec![0.0; sr as usize], sr, &[0.3, 0.45], 0.6);
        assert_eq!(hits(&signal, sr, 0.2).len(), 1);
        assert_eq!(hits(&signal, sr, 0.1).len(), 2);
    }
}

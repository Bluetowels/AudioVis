//! Follows the song's tempo, so the bass effect can fire on the beat.
//!
//! Onsets are measured in four bands, the tempo is found by autocorrelating
//! the last few seconds of them, and a beat clock locked to that tempo is
//! pulled into line with where the onsets actually land.

use rustfft::{Fft, FftPlanner, num_complex::Complex};
use std::f64::consts::TAU;
use std::sync::Arc;

/// What the tracker has found so far, for the panel.
#[derive(Debug, Clone, Copy, Default)]
pub struct BpmSnapshot {
    /// Current tracked tempo in beats per minute (0.0 while listening / unlocked).
    pub bpm: f32,
    /// Tempo lock confidence in 0.0..=1.0.
    pub confidence: f32,
    /// True once tempo confidence is high enough for a stable lock.
    pub locked: bool,
}

/// Real-time multi-band spectral flux BPM tracker with harmonic comb autocorrelation
/// and phase-locked beat oscillator.
pub struct BpmTracker {
    n: usize,
    hop: usize,
    hop_s: f64,
    hop_rate: f64,
    window: Vec<f32>,
    fft: Arc<dyn Fft<f32>>,
    fft_buf: Vec<Complex<f32>>,
    fft_scratch: Vec<Complex<f32>>,

    // 4 perceptual onset band bin ranges
    bands: [(usize, usize); 4],

    // Rolling audio frame buffer
    ring: Vec<f32>,
    ring_pos: usize,
    samples_since_hop: usize,

    // Onset flux state (dual-envelope per band suppresses polyphonic chord beating)
    loudest: f64,
    rms_env: f64,
    fast_log_e: [f64; 4],
    slow_log_e: [f64; 4],
    env_init: bool,
    flux_mean: f64,
    low_flux_mean: f64,
    onset_peak_env: f64,

    // 6-second onset strength history at full hop rate (~187.5 Hz at 48 kHz)
    onset_buf: Vec<f32>,
    low_onset_buf: Vec<f32>,
    buf_pos: usize,
    buf_filled: usize,

    // Tempo estimation scratch & cadence
    hops_since_est: usize,
    est_interval_hops: usize,
    ds_buf: Vec<f32>,
    acf_buf: Vec<f32>,

    // Tempo hysteresis & lock state
    locked_bpm: f64,
    candidate_bpm: f64,
    candidate_age_s: f64,
    confidence: f64,
    silent_s: f64,

    // Phase-locked beat oscillator
    phase: f64,
    beat_accum: f64,
    last_scaled_step: i64,
}

impl BpmTracker {
    const MIN_BPM: f64 = 60.0;
    const MAX_BPM: f64 = 190.0;
    const PRIOR_CENTER_BPM: f64 = 124.0;
    const PRIOR_SIGMA_OCT: f64 = 0.72;
    const HISTORY_S: f64 = 6.0;
    const BAND_WEIGHTS: [f64; 4] = [2.5, 1.1, 0.7, 0.5];
    const LOCK_CONFIDENCE: f64 = 0.32;

    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8000);
        let n = ((0.0213 * sr as f64).ceil() as usize)
            .next_power_of_two()
            .max(64);
        let hop = (n / 4).max(1);
        let hop_s = hop as f64 / sr as f64;
        let hop_rate = 1.0 / hop_s;

        // Hann window normalized to 2 / sum(w)
        let mut raw_w = vec![0.0f64; n];
        let mut sum_w = 0.0f64;
        for j in 0..n {
            let w = 0.5 - 0.5 * (TAU * j as f64 / n as f64).cos();
            raw_w[j] = w;
            sum_w += w;
        }
        let scale = if sum_w > 0.0 { 2.0 / sum_w } else { 0.0 };
        let window: Vec<f32> = raw_w.into_iter().map(|w| (w * scale) as f32).collect();

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let scratch_len = fft.get_inplace_scratch_len();

        let bin = |hz: f64| -> usize {
            ((hz * n as f64 / sr as f64).round() as usize).clamp(1, n / 2)
        };
        let b0_s = bin(30.0);
        let b0_e = bin(160.0).max(b0_s + 1).min(n / 2);
        let b1_s = b0_e;
        let b1_e = bin(600.0).max(b1_s + 1).min(n / 2);
        let b2_s = b1_e;
        let b2_e = bin(2200.0).max(b2_s + 1).min(n / 2);
        let b3_s = b2_e;
        let b3_e = bin(8000.0).max(b3_s + 1).min(n / 2);

        let buf_len = ((Self::HISTORY_S * hop_rate).round() as usize).max(256);
        let est_interval_hops = ((0.10 * hop_rate).round() as usize).max(4);
        let ds_cap = buf_len / 2 + 2;

        Self {
            n,
            hop,
            hop_s,
            hop_rate,
            window,
            fft,
            fft_buf: vec![Complex::new(0.0, 0.0); n],
            fft_scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            bands: [(b0_s, b0_e), (b1_s, b1_e), (b2_s, b2_e), (b3_s, b3_e)],
            ring: vec![0.0; n],
            ring_pos: 0,
            samples_since_hop: 0,
            loudest: 1e-3,
            rms_env: 0.0,
            fast_log_e: [0.0; 4],
            slow_log_e: [0.0; 4],
            env_init: false,
            flux_mean: 0.0,
            low_flux_mean: 0.0,
            onset_peak_env: 0.1,
            onset_buf: vec![0.0; buf_len],
            low_onset_buf: vec![0.0; buf_len],
            buf_pos: 0,
            buf_filled: 0,
            hops_since_est: 0,
            est_interval_hops,
            ds_buf: Vec::with_capacity(ds_cap),
            acf_buf: Vec::with_capacity(ds_cap),
            locked_bpm: 0.0,
            candidate_bpm: 0.0,
            candidate_age_s: 0.0,
            confidence: 0.0,
            silent_s: 10.0,
            phase: 0.0,
            beat_accum: 0.0,
            last_scaled_step: 0,
        }
    }

    pub fn snapshot(&self) -> BpmSnapshot {
        let locked = self.confidence >= Self::LOCK_CONFIDENCE && self.locked_bpm > 0.0;
        BpmSnapshot {
            bpm: if self.locked_bpm > 0.0 && self.confidence > 0.12 {
                self.locked_bpm as f32
            } else {
                0.0
            },
            confidence: self.confidence.clamp(0.0, 1.0) as f32,
            locked,
        }
    }

    /// Push fresh mono audio samples and advance the beat oscillator.
    /// Returns `(bpm_hit_0_to_1, BpmSnapshot)`.
    pub fn process_samples(&mut self, samples: &[f32], rate_mult: f32) -> (f32, BpmSnapshot) {
        let mult = (rate_mult as f64).clamp(0.25, 4.0);
        let mut max_hit = 0.0f32;
        for &s in samples {
            self.ring[self.ring_pos] = s;
            self.ring_pos = (self.ring_pos + 1) % self.n;
            self.samples_since_hop += 1;
            if self.samples_since_hop >= self.hop {
                self.samples_since_hop = 0;
                let h = self.process_hop(mult);
                if h > max_hit {
                    max_hit = h;
                }
            }
        }
        (max_hit, self.snapshot())
    }

    fn process_hop(&mut self, rate_mult: f64) -> f32 {
        // 1. Windowed FFT & RMS over latest frame
        let mut sum_sq = 0.0f64;
        for j in 0..self.n {
            let idx = (self.ring_pos + j) % self.n;
            let sample = self.ring[idx];
            sum_sq += (sample as f64) * (sample as f64);
            self.fft_buf[j] = Complex::new(sample * self.window[j], 0.0);
        }
        let frame_rms = (sum_sq / self.n as f64).sqrt();
        let rms_alpha = 1.0 - (-self.hop_s / 0.25).exp();
        self.rms_env += (frame_rms - self.rms_env) * rms_alpha;

        if self.rms_env < 1.5e-4 {
            self.silent_s += self.hop_s;
        } else {
            self.silent_s = 0.0;
        }

        self.fft
            .process_with_scratch(&mut self.fft_buf, &mut self.fft_scratch);

        // 2. Multi-band log-compressed dual-envelope onset flux
        // Using RMS power per band + fast (14 ms) vs slow (70 ms) envelopes filters out
        // 50-100 Hz chord/interval beating while keeping rhythmic kicks & snares crisp.
        let mut band_rms = [0.0f64; 4];
        let mut peak_rms = 0.0f64;
        for (bi, &(s, e)) in self.bands.iter().enumerate() {
            let count = (e - s).max(1) as f64;
            let mut sum_sq_b = 0.0f64;
            for k in s..e {
                sum_sq_b += self.fft_buf[k].norm_sqr() as f64;
            }
            let rms_b = (sum_sq_b / count).sqrt();
            band_rms[bi] = rms_b;
            if rms_b > peak_rms {
                peak_rms = rms_b;
            }
        }

        self.loudest = (self.loudest * (-self.hop_s / 8.0).exp())
            .max(peak_rms)
            .max(1e-4);

        let fast_alpha = 1.0 - (-self.hop_s / 0.014).exp();
        let slow_alpha = 1.0 - (-self.hop_s / 0.070).exp();
        let mut raw_flux = 0.0f64;
        let mut raw_low_flux = 0.0f64;
        for bi in 0..4 {
            let log_e = (1.0 + 40.0 * band_rms[bi] / self.loudest).ln();
            if !self.env_init {
                self.fast_log_e[bi] = log_e;
                self.slow_log_e[bi] = log_e;
            } else {
                self.fast_log_e[bi] += (log_e - self.fast_log_e[bi]) * fast_alpha;
                self.slow_log_e[bi] += (log_e - self.slow_log_e[bi]) * slow_alpha;
            }
            let diff = (self.fast_log_e[bi] - self.slow_log_e[bi]).max(0.0);
            raw_flux += Self::BAND_WEIGHTS[bi] * diff;
            if bi == 0 {
                raw_low_flux = diff;
            }
        }
        self.env_init = true;

        let mean_alpha = 1.0 - (-self.hop_s / 0.35).exp();
        self.flux_mean += (raw_flux - self.flux_mean) * mean_alpha;
        self.low_flux_mean += (raw_low_flux - self.low_flux_mean) * mean_alpha;

        let onset = if self.silent_s < 0.25 {
            (raw_flux - 0.90 * self.flux_mean).max(0.0)
        } else {
            0.0
        };
        let low_onset = if self.silent_s < 0.25 {
            (raw_low_flux - 0.90 * self.low_flux_mean).max(0.0)
        } else {
            0.0
        };

        self.onset_peak_env = (self.onset_peak_env * (-self.hop_s / 3.0).exp())
            .max(onset)
            .max(0.05);

        let cap = self.onset_buf.len();
        self.onset_buf[self.buf_pos] = onset as f32;
        self.low_onset_buf[self.buf_pos] = low_onset as f32;
        self.buf_pos = (self.buf_pos + 1) % cap;
        if self.buf_filled < cap {
            self.buf_filled += 1;
        }

        // 3. Re-estimate tempo & align phase every ~0.10 s
        self.hops_since_est += 1;
        if self.hops_since_est >= self.est_interval_hops {
            let dt_est = self.hops_since_est as f64 * self.hop_s;
            self.hops_since_est = 0;
            self.update_tempo_and_phase(dt_est);
        }

        // 4. Advance continuous beat phase oscillator

        let active = self.silent_s < 1.2 && self.locked_bpm > 0.0 && self.confidence >= 0.22;
        if !active {
            return 0.0;
        }

        let beats_per_hop = (self.locked_bpm / 60.0) * self.hop_s;
        let prev_phase = self.phase;
        self.phase += beats_per_hop;
        self.beat_accum += beats_per_hop;

        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
        } else if self.phase < 0.0 {
            self.phase = self.phase.rem_euclid(1.0);
        }

        // Check scaled beat crossing (0.5x, 1x, 2x)
        let scaled_step = (self.beat_accum * rate_mult).floor() as i64;
        let crossed_scaled = scaled_step != self.last_scaled_step;
        if crossed_scaled {
            self.last_scaled_step = scaled_step;
        }

        // Also guard against initial step jump when locking
        let crossed_1x = prev_phase + beats_per_hop >= 1.0;
        if crossed_scaled || (rate_mult == 1.0 && crossed_1x) {
            let conf_scale = ((self.confidence - 0.18) / 0.25).clamp(0.45, 1.0);
            let energy_scale = (0.72 + 0.28 * (self.flux_mean / self.onset_peak_env).clamp(0.0, 1.0))
                .clamp(0.65, 1.0);
            (conf_scale * energy_scale) as f32
        } else {
            0.0
        }
    }

    fn update_tempo_and_phase(&mut self, dt_est: f64) {
        if self.silent_s > 0.8 {
            self.confidence *= (-dt_est / 0.6).exp();
            if self.confidence < 0.05 {
                self.confidence = 0.0;
                self.locked_bpm = 0.0;
                self.candidate_bpm = 0.0;
                self.candidate_age_s = 0.0;
            }
            return;
        }

        let min_filled = (1.5 * self.hop_rate).round() as usize;
        if self.buf_filled < min_filled {
            return;
        }

        // Build chronological 2x-downsampled onset sequence (~93.75 Hz at 48 kHz)
        let cap = self.onset_buf.len();
        let filled = self.buf_filled;
        let ds_len = filled / 2;
        if ds_len < 64 {
            return;
        }
        let ds_rate = self.hop_rate * 0.5;

        self.ds_buf.clear();
        let start = (self.buf_pos + cap - filled) % cap;
        let mut total_energy = 0.0f64;
        for i in 0..ds_len {
            let i0 = (start + 2 * i) % cap;
            let i1 = (start + 2 * i + 1) % cap;
            let v = 0.5 * (self.onset_buf[i0] + self.onset_buf[i1]);
            total_energy += (v as f64) * (v as f64);
            self.ds_buf.push(v);
        }

        // If signal is nearly flat (pure drone / sustained tone), decay confidence
        let mean_sq = total_energy / ds_len as f64;
        if mean_sq < 1e-5 {
            self.confidence *= (-dt_est / 0.8).exp();
            if self.confidence < 0.08 {
                self.confidence = 0.0;
                self.locked_bpm = 0.0;
            }
            return;
        }

        // Light 3-tap smoothing (~25 ms kernel) so fractional-frame beat periods and
        // live human timing jitter correlate cleanly without half-tempo rounding bias
        if ds_len >= 3 {
            let mut prev = self.ds_buf[0];
            for i in 1..(ds_len - 1) {
                let cur = self.ds_buf[i];
                let next = self.ds_buf[i + 1];
                self.ds_buf[i] = 0.25 * prev + 0.50 * cur + 0.25 * next;
                prev = cur;
            }
        }

        // Compute recency-weighted normalized autocorrelation up to 3 * max_lag
        let min_lag = ((60.0 / Self::MAX_BPM) * ds_rate).floor() as usize;
        let max_lag = ((60.0 / Self::MIN_BPM) * ds_rate).ceil() as usize;
        let max_acf_lag = (max_lag * 3 + 2).min(ds_len.saturating_sub(16));
        if max_acf_lag <= max_lag + 2 {
            return;
        }

        self.acf_buf.clear();
        self.acf_buf.resize(max_acf_lag + 1, 0.0);

        // Precompute recency weight per sample: newer samples have higher weight
        let decay_per_ds = (-1.0 / (4.5 * ds_rate)).exp() as f32;
        for lag in min_lag..=max_acf_lag {
            let count = ds_len - lag;
            let mut num = 0.0f64;
            let mut e1 = 0.0f64;
            let mut e2 = 0.0f64;
            let mut w = 1.0f64;
            // Walk backward from newest sample so w starts at 1.0 and decays
            for rev in 0..count {
                let idx_new = ds_len - 1 - rev;
                let idx_old = idx_new - lag;
                let a = self.ds_buf[idx_new] as f64;
                let b = self.ds_buf[idx_old] as f64;
                num += w * a * b;
                e1 += w * a * a;
                e2 += w * b * b;
                w *= decay_per_ds as f64;
            }
            let denom = (e1 * e2).sqrt() + 1e-9;
            self.acf_buf[lag] = (num / denom) as f32;
        }

        // Harmonic comb score with perceptual tempo prior across 60..=190 BPM
        let mut best_lag = min_lag;
        let mut best_score = -1.0f64;
        let mut best_raw = 0.0f64;
        let mut sum_raw = 0.0f64;
        let mut count_lags = 0usize;

        let local_max = |acf: &[f32], center: usize, radius: usize| -> f64 {
            let lo = center.saturating_sub(radius);
            let hi = (center + radius).min(acf.len().saturating_sub(1));
            let mut m = 0.0f32;
            for &v in &acf[lo..=hi] {
                if v > m {
                    m = v;
                }
            }
            m as f64
        };

        let score_at = |lag: usize, acf: &[f32]| -> (f64, f64) {
            let r1 = acf[lag] as f64;
            let r2 = if lag * 2 < acf.len() {
                local_max(acf, lag * 2, 1)
            } else {
                0.0
            };
            let r3 = if lag * 3 < acf.len() {
                local_max(acf, lag * 3, 2)
            } else {
                0.0
            };
            let raw = 0.58 * r1 + 0.28 * r2 + 0.14 * r3;
            let bpm = 60.0 * ds_rate / lag as f64;
            let oct = (bpm / Self::PRIOR_CENTER_BPM).log2();
            let prior = (-0.5 * (oct / Self::PRIOR_SIGMA_OCT).powi(2)).exp();
            (raw * prior, raw)
        };

        for lag in min_lag..=max_lag {
            let (sc, raw) = score_at(lag, &self.acf_buf);
            sum_raw += raw;
            count_lags += 1;
            if sc > best_score {
                best_score = sc;
                best_raw = raw;
                best_lag = lag;
            }
        }

        // Parabolic interpolation around best_lag using raw harmonic comb score
        let refined_lag = if best_lag > min_lag && best_lag < max_lag {
            let y0 = score_at(best_lag - 1, &self.acf_buf).1;
            let y1 = best_raw;
            let y2 = score_at(best_lag + 1, &self.acf_buf).1;
            let denom = y0 - 2.0 * y1 + y2;
            if denom.abs() > 1e-9 {
                let delta = (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5);
                best_lag as f64 + delta
            } else {
                best_lag as f64
            }
        } else {
            best_lag as f64
        };

        let est_bpm = (60.0 * ds_rate / refined_lag).clamp(Self::MIN_BPM, Self::MAX_BPM);
        let mean_raw = (sum_raw / count_lags.max(1) as f64).max(1e-4);
        let peak_ratio = best_raw / mean_raw;
        // Confidence combines absolute rhythmic correlation & peak prominence above background
        let raw_conf = (((best_raw - 0.10) / 0.35).clamp(0.0, 1.0)
            * ((peak_ratio - 1.25) / 1.4).clamp(0.0, 1.0))
        .clamp(0.0, 1.0);

        // Smooth confidence
        let conf_tau = if raw_conf > self.confidence { 0.45 } else { 1.1 };
        let conf_alpha = 1.0 - (-dt_est / conf_tau).exp();
        self.confidence += (raw_conf - self.confidence) * conf_alpha;

        // Tempo hysteresis: track smoothly when close; require ~0.65 s consistency for big jumps
        if self.locked_bpm <= 0.0 {
            if raw_conf > 0.25 {
                self.locked_bpm = est_bpm;
                self.candidate_bpm = est_bpm;
                self.candidate_age_s = 0.0;
                self.beat_accum = 0.0;
                self.last_scaled_step = 0;
            }
        } else {
            let rel_diff = (est_bpm - self.locked_bpm).abs() / self.locked_bpm;
            if rel_diff <= 0.045 {
                // Close match: gently track drift / fine tempo precision
                let track_alpha = (1.0 - (-dt_est / 1.2).exp()) * raw_conf.max(0.2);
                self.locked_bpm += (est_bpm - self.locked_bpm) * track_alpha;
                self.candidate_age_s = 0.0;
            } else if raw_conf > 0.30 {
                // Different tempo candidate: check if consistent across multiple estimates
                let cand_diff = if self.candidate_bpm > 0.0 {
                    (est_bpm - self.candidate_bpm).abs() / self.candidate_bpm
                } else {
                    1.0
                };
                if cand_diff <= 0.045 {
                    self.candidate_bpm += (est_bpm - self.candidate_bpm) * 0.35;
                    self.candidate_age_s += dt_est;
                    if self.candidate_age_s >= 0.65 {
                        self.locked_bpm = self.candidate_bpm;
                        self.candidate_age_s = 0.0;
                    }
                } else {
                    self.candidate_bpm = est_bpm;
                    self.candidate_age_s = dt_est;
                }
            }
        }

        // Phase alignment onto the strongest periodic beat grid over the last ~5 beats
        if self.locked_bpm > 0.0 && self.confidence >= 0.18 {
            self.align_phase();
        }
    }

    fn align_phase(&mut self) {
        const PHASE_BINS: usize = 32;
        let period_hops = (60.0 / self.locked_bpm) * self.hop_rate;
        if period_hops < 8.0 {
            return;
        }

        let cap = self.onset_buf.len();
        let max_beats = ((self.buf_filled as f64 / period_hops).floor() as usize).clamp(1, 6);
        let mut hist = [0.0f64; PHASE_BINS];

        for (bi, slot) in hist.iter_mut().enumerate() {
            // `bi / PHASE_BINS` represents phase = time since last beat / period
            let frac_age = (bi as f64 / PHASE_BINS as f64) * period_hops;
            let mut acc = 0.0f64;
            let mut w = 1.0f64;
            for beat in 0..max_beats {
                let lag = (frac_age + beat as f64 * period_hops).round() as usize;
                if lag >= self.buf_filled {
                    break;
                }
                let idx = (self.buf_pos + cap - 1 - lag) % cap;
                let v = 0.65 * self.low_onset_buf[idx] as f64 + 0.35 * self.onset_buf[idx] as f64;
                acc += w * v;
                w *= 0.78;
            }
            *slot = acc;
        }

        // Circular 3-tap smoothing so peak is stable
        let mut smooth = [0.0f64; PHASE_BINS];
        let mut best_bi = 0usize;
        let mut best_val = -1.0f64;
        for bi in 0..PHASE_BINS {
            let prev = hist[(bi + PHASE_BINS - 1) % PHASE_BINS];
            let cur = hist[bi];
            let next = hist[(bi + 1) % PHASE_BINS];
            let v = 0.25 * prev + 0.50 * cur + 0.25 * next;
            smooth[bi] = v;
            if v > best_val {
                best_val = v;
                best_bi = bi;
            }
        }

        if best_val <= 1e-6 {
            return;
        }

        // Parabolic peak refinement on circular phase histogram
        let y0 = smooth[(best_bi + PHASE_BINS - 1) % PHASE_BINS];
        let y1 = smooth[best_bi];
        let y2 = smooth[(best_bi + 1) % PHASE_BINS];
        let denom = y0 - 2.0 * y1 + y2;
        let delta = if denom.abs() > 1e-9 {
            (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        let target_phase = ((best_bi as f64 + delta) / PHASE_BINS as f64).rem_euclid(1.0);

        // Shortest signed circular error in (-0.5, 0.5]
        let mut err = target_phase - self.phase;
        if err > 0.5 {
            err -= 1.0;
        } else if err < -0.5 {
            err += 1.0;
        }

        // Fast snap on large phase mismatch, smooth PLL tracking when near lock
        let gain = if err.abs() > 0.20 { 0.40 } else { 0.16 };
        let corr = err * gain;
        self.phase = (self.phase + corr).rem_euclid(1.0);
        self.beat_accum += corr;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next_f64(&mut self) -> f64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            ((x >> 11) as f64 / ((1u64 << 53) as f64)) * 2.0 - 1.0
        }
    }

    fn synth_beat_track(sr: u32, dur_s: f64, bpm: f64, gain: f64, with_hats: bool) -> Vec<f32> {
        let len = (dur_s * sr as f64).round() as usize;
        let mut buf = vec![0.0f32; len];
        let period_s = 60.0 / bpm;
        let mut rng = Rng(0x1357_9BDF_2468_ACE0);

        // Kicks on every beat
        let mut t_beat = 0.2;
        while t_beat < dur_s - 0.1 {
            let start = (t_beat * sr as f64).round() as usize;
            let klen = (0.22 * sr as f64).round() as usize;
            let mut phase = 0.0f64;
            for i in 0..klen {
                if start + i >= len {
                    break;
                }
                let t = i as f64 / sr as f64;
                let freq = 48.0 + 95.0 * (-30.0 * t).exp();
                phase += TAU * freq / sr as f64;
                let env = (t / 0.002).min(1.0) * (-10.0 * t).exp();
                let click = if t < 0.003 {
                    rng.next_f64() * 0.2 * (1.0 - t / 0.003)
                } else {
                    0.0
                };
                buf[start + i] += (gain * (0.75 * env * phase.sin() + click)) as f32;
            }
            t_beat += period_s;
        }

        // Optional off-beat hi-hats
        if with_hats {
            let mut t_hat = 0.2 + 0.5 * period_s;
            while t_hat < dur_s - 0.05 {
                let start = (t_hat * sr as f64).round() as usize;
                let hlen = (0.04 * sr as f64).round() as usize;
                let mut prev = 0.0;
                for i in 0..hlen {
                    if start + i >= len {
                        break;
                    }
                    let t = i as f64 / sr as f64;
                    let n = rng.next_f64();
                    let hp = (n - prev) * 0.5;
                    prev = n;
                    buf[start + i] += (gain * 0.14 * (-65.0 * t).exp() * hp) as f32;
                }
                t_hat += period_s;
            }
        }

        buf
    }

    fn feed_signal(tracker: &mut BpmTracker, sig: &[f32], rate_mult: f32) -> (usize, BpmSnapshot) {
        let mut hits = 0usize;
        let mut snap = BpmSnapshot::default();
        for chunk in sig.chunks(512) {
            let (h, s) = tracker.process_samples(chunk, rate_mult);
            if h > 0.0 {
                hits += 1;
            }
            snap = s;
        }
        (hits, snap)
    }

    #[test]
    fn test_bpm_locks_across_tempos_and_sample_rates() {
        for &sr in &[44_100u32, 48_000, 96_000] {
            let sig = synth_beat_track(sr, 7.0, 120.0, 1.0, true);
            let mut tr = BpmTracker::new(sr);
            let (hits, snap) = feed_signal(&mut tr, &sig, 1.0);
            assert!(snap.locked, "sr={sr} should lock at 120 BPM, got {snap:?}");
            assert!(
                (snap.bpm - 120.0).abs() < 1.5,
                "sr={sr} expected ~120 BPM, got {:.2}",
                snap.bpm
            );
            assert!(hits >= 8, "sr={sr} expected >=8 beat hits, got {hits}");
        }

        // Slow hip-hop (85 BPM) and fast DnB/techno (168 BPM) + quiet (-20 dB) 128 BPM
        for &(bpm, gain) in &[(85.0, 1.0), (168.0, 1.0), (128.0, 0.1)] {
            let sig = synth_beat_track(48_000, 8.0, bpm, gain, true);
            let mut tr = BpmTracker::new(48_000);
            let (hits, snap) = feed_signal(&mut tr, &sig, 1.0);
            assert!(
                snap.locked,
                "bpm={bpm} gain={gain} should lock, got {snap:?}"
            );
            assert!(
                (snap.bpm - bpm as f32).abs() < 2.0,
                "bpm={bpm} gain={gain} expected ~{bpm}, got {:.2}",
                snap.bpm
            );
            assert!(hits >= 6, "bpm={bpm} gain={gain} expected >=6 hits, got {hits}");
        }
    }

    #[test]
    fn test_bpm_silence_and_drone_do_not_false_lock() {
        let sr = 48_000u32;
        let len = sr as usize * 5;
        let silence = vec![0.0f32; len];
        let mut tr = BpmTracker::new(sr);
        let (hits, snap) = feed_signal(&mut tr, &silence, 1.0);
        assert_eq!(hits, 0);
        assert!(!snap.locked);

        // Pure steady 110 Hz sine drone has no rhythmic beats
        let drone: Vec<f32> = (0..len)
            .map(|i| (TAU * 110.0 * i as f64 / sr as f64).sin() as f32 * 0.5)
            .collect();
        let mut tr2 = BpmTracker::new(sr);
        let (hits2, snap2) = feed_signal(&mut tr2, &drone, 1.0);
        assert_eq!(hits2, 0, "pure drone should not trigger beat hits");
        assert!(!snap2.locked, "pure drone should not lock BPM, got {snap2:?}");
    }

    #[test]
    fn test_bpm_tempo_change_and_rate_multipliers() {
        let sr = 48_000u32;
        let mut sig = synth_beat_track(sr, 6.0, 95.0, 1.0, false);
        let part2 = synth_beat_track(sr, 8.0, 136.0, 1.0, false);
        sig.extend_from_slice(&part2);

        let mut tr = BpmTracker::new(sr);
        let (_, snap1) = feed_signal(&mut tr, &sig[..(6 * sr as usize)], 1.0);
        assert!(
            (snap1.bpm - 95.0).abs() < 2.0,
            "first section expected ~95 BPM, got {:.2}",
            snap1.bpm
        );
        let (_, snap2) = feed_signal(&mut tr, &sig[(6 * sr as usize)..], 1.0);
        assert!(
            (snap2.bpm - 136.0).abs() < 2.5,
            "second section expected ~136 BPM, got {:.2}",
            snap2.bpm
        );

        // Rate multipliers: 2x should produce ~twice as many hits as 1x, 0.5x ~half
        let steady = synth_beat_track(sr, 8.0, 120.0, 1.0, false);
        let mut tr_half = BpmTracker::new(sr);
        let mut tr_norm = BpmTracker::new(sr);
        let mut tr_dbl = BpmTracker::new(sr);
        let (h_half, _) = feed_signal(&mut tr_half, &steady, 0.5);
        let (h_norm, _) = feed_signal(&mut tr_norm, &steady, 1.0);
        let (h_dbl, _) = feed_signal(&mut tr_dbl, &steady, 2.0);
        assert!(
            h_half < h_norm && h_norm < h_dbl,
            "expected half < normal < double hits, got half={h_half} norm={h_norm} dbl={h_dbl}"
        );
    }

    #[test]
    fn test_bpm_locks_on_polyphonic_chord_and_bass_test_signal() {
        let sr = 48_000u32;
        let len = (3.5 * sr as f64) as usize;
        let bass_notes = [41.2_f64, 49.0, 55.0, 61.74];
        let chord_freqs = [220.0_f64, 277.18, 329.63, 440.0, 880.0];
        let mut kick_phase = 0.0f64;
        let mut sig = Vec::with_capacity(len);
        for i in 0..len {
            let t = i as f64 / sr as f64;
            let beat = t % 0.5;
            let kick_freq = 45.0 + 90.0 * (-30.0 * beat).exp();
            kick_phase += TAU * kick_freq / sr as f64;
            let kick = 0.7 * (-9.0 * beat).exp() * kick_phase.sin();
            let f_bass = bass_notes[(t.floor() as usize) % bass_notes.len()];
            let bass = 0.22 * (TAU * f_bass * t).sin() + 0.08 * (2.0 * TAU * f_bass * t).sin();
            let mut chord = 0.0;
            for &cf in &chord_freqs {
                chord += 0.05 * (TAU * cf * t).sin();
            }
            sig.push((0.6 * kick + bass + chord) as f32);
        }

        let mut tr = BpmTracker::new(sr);
        let (hits, snap) = feed_signal(&mut tr, &sig, 1.0);
        assert!(
            snap.locked,
            "polyphonic test signal should lock within 3.5 s, got {snap:?}"
        );
        assert!(
            (snap.bpm - 120.0).abs() < 1.5,
            "polyphonic test signal expected ~120 BPM, got {:.2}",
            snap.bpm
        );
        assert!(hits >= 3, "expected >=3 beat hits in 3.5 s, got {hits}");
    }
}

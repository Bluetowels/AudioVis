# AudioVis: Product and Technical Specification

Version described: 0.4.1 plus the unreleased "kick drum" bass trigger (October 2026).
Audience: an engineer or AI building the application from scratch, without access to the existing source.

This document says what the app does, how every part of it behaves, and the numbers that make it look and feel the way it does. Where the exact maths matters to the result (analysis, colour mapping, the bass effect), formulas and constants are given. Where only the outcome matters (UI layout, packaging), behaviour is described instead.

Conventions used throughout:

- `dB` is decibels; `dBFS` is relative to a full-scale sine (a full-scale sine at a bin's centre frequency reads 0 dBFS).
- `smoothstep(e0, e1, x)` is the GLSL/WGSL function. `mix(a, b, t) = a + (b - a) * t`. `clamp01(x)` clamps to 0..1.
- "Exponential smoothing with time constant τ" means `y += (x - y) * (1 - exp(-dt / τ))` per frame, or equivalently `y = x + (y - x) * exp(-dt / τ)`.
- `dt` is the frame time in seconds, capped at 0.1 s.
- Screen `uv` has (0, 0) at the bottom-left of the picture and (1, 1) at the top-right. `aspect` = picture width / height.

---

## 1. What the app is

AudioVis is a full-screen, GPU-driven audio visualiser. It listens to whatever the computer is playing (or a microphone, or a file on Android) and draws a picture that shows the shape of the music: which notes are sounding, how loud and when, with bass hits added as a separate, very fast effect.

The core idea is the **cross view**: every pixel stands for a *pair* of frequencies, one on each axis. A pixel lights up when both of its frequencies are sounding, and its colour shows how loud the pair is. Silence is black. A chord therefore draws a lattice of bright points at every pairing of its notes; a single note draws a bright point plus faint lines; a bass hit sends a pulse of a contrasting colour out from the centre.

### 1.1 Goals, in priority order

1. **Responsiveness on a par with a fast spectrum analyser.** The reference is Voxengo SPAN set to 5 ms averaging, 95% overlap, 4.5 dB/oct slope, 60 dB range. A high note must appear within a few milliseconds of being played; bass hits must not lag.
2. **Pitch-faithful.** The frequency axis is musical (equal width per octave, 3 bins per semitone), so notes, chords and octaves are visible as structure, not as "bass/mid/treble energy".
3. **Performance.** At least 120 frames per second at 3840 x 2160 on a high-end desktop GPU (developed on an AMD Radeon RX 7900 XTX), with vsync on and no dropped frames in the flat views. Audio analysis must take well under 1 ms of CPU per frame.
4. **Live control.** Every visual parameter adjustable in real time from an on-screen panel and from a MIDI controller (Korg nanoKONTROL2 mapped out of the box), with presets.
5. **Silence is black.** Nothing is drawn without sound, unless the user turns on a background (stars, album cover).

### 1.2 Non-goals

- No scrolling history (spectrogram) in the main views: the picture is "now" only, with optional short decay.
- No beat prediction or tempo tracking. Bass and kick effects react to what has happened, never to what is expected.
- No audio playback (except the Android "audio file" source), no recording, no video export.

---

## 2. Platforms and technology

| Platform | Status | Graphics | Audio input | Notes |
|---|---|---|---|---|
| Windows 10/11 x64 | Primary | Vulkan | WASAPI loopback of output devices; input devices | HDR output, lyrics, track card, cover colours |
| macOS 14.6+ (Apple silicon and Intel, universal) | Experimental | Metal | Core Audio process tap (system audio); input devices | No "now playing", so no lyrics, track card or cover features |
| Android 10+ (arm64, x86_64 for emulator) | Experimental | Vulkan | Playback capture (MediaProjection), microphone, audio file played by the app | Touch controls, USB MIDI, lyrics via notification access |
| Linux | Builds, not supported | Vulkan or OpenGL | Default host | Settings under `$XDG_CONFIG_HOME/AudioVis` |

Recommended stack (what the reference implementation uses):

- **Rust** (edition 2024), built as a library with a tiny desktop `main` (Android loads the app as a shared library).
- **wgpu** for all rendering, shaders in **WGSL**. Force the backend with `WGPU_BACKEND` (vulkan on Windows/Android, metal on macOS) and `WGPU_POWER_PREF=high` unless the user has set those environment variables.
- **egui/eframe** (wgpu renderer) for the window, settings panel and text overlays; the visualisation is a custom paint callback filling the central area.
- **cpal** for desktop audio capture, **rustfft** for FFTs, **midir** for MIDI, **serde/serde_json** for settings, **image** (PNG only) for self-test screenshots.
- Windows only: the `windows` crate (Media Control / SMTC for what's playing, imaging for covers), **ureq** with native TLS for lyrics lookups.
- Android: **android-activity** (NativeActivity), **jni**, and a small Java layer for everything Android only lets Java do.

Any equivalent stack is acceptable if it meets the performance targets; the design depends only on: one full-screen fragment shader per frame reading a small data texture, a compute shader for rain, and an immediate-mode UI over it.

---

## 3. Architecture

### 3.1 Threads

- **Audio threads** (one per captured device, owned by the audio library): push every incoming frame into that device's ring buffer. No analysis here.
- **Main/UI thread**: once per displayed frame, does input, MIDI, parameter glide, analysis, camera, then records the GPU work and draws the UI.
- **Background threads**: "now playing" watcher (Windows SMTC / Android callbacks), lyrics lookups (file cache + HTTP), test-signal generator.

Shared state between threads is behind mutexes; the render loop never blocks on the network or disk.

### 3.2 Per-frame order

1. Measure `dt` (cap 0.1 s); keep a 240-frame history of frame times for the FPS graph.
2. Keyboard shortcuts (ignored while a text box has focus).
3. Apply queued MIDI messages (Section 11).
4. Parameter glide: every continuous setting's *current* value moves toward its *target* with time constant 30 ms (`k = 1 - exp(-dt / 0.03)`), except Palette, which jumps.
5. Advance 3D flight time (`+= dt * FlightSpeed`) and orbit angle (`+= Orbit° * dt`, reset to 0 when |Orbit| < 0.05).
6. Update "now playing" (only if something uses it) and the colour look (palette, drift, cover colours).
7. **Analysis** (Section 5) giving per-bin levels for both axes, stereo position and width, the bass envelope, and the whole-frame gain/glow.
8. Update the 3D camera (Section 7.6) and the star-flight state (Section 8.2).
9. Draw the settings panel (right side, if shown), then the picture: build the data texture rows, fill the uniform block, issue the paint callback, then overlay lyrics, track card, FPS readouts, HDR test-pattern labels, and the controller picture.
10. Self-test handling (Section 13.2), hover descriptions, request the next repaint immediately (continuous rendering).

### 3.3 Present mode

- Vsync on (default): plain FIFO. Do **not** use an "auto vsync" mode that prefers mailbox/fast-vsync: that tears when a frame runs late.
- Vsync off: immediate/no-vsync.
- Vsync and HDR are chosen when the window is created, so changing them in the panel takes effect on the next start (the panel says so).

---

## 4. Audio input

### 4.1 Sources

| Source | Desktop label | Behaviour |
|---|---|---|
| System output | "Default output device" | Loopback capture of the OS default output device. Default on first run (desktop). |
| Chosen outputs | "Chosen output devices (n)" | Loopback of one or more named output devices, **summed sample for sample**. All must share a sample rate; any that differ are skipped with an error shown in the panel. |
| Input | "Input: <name>" | A microphone or line input. |
| Test signal | "Test signal" | Built-in generator (4.4). Default on first run on Android. |
| File (Android only) | "Audio file" | The app plays a user-picked file aloud on repeat and analyses it. |

On Android the labels are "Other apps' sound", "Microphone", "Audio file", "Test signal".

### 4.2 Ring buffers

- Each device has a stereo ring buffer of 2^18 samples per channel (enough for a one-second window at 192 kHz), plus a running total of samples written and the device sample rate.
- Only the first two channels of a device are used: left = channel 0, right = channel 1 (or channel 0 again for mono devices). Surround channels are ignored.
- Accept f32 and i16 sample formats (i16 / 32768).
- Track per-channel peak levels (up to 8 channels) since last read, for the panel meters.
- Reads: "the newest n samples of a channel (left, right or mono = (L+R)/2), summed over all devices", and "the mono samples that arrived since the last call" (capped at 16384).
- **Silence padding:** loopback capture delivers nothing while a device is silent, which would freeze the last sound in the buffer. If a device has delivered nothing for more than 60 ms, push zeros for the length of the gap.
- Panel status per device: name, format ("2 ch, 48000 Hz, F32"), "receiving" if data arrived in the last 500 ms, and peak per channel in dB ("–" below -99).

### 4.3 Platform capture notes

- **Windows:** opening an *input* stream on an *output* device gives WASAPI loopback.
- **macOS:** system audio via a Core Audio tap (requires macOS 14.6+; the app asks for system-audio recording permission; without it the picture stays black). Output devices that also have inputs (some USB interfaces) are captured from their input.
- **Android:** the Java layer records at 48 kHz, 16-bit stereo, and passes interleaved blocks to native code (`nativeAudio(short[] pcm, samples, channels, sampleRate)`), which pushes them into one ring. Playback capture must run inside a foreground service with a notification (`foregroundServiceType="mediaProjection"`) after the user accepts Android's "start recording or casting?" prompt, which Android shows every time. Usage types captured: media, game, unknown. Apps can opt out; calls/alarms are never included. Microphone uses an unprocessed source where available. File playback stops while the app is out of sight.

### 4.4 Test signal

A generator thread writes 48 kHz stereo in real time (catching up to wall-clock every 2 ms):

- Kick every 0.5 s: `beat = t mod 0.5`, frequency `45 + 90 exp(-30 beat)` Hz (phase-accumulated), amplitude `0.7 exp(-9 beat)`.
- Bass line: a new note each second cycling 41.2, 49.0, 55.0, 61.74 Hz: `0.22 sin(2πft) + 0.08 sin(4πft)`.
- Kick+bass mix = `0.6 * kick + bass`, centred.
- Chord: 220, 277.18, 329.63, 440, 880 Hz at 0.05 each, panned by `pan = 0.5 sin(0.7 t)`: left gets `chord (1 - pan)`, right `chord (1 + pan)`.
- Hi-hat on every quarter second: white noise × `0.12 exp(-60 hat_t)`, added to left and subtracted from right (so it is out of phase, i.e. "wide").

---

## 5. Analysis

All analysis runs on the main thread each frame, on the newest samples.

### 5.1 Variable-Q spectrum

- Bins: **36 per octave over 9 octaves from A0 = 27.5 Hz**, so N = 324 bins, up to about 14 kHz. Bin b has centre `f_b = 27.5 * 2^(b/36)`.
- Constant-Q factor: `Q = 1 / (2^(1/36) - 1)` (about 51.4).
- Window length for bin b (samples): `wanted = Q * detail * sr / f_b`; `len = max(32, round(min(wanted, bassWindow_s * sr)))`.
  - `detail` is the "Speed vs pitch detail" setting (0.25..1). 1 = full constant-Q resolution; 0.25 = four times shorter windows (faster, blurrier). Default 0.25.
  - `bassWindow_s` is the "Bass window" setting (default 200 ms): a cap on the longest window.
  - At A4 (440 Hz) this gives about 117 ms at detail 1 and about 29 ms at the default 0.25.
- Record per bin: `blur_b = max(1, Q * sr / f_b / len)` (how many bins wide the response is), and `capBlur_b = max(1, wanted / len)` (the part caused by the bass cap alone). Sharpening uses both.
- **Every bin's window ends at the newest sample.** This is the key to responsiveness: high bins use short windows and update immediately; nothing waits for the long bass windows.

Efficient implementation (what the reference does):

1. Group bins by FFT size `n = next_power_of_two(len)`. Each group runs one forward complex FFT per frame on the newest n samples (real input).
2. Precompute each bin's spectral kernel once: build a length-n complex buffer that is zero except its last `len` samples, which hold a Hann-windowed complex tone right-aligned at the end: for j in 0..len, `w_j = 0.5 - 0.5 cos(2π j / len)`, `a_j = 2 w_j / Σw`, value `a_j * exp(i 2π f_b j / sr)` placed at index `n - len + j`. FFT it. Keep only the FFT bins within `centre ± (4 n / len + 2)` where `centre = f_b n / sr` (clamped to 0..n/2), each conjugated and divided by n.
3. A bin's complex value is the dot product of its kept kernel with the matching slice of its group's spectrum. Level in dB: `20 log10(max(|v|, 1e-7))`, floored at **-140 dB** (silence).
4. The scaling makes a full-scale sine at the bin centre read 0 dBFS.
- Rebuild the transform when the sample rate changes, or when Bass window / Detail have changed and the slider has been still for 0.3 s (rebuilding is costly, so it waits for the user to stop moving it). Use the *target* value of those sliders, not the gliding value.

### 5.2 Mono and stereo analysis

- **Mono** (Stereo off): run the transform on the newest `max_n` mono samples; per-bin dB as above; stereo position and width are 0.
- **Stereo** (Stereo on, the default): run the transform separately on left and right, keeping complex values L_b and R_b.
  - Level: `dB_b = 10 log10(max(0.5 (|L|² + |R|²), 1e-14))`, floored at -140.
  - Four energies per bin, each exponentially smoothed with τ = 0.15 s: `pl = |L|²`, `pr = |R|²`, `both = sqrt(pl * pr)`, `together = Re(L · conj(R))`.
  - Then blur each of the four across bins with a Gaussian of σ = 6 bins (two semitones).
  - Position: `pan_b = (pr - pl) / (pl + pr)` in -1 (left) .. 1 (right). Width ("out of step", what a surround upmix would send to the rear): `wide_b = clamp01((both - together) / (pl + pr))`. Both are 0 where `pl + pr <= 1e-9`.
  - Stereo is deliberately steadier (about 150 ms, two semitones) than the levels so whole instruments lean together instead of flickering per bin.

The x axis and the y axis currently use the **same** spectrum (row 1 is a copy of row 0). Keep them as two separate rows throughout so they can differ in future (for example, left on one axis and right on the other).

### 5.3 From dB to display levels (per axis row)

Per frame, with settings Slope (dB/oct), Range (dB), Auto-gain on/off, Auto-gain speed (dB/s), Reference (dBFS), Decay (ms), Smoothing (bins), sharpening amounts:

1. **Tilt**: `tilt_b = (Slope / 36) * (b - N/2)`. It pivots about the middle of the spectrum, lifting treble and lowering bass by the same amount.
2. **Gates**: `loudest` = max dB over all bins of both rows. `gate = max(-90, loudest - 70)`. Bins at or below the gate are silent whatever the gain (stops faint hiss being lifted by the slope and taking over auto-gain).
3. **Reference level** (the dB shown at full brightness):
   - Auto-gain on: `peak` = max over non-gated bins of `dB_b + tilt_b`; `ref = max(peak, ref_prev - speed * dt, -55)`. It jumps up instantly and falls back at Auto-gain speed; it never goes below -55 dBFS.
   - Auto-gain off: `ref = Reference` setting.
   - Initial value: -55.
4. **Level**: `level_b = clamp01((dB_b + tilt_b - (ref - Range)) / Range)`, or 0 if gated.
5. **Note sharpening** (5.4).
6. **Smoothing**: if Smoothing > 0.05, Gaussian blur across bins with σ = Smoothing (kernel radius `ceil(2.5 σ)`, edges clamped, normalised).
7. **Decay**: `shown_b = max(level_b, shown_b * keep)`, `keep = exp(-dt * 1000 / Decay_ms)` if Decay > 1 ms, else 0 (instant).

`shown` (two rows of 324 values in 0..1) plus `pan` and `wide` is what the GPU receives.

### 5.4 Note sharpening

A single note lights several neighbouring bins, many more in the bass where the window cap shortens the measurement. Sharpening finds each peak, locates it between bins, and redraws it as a line about one bin wide.

Inputs: levels (0..1) after step 4 above, `blur_b`, `capBlur_b`, `bass` = Bass note sharpening (default 0.3), `everywhere` = Note sharpening, whole spectrum (default 0.2).

1. If both amounts are 0, do nothing.
2. Working range: all bins if `everywhere > 0`; otherwise up to 8 bins past the last bin with `capBlur > 1.02` (only the capped bass region).
3. Start a scratch array of zeros. For each bin b with level > 0:
   - `half = max(1, round(2 blur_b))`. b is a peak only if no bin in `[b-half, b)` is `>=` its level and no bin in `(b, b+half]` is `>` its level.
   - Reject side lobes: if `level < (max level within ±2·half) - 0.3`, skip (0.3 of the level range is about 18 dB at a 60 dB range).
   - Sub-bin position by parabola through (left, level, right): `curve = left - 2 level + right`; `offset = clamp(0.5 (left - right) / curve, -0.5, 0.5)` if `curve < 0`, else 0; `centre = b + offset`.
   - For bins i in `b-3 ..= b+3`: `scratch_i = max(scratch_i, level * exp(-0.5 ((i - centre) / 0.8)²))`.
4. Blend: `smeared_b = clamp01((capBlur_b - 1) / 0.6)`; `level_b += (scratch_b - level_b) * max(bass * smeared_b, everywhere)`.

Bass sharpening only acts where the window cap smears; whole-spectrum sharpening acts everywhere (good on clean pitched music; on cymbals and distortion it produces flickering thin lines).

### 5.5 Bass meter (the fast bass)

Even capped, the bass bins are the slowest part of the spectrum, so the bass effect does not use the spectrum at all.

- Filter the fresh mono samples with a **4th-order Butterworth low-pass** at Bass cutoff (default 150 Hz): two RBJ-cookbook biquad low-pass stages with Q = 0.5411961 and Q = 1.306563 (transposed direct form II). Recompute coefficients only when the cutoff changes by more than 0.01 Hz.
- Mean square over the last **23.2 ms** (`0.0232 * sr` samples, a running sum over a circular buffer, re-summed from scratch each time the buffer wraps to stop rounding drift). Output: RMS in dBFS, floored at -140.
- Bass reference: auto-gain on: `bassRef = max(bass_dB, bassRef - speed * dt, -55)`; off: the Reference setting.
- Bass trigger "Bass" (default): `hit = clamp01((bass_dB - (bassRef - 30)) / 30)` (a fixed 30 dB bass range).

### 5.6 Kick detector (bass trigger "Kick")

Selectable alternative to 5.5: follows kick drums only, leaving out held or plucked bass notes however loud. It always runs, in either mode, so it is ready the instant it is chosen. Nothing is predicted from tempo: when the kicks stop, so do the hits. A hit is reported about 5 to 10 ms after the kick starts.

It listens for two things a kick has together and a bass note lacks: the low end jumping above its recent maximum (body), and the top of the spectrum jumping in the same instant (beater click).

Constants: window `n = max(64, next_pow2(0.0213 * sr))` (1024 at 48 kHz), hop `n/4` (about 5 ms). History of 9 frames (about 48 ms). Body band 30..150 Hz, click band 2..8 kHz (FFT bins: `bin(hz) = min(floor(hz * n / sr), n/2 - 1)`; body bins `bin(30)+1 .. bin(150)+1`, click bins `max(bin(2000), body_end) .. max(bin(8000), body_end+1)`). Body gain 20, click gain 600. Loudest-level fall 10 s, floor 0.001. Click rise threshold 0.5. Median window 0.5 s. Largest-value fall 6 s, floor 0.5. Over-median factor 2.0, share-of-largest 0.2. Attack 25 ms.

Per hop (whenever `hop` new samples have arrived), on the newest n samples:

1. Window with a **lopsided Hann**: rising over the first `n - hop` samples, falling over the last `hop` (`along = j / rise` or `(n - j) / (n - rise)`, `w = 0.5 - 0.5 cos(π along)`), scaled so a full-scale sine reads 1 (`2w / Σw`). FFT; use magnitudes.
2. `loudest = max(loudest * exp(-hop_s / 10), peak magnitude over body and click bins, 0.001)`.
3. For each used bin, read its last 9 magnitudes from history, then store the new one. Once 9 frames are filled:
   - Body bins: `body += max(0, ln(1 + 20 m / loudest) - ln(1 + 20 max(past) / loudest))`.
   - Click bins: count `risen += 1` if `ln(1 + 600 m / loudest) - ln(1 + 600 median(past) / loudest) > 0.5`.
4. `value = body * risen / (number of click bins)`.
5. `usual` = median of `value` over the last 0.5 s (before adding this one). `scale = 8^(0.5 - sensitivity)`. `threshold = scale * (2.0 * usual + 0.2 * largest)`. Then push `value` into the 0.5 s history; `largest = max(largest * exp(-hop_s / 6), value, 0.5)`.
6. If `value <= threshold`: re-arm, output 0. Otherwise, if armed and at least Kick min interval since the last hit: count a hit (disarm, reset the since-hit timer). Fire as soon as the threshold is crossed, without waiting for the peak.
7. Output while within 25 ms of the last hit: `sqrt(min(1, value / largest))`, else 0. The frame's kick strength is the max over the hops processed that frame.

Settings: Kick sensitivity (0..1, default 0.5; lower = only the hardest kicks, higher also takes soft kicks, toms, heavy snares) and Kick min interval (30..500 ms, default 100).

Required behaviour (write these as automated tests with synthetic signals at 44.1, 48 and 96 kHz):

- Kicks on every beat (0.5 s) over a held bass line (notes changing every half beat, gliding 10 ms) are each heard within 15 ms, with no extra hits.
- Same over a plucked bass line, and with everything 20 dB quieter.
- A bass line alone (held or plucked, loud) produces no hits.
- Hits stop when the kicks stop and the bass carries on.
- Hi-hats on every quarter beat plus a snare (190 Hz body + noise) on alternate kicks, over pad-like noise, produce only the kick hits.
- Two kicks 150 ms apart give one hit with a 200 ms min interval and two with 100 ms.

Synthetic kick for tests: tone gliding `50 + 100 exp(-t / 0.03)` Hz, envelope `min(t / 1 ms, 1) * exp(-t / 0.08)`, plus a 3 ms noise click at 0.3 × level fading linearly, 0.3 s long.

### 5.7 Bass envelope and whole-frame flare

- `env = max(hit, env * exp(-dt * 1000 / BassRelease_ms))` (instant attack, Bass release default 60 ms). `hit` comes from 5.5 or 5.6 depending on the trigger.
- `amount` = Bass boost amount if Bass boost is on, else 0.
- Pulse strength = `amount * env`. Pulse radius (as a fraction of the centre-to-corner distance) = `0.05 + (0.45 * BassGlow + 1.2 * max(amount - 1, 0)) * env`. Amounts above 1 push the pulse past the corners so it floods the frame.
- Whole-frame flare (only if "Bass also flares the whole frame" is ticked, default off): `gain = max(0, 1 + amount * (0.50 + 0.95 * env - 1))`, i.e. brightness swings between 0.5x and 1.45x at amount 1. In the cross view also `glow = min(1, amount * BassGlow * env²)`; circle view glow = 0. With the flare off, gain = 1 and glow = 0.
- "Treble level" for star twinkle: `min(1, 3 * mean(shown row 0 over the top third of bins))`.

---

## 6. GPU data

### 6.1 Data texture

One `R32Float` texture, **324 wide x 24 rows**, rewritten every frame:

| Rows | Content |
|---|---|
| 0 | Display level per bin, x axis (0..1) |
| 1 | Display level per bin, y axis |
| 2 | Stereo position per bin (-1..1) |
| 3 | Out-of-step (width) per bin (0..1) |
| 4..12 | For row 0: loudest level within a widening span: row 4 = max over ±2 bins; row 4+k+1 = max of row 4+k at ±(2 << k) bins (spans 2, 4, 8 ... 512) |
| 13..21 | The same for row 1 |
| 22, 23 | For rows 0 and 1: max over ±2 bins (the loudest level anywhere inside each bin once blended) |

Rows 4..23 exist only to accelerate the 3D ray march (7.5). All reads use integer texel fetches with clamped indices.

### 6.2 Uniform block

A single uniform buffer of vec4s carries: mirror mode, flips, combine blend; soft-combine floor (0.35), gain, glow, contrast; master brightness, displayed low and high frequency (0..1 of the 9-octave range), bin count; circle on, pulse strength, pulse radius, aspect; bass colour + bass glow; palette stop count, banding, angular pattern, bass style; stereo on, emphasis, surround amount, 3D material; surround colour; 3D on, relief height, storm amount, time (seconds, mod 3600); camera eye (+ star streak factor) and target; frame dt, rain drop count, material strength, star travel; HDR on, base and peak (in units of 80 nits), test pattern; bloom, cover background on, background brightness, treble level; stars brightness/density/variety; star heading and slide; then 9 colour stops (index 0 is always black, 1..8 the palette, low to high).

Displayed frequency range: `low = FreqLow / 9`, `high = FreqHigh / 9` (settings are in octaves above 27.5 Hz). If `high < low + 0.02`, set `low = min(low, 0.98)`, `high = min(low + 0.02, 1)`.

### 6.3 Other GPU resources

- Cover texture, RGBA8, 256 x 256, updated only when the playing track's cover changes (black when none).
- 3D height maps, RGBA16Float: cross 2048², circle 4096² (Android: 1024² and 2048²). Request `max_texture_dimension_2d = min(adapter limit, 8192)` on Android.
- Rain: storage buffer of 24,000 drops x 32 bytes (pos.xyz, life, vel.xyz, kind).
- Bloom targets (RGBA16Float): full size, two at 1/4 size, two at 1/16 size; recreated when the picture size changes.

---

## 7. Drawing the picture

Everything is drawn by one full-screen triangle and a fragment shader that computes each pixel from the data texture, so the picture is equally sharp at any resolution.

### 7.1 Sampling a level

`level_at(f, row)`: `x = f * 324 - 0.5`, `i = floor(x)`, `t = x - i`, `t = t² (3 - 2t)` (eased so stripes show no creases), result `mix(row[i], row[i+1], t)` with clamped indices.

When drawing the 3D height map, use a Catmull-Rom curve through the four bins `i-1..i+2` instead (the eased blend turns 3D slopes into staircases), clamped to `[0, max of the four]`.

`in_range(f) = low + f * (high - low)` maps a 0..1 axis position into the displayed frequency range.

### 7.2 Combining two frequencies

`combine(a, b) = mix(a * b, max(a, b) * mix(0.35, 1, min(a, b)), CombineBlend)`.

At blend 0 a pixel needs both frequencies (compact, detailed lattice). Towards 1, one loud frequency lights its whole row and column (fills the screen). 0.35 is the "soft floor".

### 7.3 Cross view

For each pixel:

1. `f = uv`. Mirror: Quadrants or Left/right: `f.x = 1 - |2 f.x - 1|`; Quadrants or Top/bottom: `f.y = 1 - |2 f.y - 1|`.
2. If Flip x is **off**, `f.x = 1 - f.x`; if Flip y is **off**, `f.y = 1 - f.y`. Result: unflipped with four quadrants, **bass meets in the centre and treble sits in the corners**; with mirror off, bass is at the top-right. Flips put treble in the middle on that axis.
3. `side = 2 uv.x - 1` (screen left/right). `fx = in_range(f.x)`, `fy = in_range(f.y)`.
4. `a = level_at(fx, 0) * steer(level_at(fx, 2), side)`; `b = level_at(fy, 1) * steer(level_at(fy, 2), side)`.
5. `v = combine(a, b)`; `v = v * gain + glow * max(a, b) * (1 - v)`.
6. `outOfStep = (level_at(fx, 3) * a + level_at(fy, 3) * b) / max(a + b, 1e-4)`.
7. Brightness `clamp01(v * MasterBrightness)`.

Outside the 0..1 square (visible only in 3D), the cross repeats as mirror images: use `uv' = 1 - |1 - (uv mod 2)|`.

**Stereo steering** `steer(pan, side)`: 1 if stereo is off; otherwise `toward = pan >= 0 ? 1 : -1`, `away = (1 - side * toward) / 2`, result `1 - StereoEmphasis * smoothstep(0.05, 0.85, |pan|) * away`. Centred sound shows evenly; panned sound fades towards the opposite side, fully at emphasis 1.

### 7.4 Circle view

Distance from the centre is frequency, so each note is a ring and a falling sweep is a shrinking circle.

1. `p = (uv - 0.5) * (aspect, 1)`; `r = |p| / |0.5 * (aspect, 1)|` (0 at the centre, 1 at the corners).
2. `f = r`, or `1 - r` if Flip x (inside out); `f = in_range(clamp01(f))`.
3. `side = p.x / |p|` (9 o'clock is left, 3 o'clock is right). `a = level_at(f, 0) * steer(level_at(f, 2), side)`; `v = combine(a, a)`.
4. Angular pattern (default 0.5): a second frequency runs round the ring (low at 12 and 6 o'clock, high at 3 and 9): `turn = atan2(p.x, p.y) / 2π + 0.5`, `g = 1 - |fract(2 turn) * 2 - 1|`, `g = 1 - g` if Flip y; `b = level_at(in_range(g), 0) * steer(...)`; `v = mix(v, combine(a, b), Angular)`.
5. Fade out beyond the corners: `inside = 1 - smoothstep(1.0, 1.03, r)`. Brightness `clamp01(v * gain * MasterBrightness) * inside`; out-of-step `level_at(f, 3)`.
6. Mirror and the flare's glow do not apply to the circle.

### 7.5 Colour

`shade(uv, brightness, outOfStep)`:

1. `t = brightness ^ Contrast` (Contrast curve default 1.2).
2. **Palette ramp**: with n stops (4 or 8) plus black at index 0: `s = t * n`, `i = min(floor(s), n - 1)`, `k = s - i`; if `i > 0`, apply banding `k = clamp01((k - 0.5) / (1 - Banding + 0.001) + 0.5)` (the fade up from black stays smooth so quiet sound still shows); colour = `mix(stop[i], stop[i+1], k)`.
3. **Surround tint** (stereo only): `w = smoothstep(0.12, 0.55, outOfStep) * SurroundAmount`; `alt = clamp01(surround * t * 1.2 + t⁴ * 0.4)`; colour = `mix(colour, alt, w)`.
4. **Bass effect**, by Style:
   - *Pulse from the middle* (default): `r` as in 7.4; `reach = r / radius`; `pulse = strength * exp(-reach²)`; `wash = clamp01(bassColour * pulse + max(pulse - 1, 0) * 0.7)`; colour = `1 - (1 - colour)(1 - wash)` (screen blend; past full strength it pushes to white).
   - *Fill dark areas*: `dark = 1 - smoothstep(0, 0.04 + 0.5 * BassGlow, max(rgb))`; `fill = clamp01(bassColour * strength + max(strength - 1, 0) * 0.7)`; colour = `colour + fill * dark * (1 - colour)`. The bass colour runs underneath the picture, only where it is black or nearly black.
5. Reverse palette reverses the order of stops 1..n (black stays at the bottom).
6. Bass colour = custom colour if set, else the look's accent. Surround colour = custom if set (default custom red 1, 0, 0), else the look's surround.

### 7.6 3D relief view (experimental)

On when 3D tilt > 0.05° or 3D flight speed > 0. Brightness becomes height and the picture is seen from a camera.

**Ground coordinates:** x across (picture heights, -aspect/2..aspect/2), y up the picture (-0.5..0.5), z height. Relief height `H = 0.35 * ReliefHeight` (default 0.6).

**Height map pass** (first, each 3D frame): render the field into the square map (cross: the picture's uv square; circle: ground out to `corner * 1.04` where `corner = |0.5 (aspect, 1)|`, so `ground = (uv - 0.5) * 2 * corner * 1.04`). Store `r = floor(v * 256) / 256`, `g = outOfStep`, `b = (v - r) * 256` (split into coarse + remainder because one 16-bit float channel is too coarse for heights and showed ripples in lighting).

`field_at(ground)`: cross `m = (x / aspect + 0.5, y + 0.5)`; circle `m = ground / (2 corner 1.04) + 0.5`, returning 0 off the map; sample the map (linear) at `(m.x, 1 - m.y)`, value `r + b / 256`.

`pulse_height(r) = H * 0.8 * min(strength * exp(-(r / radius)²), 1.5)` (0 for the Fill style). `height_at(ground) = H * field_at(ground)^Contrast + pulse_height(|ground| / corner)`.

**Camera:**

- Fixed: eye = `1.3 * (sin tilt * sin orbit, -sin tilt * cos orbit, cos tilt)`, target = origin.
- Flight (speed > 0, takes over from tilt and orbit), with `t` = flight time and `depth` = Flight depth:
  - Path: `angle = 0.23 t + 0.9 sin(0.11 t)`, `around = 0.95 + 0.45 sin(0.17 t + 1)`, `through = 0.8 sin(0.21 t + 0.5)`, `radius = mix(around, through, depth)`, position `(radius sin angle, -radius cos angle)`. Heading from here to `path(t + 0.6)`.
  - Clearance: the highest surface height (computed on the CPU the same way as the shader, ignoring stereo) at 5 points 0..0.24 ahead; it rises towards that with τ = 0.12 s and settles back with τ = 0.9 s.
  - Altitude: `high = H + 0.16 + 0.30 (0.5 + 0.5 sin(0.13 t + 2))`, `low = clearance + 0.05 + 0.07 (0.5 + 0.5 sin(0.31 t))`, `lift = max(mix(high, low, depth), clearance + 0.04)`.
  - Look: `centre = (0.25 sin 0.19t, 0.25 cos 0.14t, 0.4 H)`, `ahead = here + heading * 0.7` at `lift - 0.1`; target = `mix(centre, ahead, LookAhead)`.
- Projection: `forward = normalize(target - eye)`, `right = normalize(forward × z)`, `up = right × forward`, `ray = normalize(forward + right * (s.x * aspect * 0.385) + up * (s.y * 0.385))` with `s = 2 uv - 1` (0.385 = 0.5 / 1.3).

**Ray march** (must never step over a wall, however thin):

- Rays at or above the horizon (`ray.z > -0.02`) are black.
- March from where the ray drops below the highest possible surface (`H + pulse_height(0)`) to the ground or 5 units further, whichever is first.
- Start with step = range / 6. Each iteration: if the segment's end is above `height_limit(segment)`, accept the step and double it. Otherwise halve it until it is below `fine = max(0.5 * binWidth, 0.003 t) / |ray.xy|`; then test the segment's midpoint and end against `height_at`; on a hit, bisect 6 times. At most 400 iterations; no hit means black.
- `height_limit(a, b)` is a conservative upper bound of the surface over the ground segment, using the widening-maxima rows (6.1): choose the row whose span covers the number of bins the segment crosses on each axis (accounting for mirror folding and aspect); for spans of half a bin or less, use rows 22/23. Circle view: bound over the range of distances from the centre the segment covers (and over the angles it spans for the angular pattern); 0 if the segment lies wholly beyond `r = 1.03`.
- Normal from central differences of `height_at` with step half a bin width.
- Wall colouring: where slope > 0.5, colour the wall with the value near its top (max of `field_at` at up to 5 points uphill, 1.2 bin widths apart), blended in by `0.7 smoothstep(0.5, 2.5, slope)`, so tilted views don't fill with dark lower sides.
- Lighting: sun `normalize(-0.35, 0.45, 0.8)`, `light = max(n·sun, 0)`, `glint = max(n·normalize(sun - ray), 0)`, `present = smoothstep(0.02, 0.25, max(rgb))` (highlights only where there is sound).
  - Matte: `c * (0.55 + 0.75 light)`.
  - Gloss: `c * (0.5 + 0.7 light) + 0.75 glint^48 * present`.
  - Metal: mirrored ray `m = reflect(ray, n)`, `sky = smoothstep(-0.25, 0.75, m.z) * (0.75 + 0.25 sin(7 m.x + 5 m.y))`; `c * (0.30 + 0.35 light + sky) + mix(c, 1, 0.45) * 1.3 glint^90 * present`.
  - Glass: `rim = (1 - max(n·(-ray), 0))³`; `c * (0.35 + 0.40 light) + mix(c, 1, 0.7) * 0.85 rim * present + glint^200 * present`.
  - Final = `mix(matte, material, SurfaceStrength)`.
- Distance: multiply by `exp(-0.22 max(t - 1.3, 0)) * (1 - smoothstep(2.5, 4.75, t - t_start))`; clamp to 0..1.

**Storm** (3D storm > 0): up to `floor(storm * 24000)` raindrops.

- Compute pass, one thread per drop (workgroup 64), using a hashed RNG per drop, salt and frame. Falling drops move by velocity; on reaching `height_at`, they become splashes (random horizontal speed 0.10..0.35, up 0.45..0.95, life 0.3 s). Splashes fall under gravity 4.5 and die when life runs out or they go below the surface. Dead or unused drops respawn on a disc of radius 1.8 around the camera target, at height `2.2 H + 0.35 + 1.4 rand`, velocity `(0.12, 0.05, -(2.4 + 0.8 rand))`. Drops beyond the active count are marked unused.
- Draw pass: each drop is a 6-vertex quad streak from its position back along its velocity (35 ms falling, 20 ms splash), projected with the camera, width `clamp(0.003 / depth, 0.0008, 0.004)`, hidden if the surface rises between drop and camera (8 samples). Colour `(0.62, 0.80, 1.00) * glow * (1 - side²)`, additive blend. Glow 0.55 falling, `1.2 * life / 0.3` splashing, fading towards the tail and with distance.
- Wet surface: colour × `(1 - 0.25 storm)`; low ground (below 2..10% of H) becomes dark rippling pools (mix towards `(0.01, 0.03, 0.055) + 0.35 c` by `low * storm * 0.8`, plus expanding ring ripples on a 26-per-unit cell grid); slopes get downhill-moving streaks (`water (0.6, 0.8, 1.0) * storm * 0.3 * runoff`).

The 3D view is the heaviest part of the app; steep tilts or low flights over a dense picture may drop below refresh at 4K. That is acceptable for an experimental feature.

---

## 8. Background, bloom and HDR

### 8.1 Composition

`scene(uv)` = flat shade or relief view; then if stars or the cover background are on: `colour += background(uv) * (1 - smoothstep(0, 0.45, max(rgb)))` (the background only shows where the picture is dark).

### 8.2 Starfield

Off by default. Three hashed cell layers (scales `26 * 2.1^layer`); a cell has a star if its hash exceeds `rare = 1 - mix(0.015, 0.185, density)`; star size from the variety setting (`variety < 0.5`: `mix(0.5, r, 2 variety)`; above: `r^mix(1, 3.5, more) * mix(1, 2.6, more)` with `more = 2 variety - 1`, so at 1 most are small and a few much larger). Twinkle `0.65 + 0.35 sin(time * (1.5 + 5 hash) + 40 rnd) * (0.35 + 0.65 treble)`. Colour `(0.80, 0.88, 1.00) * light * StarBrightness`.

- Flat and not flying: the sky drifts slowly (`+ time * (0.004, 0.0012)`).
- 3D and not flying: the sky is fixed all round, looked up by view direction (`(atan2(ray.x, ray.y) * 0.6, ray.z * 1.2)`), so stars move with the camera.
- **Star flight** (Star flight speed > 0): 9 sheets at different distances; each sheet's `closeness = fract(i / 9 + travel)` runs 0 (far) to 1 (passing); when it wraps, the sheet reappears far away with a fresh scatter (offset by the lap count), so the flight never ends or loops. Scale `mix(34, 1.6, closeness²)` around the heading point. Density `rare = 1 - mix(0.04, 0.52, density)`. At speed stars stretch into radial streaks: along-path distance divided by `1 + streak * closeness` where `streak = clamp(3 (rate - 0.3), 0, 4)`. Fade in from the dark (`smoothstep(0, 0.25, closeness)`) and out as they pass (`1 - smoothstep(0.88, 1, closeness)`).
- Flight rate per frame (CPU): `rate = 0.06 * speed * (1 + speed) * pace`; Star flight bass `sb` (-1..1): `pace = 1 + 4 sb env` if `sb >= 0`, else `1 + sb env` (surges forward up to 5x, or holds back to a standstill). `travel += rate * dt` (mod 4096).
- Turns (Star flight turn > 0): each time `env` rises through 0.45, count a hit; direction `way = hits * 2.399963` rad (golden angle, so successive hits spread round the compass). Turn level follows `env` up instantly, is held for Star flight turn hold seconds, then releases like the bass. Heading target `0.45 * StarTurn * turnLevel * (cos way, sin way)`, eased with τ = 0.12 s. While turned, the stars slide: `slide -= 14 * heading * rate * dt`.
- While a flown-in title (9.4) is approaching, the flight eases (τ = 0.35 s) to a steady course and speed: bass surge and turns are set aside until it has passed.

### 8.3 Album cover background

"Background: Album cover" (Windows and Android): the playing track's cover, scaled to fill the picture (aspect-cropped), blurred by averaging the centre and 12 samples on rings of radius 0.035 and 0.07, × `0.30 * BackgroundBrightness` (default 0.4). Black when nothing is playing.

### 8.4 Bloom

Default 0.3; 0 disables the extra passes entirely. When on, the scene is drawn to an RGBA16Float texture first, then:

1. Quarter-size "bright pass": 4-tap box average (texel offsets ±1), multiplied by `smoothstep(0.30, 0.95, max(rgb))`.
2. Separable 9-tap Gaussian (weights 0.227027, 0.316216 at ±1.384615 texels, 0.070270 at ±3.230769), across then down.
3. Shrink to 1/16 and blur again the same way.
4. Final: `min(picture + (near * 0.55 + wide * 0.85) * bloom * 1.6, 1)`, then `to_display`. Rain is drawn on top.

### 8.5 HDR output (Windows only)

Off by default; ticking it applies on next start (or `--hdr` for one run). Request a 16-bit float scRGB surface (the reference patched egui-wgpu to choose `Rgba16Float` and to draw the UI at a set brightness on it). If the display offers none, continue in standard range.

`to_display(c)`: on SDR, unchanged. On HDR: convert sRGB to linear, then multiply by `mix(base, peak, min(max(c), 1)³)` where base and peak are HDR base brightness / 80 and HDR peak brightness / 80 (1.0 = 80 nits; defaults 200 and 1000 nits; peak never below base). Ordinary colours sit at the base brightness and only the brightest climb towards the peak. The UI panel is drawn at the base brightness. HDR test pattern: seven white patches across the middle (x 0.15..0.85, y within ±0.075 of centre) at 80, 200, 400, 800, 1600 nits, base and peak, with labels above.

---

## 9. Colour looks

### 9.1 Built-in palettes

Each palette is up to 8 stops from quiet to loud (black is always below the first), a bass ("accent") colour chosen to contrast, and a surround colour chosen to stand apart from both. 28 palettes; the first is the default. Values are linear 0..1 RGB as used in the shader.

| # | Name | Stops (quiet → loud) | Bass colour | Surround colour |
|---|---|---|---|---|
| 0 | Ember | (.16,.03,.42) (.80,.10,.30) (1,.55,.05) (1,.98,.80) | (.10,.80,1) | (.25,1,.35) |
| 1 | Ice | (.02,.08,.35) (.05,.40,.80) (.30,.85,.95) (.95,1,1) | (1,.50,.10) | (1,.25,.60) |
| 2 | Aurora | (.05,.10,.30) (0,.50,.45) (.40,.90,.30) (.95,1,.70) | (1,.20,.70) | (.55,.35,1) |
| 3 | Neon | (.25,0,.45) (.85,.05,.65) (.20,.75,1) (.90,1,1) | (.85,1,.20) | (1,.55,.10) |
| 4 | Sunset | (.30,.02,.20) (.85,.15,.15) (1,.60,.25) (1,.92,.65) | (.10,.90,.80) | (.45,.60,1) |
| 5 | Mono | (.12,.12,.12) (.40,.40,.40) (.72,.72,.72) (1,1,1) | (1,.15,.10) | (.15,.75,1) |
| 6 | Rainbow | (.45,0,.80) (.10,.20,1) (0,.80,.90) (.10,.85,.20) (1,.90,.10) (1,.50,0) (1,.10,.10) (1,1,1) | (1,1,1) | (1,.35,.85) |
| 7 | Zigzag | (.10,0,.30) (0,.30,.70) (.50,0,.60) (0,.70,.60) (.90,.10,.30) (1,.70,0) (1,.30,.10) (1,1,.80) | (.30,1,.30) | (1,1,1) |
| 8 | Candy | (.90,.10,.50) (.10,.70,.90) (1,.80,.10) (.50,.20,.90) (.20,.90,.40) (1,.40,.10) (.20,.40,1) (1,1,1) | (1,1,1) | (.60,.60,.60) |
| 9 | Contour | (.15,.15,.20) (.50,.50,.60) (.20,.20,.30) (.70,.70,.80) (.30,.30,.40) (.90,.90,.95) (.50,.50,.60) (1,1,1) | (1,.45,0) | (.20,.85,.75) |
| 10 | Ocean | (0,.05,.25) (0,.30,.55) (0,.70,.75) (.75,1,.95) | (1,.35,.50) | (1,.45,.30) |
| 11 | Forest | (.02,.12,.08) (.05,.40,.15) (.55,.80,.15) (1,.98,.70) | (1,.40,.15) | (.85,.35,1) |
| 12 | Lava | (.25,0,0) (.75,.05,0) (1,.45,0) (1,.95,.45) | (.25,.55,1) | (.20,.70,1) |
| 13 | Vapour | (.12,.05,.35) (.55,.15,.80) (1,.35,.75) (.45,1,.95) | (1,.85,.20) | (1,.90,.30) |
| 14 | Gold | (.15,.08,0) (.55,.32,.02) (.95,.70,.15) (1,.97,.75) | (.20,.75,1) | (.30,.55,1) |
| 15 | Rose | (.22,.02,.12) (.70,.10,.35) (1,.50,.60) (1,.93,.90) | (.25,.95,.75) | (.30,.90,.70) |
| 16 | Arctic | (.05,.10,.18) (.25,.42,.58) (.65,.82,.92) (1,1,1) | (1,.30,.55) | (1,.30,.45) |
| 17 | Acid | (.03,.15,0) (.20,.60,0) (.70,1,0) (1,1,.60) | (1,.10,.75) | (1,.25,.80) |
| 18 | Twilight | (.05,.03,.22) (.28,.15,.55) (.75,.40,.70) (1,.80,.65) | (.25,1,.70) | (.35,1,.55) |
| 19 | Copper | (.12,.04,.02) (.50,.20,.08) (.90,.50,.28) (.70,.95,.88) | (.15,.70,1) | (.20,.80,1) |
| 20 | Deep sea | (0,.02,.12) (.02,.12,.35) (.05,.50,.55) (.55,1,.65) | (1,.55,.10) | (1,.65,.15) |
| 21 | Peach | (.25,.08,.10) (.80,.30,.25) (1,.65,.45) (1,.95,.80) | (.30,.65,1) | (.55,.45,1) |
| 22 | Harlequin | (.80,.05,.10) (.05,.05,.08) (.95,.80,.10) (.10,.10,.14) (.10,.60,.25) (.15,.15,.20) (.20,.35,.95) (1,1,1) | (1,.30,.80) | (1,1,1) |
| 23 | Circuit | (0,.20,.10) (0,.55,.25) (.05,.15,.10) (.20,.95,.40) (0,.30,.30) (.85,.75,.10) (.10,.45,.20) (.80,1,.85) | (1,.35,.10) | (1,.30,.70) |
| 24 | Tropic | (0,.45,.50) (1,.35,.40) (.10,.75,.30) (1,.75,.10) (0,.60,.85) (1,.20,.60) (.55,.95,.20) (1,.98,.85) | (.45,.25,1) | (.60,.40,1) |
| 25 | Glitch | (0,.90,.90) (.10,0,.20) (1,0,.60) (0,.10,.25) (0,1,.45) (.20,0,.35) (1,.95,0) (1,1,1) | (1,.25,.10) | (1,.85,.20) |
| 26 | Stained glass | (.45,.05,.10) (.05,.20,.55) (.75,.50,.05) (.05,.40,.25) (.55,.10,.50) (.10,.50,.70) (.90,.30,.10) (1,.90,.60) | (.40,1,.60) | (1,1,1) |
| 27 | Wasp | (.90,.70,0) (.06,.05,.02) (1,.80,.05) (.10,.08,.03) (1,.88,.15) (.14,.11,.04) (1,.94,.35) (1,1,.85) | (.20,.50,1) | (.30,.90,1) |

Palettes with 4 stops are "smooth"; those with 8 are "abrupt" (each level band its own colour; Colour banding makes the edges hard).

### 9.2 Palette drift

Palette drift (0..120 s, default 0 = off; below 0.5 s counts as off). Above 0, the look moves through palettes of the same kind as the chosen one (smooth through smooth, abrupt through abrupt), starting from the chosen one, spending the set time on each. `phase += dt / seconds`; within each step the palette is held for the first 35%, then blends to the next with a smoothstep over the remaining 65%. To blend a 4-stop with an 8-stop palette, resample both to 8 stops (stop k of 8 = linear interpolation at position `k/8 * count` along black + stops). Accent and surround blend too.

### 9.3 Colours from the album cover

"Colours from the album cover" (Windows and Android, default off). When a cover is available, derive a look from the 256x256 cover:

1. For each pixel with `spread = max - min >= 0.02` (RGB 0..1): hue (0..1), `weight = spread * sqrt(max)`; add weight to one of 24 hue bins, and `weight * spread / max` to that bin's saturation sum; track `vivid += spread / max`.
2. If `vivid / pixelCount < 0.08` (a black-and-white cover): stops (.12,.12,.13) (.40,.40,.42) (.72,.72,.74) (1,1,1), bass (1,.2,.15), surround (.15,.75,1).
3. Smooth bins with neighbours at weight 0.5. First hue = strongest bin; second = strongest bin more than 3 bins away, or `first + 2` if that has less than 12% of the first's amount.
4. Saturation per hue = clamp(saturation sum / amount, 0.5, 0.95).
5. Stops: `hsv(a, s1, 0.32)`, `hsv(a, s1, 0.80)`, `hsv(b, 0.9 s2, 1.0)`, `hsv(b, 0.22, 1.0)`. Bass: `hsv(opposite, 0.85, 1)` where `opposite` is the hue opposite the circular mean of a and b; surround `hsv(opposite + 0.17, 0.75, 1)`.

When the track (cover) changes, the colours ease to the new look with τ = 0.5 s; changing palette by hand is immediate. With no cover, the chosen palette (and drift) is used. Cover colours take over from drift while showing.

---

## 10. Now playing, lyrics and track card

Only Windows and Android know what other apps are playing; on macOS these features are hidden.

### 10.1 What is playing

- **Windows:** System Media Transport Controls (the same data as the volume flyout): the current session's app id (for example `Spotify.exe`), title, artist, album, duration, playback state, timeline position and its "last updated" time; the cover thumbnail decoded and shrunk to 256x256 RGBA. The watcher runs on its own thread, wakes on session/media/playback/timeline events and also checks once a second. Players often deliver the cover a moment after the title, so ask for it up to 3 times as a track starts.
- Position is only reported now and then (Spotify roughly every 4.5 s, Tidal only at track start and on seek), so the app extrapolates: position = last reported + time since report (from the report's own timestamp) while playing; held while paused; a new track without a report counts as just started. Clamp to the duration.
- **Android:** a NotificationListenerService that does nothing itself is required for Android to grant "notification access"; the app then reads the active MediaSessions (title, artist, album, duration, PlaybackState position + update time, cover bitmap shrunk to 256x256) and reports the first player that is playing (or else the first). The app's own audio file reports itself (title/artist/album/cover from tags, or from a file name like `Artist - Title.mp3`) under the app id "AudioVis file". On Android 13+ a sideloaded app must first be allowed "restricted settings"; the panel explains how.
- The watcher is only started while something needs it: lyrics, cover colours, cover background, track card, or a pending fly-in.

### 10.2 Lyrics lookup (LRCLIB)

Off by default for privacy: while on, the title, artist, album and length of each track are sent to lrclib.net, and nothing else uses the network. The panel says so.

- Wait until the track details have been stable for 400 ms (players often announce the title before the artist), then look up on a background thread. Identify the app with a User-Agent `AudioVis/<version> (<project URL>)`, 10 s timeout.
- First `GET https://lrclib.net/api/get?track_name=&artist_name=&album_name=&duration=` (duration in whole seconds; empty fields omitted). 200 with non-empty `syncedLyrics` → use it. 200 without → note "instrumental" or "has the words but no timings". 404 → continue. Other status → error.
- Then `GET /api/search?track_name=&artist_name=` with the full title, and again with the plain title (cut at the first " (", " [" or " - "), taking the record with synced lyrics whose duration is within 3 s of the track's (closest wins). Versions of a different length would drift.
- Cache every result, including "nothing found", as a file in `<config>/lyrics/` named by an FNV-1a hash of the details. Retry misses after 7 days.
- Only line-synced or word-synced lyrics are shown; unsynced lyrics are never shown.
- Panel status line: "<App>: <title> by <artist>: looking for lyrics… / N lines of lyrics / <reason>".
- `--lyrics-file song.lrc` shows a local LRC file timed from app start (or the `.lrc` beside a given audio file). On Android, "Choose a lyrics file" picks an `.lrc` for the app's own audio file and remembers it for that file.

LRC parsing: lines `[mm:ss.xx]text` (also `[m:ss]` and `[mm:ss:xx]`); lines without a time are dropped; optional per-word times `<mm:ss.xx>` inside a line give word timing. Sort by start time.

### 10.3 Lyric timing and offset

- `now = position - LyricsOffset / 1000`. The offset (-1000..1000 ms in 10 ms steps, default 0) is **remembered per music app** (keyed by app id) and is not stored in presets. Switching app loads that app's offset (0 if never set).
- Never estimate per-word times. Lines with only line timing are shown a whole line at a time; the word highlight only happens with real word times.

### 10.4 Drawing lyrics

Size = LyricsSize % of picture height (default 5%), rounded to whole half points (min 16 px). Text uses the UI's default proportional font (Latin, Greek, Cyrillic; other scripts show as boxes).

Colours: take the look's stops sorted by luminance (0.2 R + 0.7 G + 0.1 B), brightest first; "mid" = second brightest lifted 35% towards white; "hot" = brightest lifted 60% towards white. Brightness × `(0.7 + 0.3 env)` (the words pulse with the bass) unless HDR or bass boost is off.

Opacity rules: `strength` = Lyrics strength (default 0.4; 0 hides everything). Words not being sung show at `0.8 * strength` (crawl: `min(1, 2.2 * strength)`). Everything is multiplied by `min(1, strength / 0.1)`. Each letter has a dark shadow copy at four diagonal offsets of `max(1, 0.045 size)` with alpha `0.75 * strength`.

The **active** element (the word being sung where word times exist; otherwise the current line's rows for up to 6 s or until the next line) comes forward, scaled by `min(1, Active / 0.75)` (Active line strength default 0.5):

- `forward = smooth((now - start) / 0.07) * (now < end ? 1 : exp(-(now - end) / 0.12))`; `kick = exp(-(now - start) / 0.22)` after it starts.
- Colour `mix(mid, hot, forward)`; alpha rises to 1 with forward. In word-timed lines, words still to come hang back at 75%.
- It swells by `1 + forward * (0.05 + 0.12 kick + 0.04 bass)` about the word's centre and baseline (wider only up to 12% of size per word width), and lifts by `0.06 size * forward`.
- A soft halo: 16 offset copies in the hot colour (two rings, radius `0.035 size (1 + bass)` and half that), alpha `0.06 * max(1, Active / 0.75) * forward`.

**Places** (Lyrics place, default Bottom):

- *Top / Middle / Bottom*: the current line centred (wrap at 86% of the width) at `top + max(16% height, 2.6 size)`, the centre, or `bottom - max(16% height, 2.6 size)`. Each line arrives 150 ms before its time, fading/rising in over the second half of that lead. The previous line moves up out of the way and fades over 0.5 s. With "Show the next line" (default on), the next line is drawn at half size below. A current line left standing over 10 s dims by 65% over 2 s. Lines not word-timed are drawn at 70%.
- *Circle*: lines laid out unwrapped and bent onto a circle of radius `max(min(0.40 shorter, 0.5 shorter - 1.35 size), 2 size)` about the centre, reading clockwise; the current line scrolls past 12 o'clock as it is sung (with word times, each word reaches the top as it is sung; without, it crosses in about `max(2 s, 0.15 s per character)` then the next line waits at the top). Earlier lines leave anticlockwise, later ones arrive clockwise; letters fade between 55° and 80° either side of the top; 1.6 size gap between lines. In 3D the circle lies on the ground (z = 0) on the far side from the camera, projected with the same camera, so the words tilt, turn and fly with it. With "Letters stand up in 3D" (`lyrics_upright`, on by default) only each letter's middle is projected onto the ground; the letter keeps its own shape, scaled by `clamp(1.3 / depth, 8 px / size, 1.8)` and rotated to follow the projected circle's on-screen direction (taken from points 0.02 rad either side, flipped if it runs right to left), so steep tilts do not squash it. Off, every corner of every letter is projected onto the ground.
- *Crawl*: yellow (1, 0.86, 0.16) text laid back on a plane like a space-film opening crawl, in a bold gothic system font (Franklin Gothic Medium on Windows; no font shipped). Near size `1.7 * size`, block 80% of width, line gap 0.45 near size. The horizon is 8% of the height above the top of the picture. A point `d` down the page is at distance `1.2 + (rolled - d) / (0.75 height)`; screen position `x = centre + x_page / distance`, `y = horizon + (bottom - horizon) / distance`; hidden nearer than 0.6. The page rolls by one line plus gap over the time to the next line (0.3..6 s). Lines fade out between distances 1.45 and 3.8. Lines around the current one are dimmed by `1 - 0.65 Active`. "Justify the crawl": each line is broken into rows of about equal length so none needs shrinking far, each row scaled 0.7..1.6x to fill the block, leftover width shared between words (weight 5) and letters (weight 1) up to a limit, so a very short line stays centred rather than being pulled apart.

### 10.5 Track card

"Show each track's title as it starts" (default on, Windows/Android): when a new track (different app/title/artist) starts, show a card in the top-right corner for 7 s: rounded rectangle (radius 8, black 150/255 alpha), cover (rounded corners 7% with 5% soft edge, side = max(text height, 56 px)) and title (20 px white), artist (15 px, grey 210), album (12 px, grey 150), wrapping at 30% of the width. It fades in over 0.4 s while sliding 20 px in from the right, and fades out over the last 1.2 s.

"Fly the title in from the distance" (default off): instead, cover (420 units) over title (56) and artist (36), laid out centred, start as a dot far ahead and approach: `near += pace * dt` where pace is the star flight rate clamped to 0.1..0.2 when stars are flying, else 0.14; height share `1.15 * 0.003^(1 - near)` (exponential growth like a steady approach); opacity `smooth(near / 0.12) * (1 - smooth((near - 0.78) / 0.22))`; centred on the point the stars stream from. F5 or the controller's PLAY button flies the current track in on demand, even with the track card off.

---

## 11. MIDI control

### 11.1 Connection

- Desktop: connect to the first MIDI input whose name contains "nanoKONTROL2" (or the `--midi-port` text). Android: any MIDI input; re-scan every 2 s for plug/unplug.
- Only Control Change messages on any channel are used (status `0xBn`, 3 bytes: cc, value).
- Panel shows "Connected: <port>" / the error / "Not connected", and the last message ("last message: CC n = v").

### 11.2 Default mapping (nanoKONTROL2 factory CCs)

| Strip | Fader (CC 0-7) | Knob (CC 16-23) |
|---|---|---|
| 1 | Range | Contrast curve |
| 2 | Note sharpening (whole spectrum) | Speed vs pitch detail |
| 3 | Bass boost amount | Bass glow |
| 4 | Decay / persistence | Smoothing between bins |
| 5 | Combine blend | Highest frequency |
| 6 | Palette | Colour banding |
| 7 | 3D tilt | 3D height |
| 8 | 3D orbit speed | 3D flight speed |

| Button (CC) | Action |
|---|---|
| S1..S8 (32..39) | Flip x, Flip y, Mirror next, Stereo, Auto-gain, Bass boost, Reverse palette, Show/hide panel |
| R1 (64) | Shape next (cross/circle) |
| R6 (69) | Bass trigger next (Bass/Kick); lit when Kick |
| Track < > (58, 59) | Previous / next palette |
| Marker SET (60) | Lyrics on/off |
| Marker < > (61, 62) | Lyrics offset -10 / +10 ms |
| PLAY (41) | Fly the title in |

Every other slider has no default control. The full list of assignable button actions is: Flip x, Flip y, Mirror next, Shape next, Stereo, Auto-gain, Bass boost, Bass trigger next, Reverse palette, Palette previous, Palette next, Toggle panel, Toggle controller picture, Toggle lyrics, Lyrics earlier, Lyrics later, Fly title.

### 11.3 Behaviour

- **Buttons are toggles:** every message from a button cc counts as one press (the nanoKONTROL2 sends on press and release in momentary mode; the user sets toggle mode, or accept double presses). Record press time to flash the button on the controller picture for 180 ms.
- **Continuous controls:** normalise by the highest value that control has sent (starting at 125, since some faders stop short of 127). Map normalised 0..1 through the setting's range, logarithmically for settings marked log (frequencies and times) and linearly otherwise; Palette rounds to a whole palette; Lyrics offset rounds to 10 ms.
- **Soft pickup:** faders aren't motorised, so a control only takes over a setting once it crosses the setting's current position (or comes within 3% of it). After a preset load, reset, GUI change or MIDI learn, the pickup is released for the affected controls.
- Controller changes set the *target*; the in-use value glides there with τ = 30 ms (Section 3.2), so stepped faders move smoothly.
- **MIDI learn:** right-click a slider → "MIDI learn", then move any control; it is bound (removing that setting's previous binding and any button bound to that cc) and picked up immediately. "Clear MIDI binding" and "Reset to default" are in the same menu. Bound sliders show "[CC n]" after their name and their description adds "On the controller: fader n / knob n / control n".
- "Restore default controller mapping" resets all bindings. Actions added in newer versions get their default button on load if that cc is free and the action isn't bound elsewhere.
- Bindings (cc → setting key, cc → action) are saved in settings, not presets.

### 11.4 Controller picture

F4 or the "Controller" button draws a nanoKONTROL2 across the bottom of the picture (94% of width, max 1180 px, 4:1, dark translucent body): transport block on the left (track < >, CYCLE, marker SET < >, << >> STOP PLAY REC), eight strips each with a knob (300° travel from 7 to 5 o'clock), S/M/R buttons and a fader, every control labelled with a short name of its job. White marks show where the hardware is; blue (90, 200, 255) marks show where the setting is; lit buttons (255, 86, 60) are switches that are on. Hovering shows the control's description; right-clicking gives a menu to assign any setting (knob/fader) or action (button), or unassign.

---

## 12. User interface

### 12.1 Window and picture

- Title "AudioVis", 1280 x 720 initially, panel shown. The picture fills everything left of the panel. Fullscreen via F11 or `--fullscreen` (requested once the window is up, around frame 30, because asking at creation was not honoured). Esc leaves fullscreen.
- Right-click (Android: long-press) the picture: palette menu (radio list of all palettes), "Reverse", "Show controls (Tab)".
- FPS counter (F2): "N fps   x.x ms" (smoothed frame time, factor 0.05) top-left, white on a black drop shadow, monospace 16 px. FPS graph (F3): 240 x 72 px dark panel under it with the last 240 frames' FPS as a green line (120, 255, 140), a faint line at the mean, top label = max(mean x 1.25, 30), footer "last 2 s: mean N, lowest N".

### 12.2 Keyboard

| Key | Action |
|---|---|
| Tab or F1 | Show/hide the settings panel |
| F2 / F3 / F4 | FPS counter / FPS graph / controller picture |
| F5 | Fly the playing track's cover and title in now |
| F11 | Toggle fullscreen; Esc leaves fullscreen |

### 12.3 Android touch

Tap the picture: hide/show panel. Horizontal swipe over 60 points: next (left swipe) or previous palette. Press and hold the picture: palette menu. Press and hold a slider: MIDI learn / clear / reset. Double-tap a slider: default. Runs landscape (sensorLandscape), immersive full screen; a crash is reported on next launch (see 14.3).

### 12.4 Settings panel

A fixed 300 px panel on the right, vertically scrolling. At the top: heading, a one-line shortcut hint, toggle "Descriptions on hover: on/off", buttons "FPS counter", "Controller", "FPS graph", tick boxes "Show each track's title as it starts" (+ "Fly the title in from the distance" when ticked), "HDR output" (Windows; label explains restart), "Vsync" (label explains restart), and a status line "N fps   analysis x.xx ms   <GPU name (backend)>".

Then foldable sections (click the heading, shown with "-"/"+"; folded state is saved), in this order and with these contents:

1. **Audio source**: source picker (desktop: default output, "Chosen output devices" with a scrolling tick list of every output device, each input device, test signal; Android: radio buttons and "Choose a file"), per-device status and meters, a note that only the first two channels are used, errors in light red, Stereo tick box, and when stereo is on: Stereo emphasis, Surround colour amount, "Custom surround colour" + colour swatch (ticking it starts from the palette's surround colour).
2. **Level**: "Auto-gain (now N dBFS)" showing the live reference; Reference level, Auto-gain speed, Range, Slope, Contrast curve, Master brightness.
3. **Notes and timing**: Bass note sharpening, Bass window, Note sharpening (whole spectrum), Speed vs pitch detail.
4. **Bass boost**: "On"; "Follows: Bass | Kick"; Bass boost amount, Bass cutoff, Bass release, Bass glow; Kick sensitivity and Kick min interval (only when following Kick); "Pulse from the middle | Fill dark areas"; "Bass also flares the whole frame"; "Custom bass colour" + swatch (starts from the palette's accent).
5. **Picture**: "Shape: Cross | Circle"; in circle, a note and Circle: angular pattern; Mirror combo (Off, Four quadrants, Left / right, Top / bottom); Flip x, Flip y; Combine blend, Decay / persistence, Smoothing between bins, Lowest frequency, Highest frequency (shown in Hz: `27.5 * 2^value`).
6. **3D (experimental)**: 3D tilt, 3D height, 3D orbit speed, 3D flight speed, 3D flight depth, 3D flight look ahead, 3D storm; "Surface: Matte | Gloss | Metal | Glass"; Surface strength (not for Matte).
7. **Colour**: Palette (slider showing the palette name), "Colours from the album cover" (Windows/Android), Palette drift, Colour banding, Bloom, "Background: Black | Album cover" (cover option Windows/Android only), Background brightness (when not Black), HDR base and peak brightness and "HDR test pattern" (only while HDR is active), Reverse palette.
8. **Starfield**: Show stars; when on: Star brightness, Star density, Star size variety, Star flight speed, Star flight bass, Star flight turn, Star flight turn hold.
9. **Lyrics** (Windows/Android): Show lyrics; when on: status line, Android permission/file helpers, "Place: Top | Middle | Bottom | Circle | Crawl", "Letters stand up in 3D" (Circle only), "Justify the crawl" (Crawl only), Lyrics size, Lyrics strength, Active line strength, "Show the next line", Lyrics sync offset, and a note that the offset is per app. Always: "Lyrics come from LRCLIB (lrclib.net) and remain the copyright of their owners."
10. **Presets**: name box (only letters, digits, space, - and _ kept) + Save (replaces same name); a button per saved preset (sorted by name) to load it; "Reset everything to defaults" (presets untouched).
11. **MIDI controller**: status, last message, a hint about MIDI learn and pickup, "Restore default controller mapping".

Every slider:

- Label = setting name, plus "[CC n]" when bound, or "[move a control…]" while learning; value box with unit suffix.
- Logarithmic travel for settings marked log.
- A small tick mark above and below the track at the default position.
- Double-click the track: back to default. Right-click: MIDI learn / Clear MIDI binding / Reset to default.
- Any change by hand sets the value immediately (no glide) and releases its MIDI pickup.

**Descriptions on hover** (on by default): after the pointer rests 0.45 s on a control, its description fades in (0.18 s) in a 320 px popup to the left of the control, over the picture, never covering the panel. Every setting and switch has a plain-language description (the "What it does" column in Section 15 gives the gist; write a full sentence or two for each, saying what low and high values do and the controller assignment).

---

## 13. Command line and self-test

### 13.1 Options (desktop)

| Option | Meaning |
|---|---|
| `--list-devices` | Print output and input device names, then exit |
| `--default-output` | Capture the default output device |
| `--outputs "Name A;Name B"` | Capture the named output devices, summed |
| `--test-signal` | Use the built-in test signal |
| `--fullscreen`, `--hide-panel` | Start fullscreen / with the panel hidden |
| `--stereo`, `--circle`, `--underlay`, `--kick` | Start with stereo on / circle view / Fill dark areas style / Kick trigger |
| `--controller` | Start with the controller picture showing |
| `--fps` | FPS counter and graph (first run or self-test only) |
| `--hdr` | Ask for HDR output on this run (Windows) |
| `--no-vsync` | Uncap the frame rate for this run |
| `--midi-port NAME` | Use the MIDI input whose name contains NAME |
| `--set key=value` | Set any slider by key (repeatable), e.g. `--set bass_amount=2` |
| `--lyrics`, `--lyrics-file song.lrc` | Show lyrics this run / show a local LRC file timed from start |
| `--lyrics-place NAME`, `--lyrics-justify` | Lyrics place / justified crawl |
| `--cover-colours`, `--track-card`, `--track-card-fly`, `--fly-title`, `--stars`, `--background NAME`, `--material NAME` | Self-test helpers for switches that aren't sliders |
| `--selftest out.png --seconds N` | Run on default settings for N seconds (default 3), save a screenshot, print timings, exit |
| `--show-hint key` | Show that slider's description in the self-test screenshot |

Unknown options are reported and ignored. The release build on Windows has no console window, but attaches to the parent terminal if started from one, so `--list-devices` and the self-test print there.

### 13.2 Self-test output

Self-tests ignore saved settings (always defaults plus command-line overrides) and don't save on exit. After N seconds: screenshot to the path, then print: resolution, frames, fps, smoothed frame ms, analysis ms, sample rate, GPU adapter, MIDI port, audio errors; per source: name, format, receiving, peaks; over the last 3 s: frame count, median, 99th percentile, worst frame time and the count over 9 ms; lyrics status; cover colours as hex; pixels per point, fullscreen, monitor size. Also save the playing cover beside the screenshot. Use this in CI (the macOS and Android workflows run it and keep the screenshot).

---

## 14. Persistence and platform details

### 14.1 Where things are kept

| Platform | Folder |
|---|---|
| Windows | `%APPDATA%\AudioVis\` |
| macOS | `~/Library/Application Support/AudioVis/` |
| Android | the app's internal data directory |
| Linux | `$XDG_CONFIG_HOME/AudioVis/` or `~/.config/AudioVis/` |

- `settings.json`: written on exit (Android: every 3 s if changed, because Android can end the app without warning). Contents: `params` (as a preset, below), `bindings` (`continuous`: cc → setting key, `buttons`: cc → action), `source`, `show_hints`, `show_fps`, `show_fps_graph`, `collapsed` (section names), `vsync`, `show_surface`, `hdr`, `lyrics`, `lyrics_offsets` (app id → ms), `track_card`, `track_card_fly`. Missing fields take defaults so old files keep loading. `vsync`, `hdr` and `params.values.hdr_base` are read before the window opens.
- `presets/<name>.json`: `values` (a map from setting key to value, so presets survive new settings being added; unknown keys ignored, missing keys default) plus every switch and choice: `shape`, `mirror`, `flip_x`, `flip_y`, `stereo`, `auto_gain`, `bass_boost`, `reverse_palette`, `bass_flare`, `bass_style`, `bass_trigger`, `bass_colour` (null or RGB), `surround_colour` (null or RGB), `lyrics_preview`, `lyrics_place`, `lyrics_justify`, `lyrics_upright`, `palette_from_cover`, `backdrop`, `stars`, `material`. Presets do **not** hold the audio source, controller mapping, whether lyrics are shown, or the lyrics offset (loading a preset keeps the current offset).
- `lyrics/`: lookup cache (10.2).
- Values are clamped to their ranges when loaded.

### 14.2 Errors

- If the GPU can't start (no Vulkan/Metal or the wgpu renderer isn't available): a message box "AudioVis couldn't start the graphics card. It needs a GPU with Vulkan support and an up-to-date driver." with the error.
- A panic shows a message box "AudioVis hit a problem and has to close." with the details (desktop), since there's no console.

### 14.3 Android specifics

- `StartActivity` (launcher) goes straight to `MainActivity` unless the last run stopped by itself; then it first shows what is known (a `crash.txt` the app wrote as it failed, Android's ApplicationExitInfo record decoded to readable text, and `last-run.txt`, a log of how far the run got) with a button to share it.
- `MainActivity` is a NativeActivity running the Rust library; it handles runtime permissions (RECORD_AUDIO), the screen-capture consent, the foreground capture service, file and lyrics-file pickers (SAF; keep persistable read permission), media session watching, and `httpGet(url, userAgent)` for lyrics (Android's own TLS). Config changes (rotation, keyboard, density etc.) must not restart the activity.
- PowerVR fix: on some GPUs the surface could be configured a second time before the GPU finished earlier work, crashing at start; retry configuring the surface rather than failing.
- Permissions: RECORD_AUDIO, FOREGROUND_SERVICE, FOREGROUND_SERVICE_MEDIA_PROJECTION, INTERNET (only used while lyrics are on). Optional features: microphone, MIDI, USB host.

---

## 15. Complete settings reference

### 15.1 Continuous settings

`Key` is the stable name used in presets, `--set` and MIDI bindings. "Log" means logarithmic slider and controller travel.

| Key | Name | Unit | Min | Max | Default | Log | What it does |
|---|---|---|---|---|---|---|---|
| slope | Slope | dB/oct | -3 | 3 | 0 | | Tilts bass/treble balance about the middle of the spectrum; positive brings out treble |
| range | Range | dB | 20 | 90 | 40 | | How far below full brightness still shows; smaller = more contrast and black |
| reference | Reference level | dBFS | -60 | 12 | -12 | | Level at full brightness when auto-gain is off |
| auto_gain_speed | Auto-gain speed | dB/s | 0.5 | 40 | 4 | yes | How fast auto-gain turns back up after loud passages |
| contrast | Contrast curve | | 0.4 | 3 | 1.2 | | Exponent from level to colour; above 1 keeps quiet sound dark |
| brightness | Master brightness | x | 0 | 2 | 1 | | Overall brightness, applied last |
| bass_amount | Bass boost amount | | 0 | 2 | 0.5 | | Strength of the bass effect; above 1 floods the frame |
| bass_cutoff | Bass cutoff | Hz | 40 | 400 | 150 | yes | Low-pass cutoff of the bass meter (Bass trigger) |
| bass_release | Bass release | ms | 10 | 500 | 60 | yes | How long the bass effect takes to die away |
| bass_glow | Bass glow | | 0 | 1 | 0.3 | | Pulse reach / how dim an area can be and still fill / flare glow |
| decay | Decay / persistence | ms | 0 | 600 | 0 | | How long sound lingers; 0 snaps off |
| combine | Combine blend | | 0 | 1 | 0 | | 0 needs both frequencies; 1 lets one light its row and column |
| freq_low | Lowest frequency | oct | 0 | 8 | 0 | | Bottom of displayed range (octaves above 27.5 Hz; shown in Hz) |
| freq_high | Highest frequency | oct | 1 | 9 | 9 | | Top of displayed range |
| smoothing | Smoothing between bins | bins | 0 | 6 | 1.5 | | Gaussian blur across bins |
| palette | Palette | | 0 | 27 | 0 | | Palette index (whole numbers; slider shows the name) |
| angular | Circle: angular pattern | | 0 | 1 | 0.5 | | Second frequency round the ring in the circle view |
| banding | Colour banding | | 0 | 1 | 0 | | 0 smooth, 1 hard-edged bands |
| bass_window | Bass window | ms | 100 | 1000 | 200 | yes | Cap on the longest analysis window; applies after the slider settles |
| bass_sharpen | Bass note sharpening | | 0 | 1 | 0.3 | | Redraw smeared low notes as thin lines |
| sharpen | Note sharpening (whole spectrum) | | 0 | 1 | 0.2 | | Thin every note to a line |
| detail | Speed vs pitch detail | | 0.25 | 1 | 0.25 | yes | Window length factor; lower = faster, blurrier |
| stereo_emphasis | Stereo emphasis | | 0 | 1 | 1 | | How strongly panned sound is pushed to its side |
| surround_amount | Surround colour amount | | 0 | 1 | 1 | | How strongly out-of-phase sound takes the surround colour |
| tilt | 3D tilt | deg | 0 | 70 | 0 | | 0 is flat; higher tips the camera, loudness becomes height |
| relief_height | 3D height | | 0 | 1 | 0.6 | | Height of the loudest parts |
| orbit | 3D orbit speed | deg/s | -30 | 30 | 0 | | Camera circles the centre |
| flight | 3D flight speed | | 0 | 2 | 0 | | Camera flies a wandering path; overrides tilt/orbit |
| storm | 3D storm | | 0 | 1 | 0 | | Raindrops, splashes, run-off and pools |
| flight_depth | 3D flight depth | | 0 | 1 | 0 | | 0 above and around, 1 down among the peaks |
| look_ahead | 3D flight look ahead | | 0 | 1 | 0 | | 0 looks at the centre, 1 along the path |
| hdr_base | HDR base brightness | nits | 80 | 500 | 200 | yes | Brightness of ordinary colours and the panel in HDR |
| hdr_peak | HDR peak brightness | nits | 200 | 2000 | 1000 | yes | Brightness of the very loudest parts in HDR |
| lyrics_size | Lyrics size | % of height | 2 | 12 | 5 | | Height of the line being sung |
| lyrics_offset | Lyrics sync offset | ms | -1000 | 1000 | 0 | | Earlier (negative) or later; 10 ms steps; per music app |
| lyrics_strength | Lyrics strength | | 0 | 1 | 0.4 | | How much the lyrics show; 0 hides them |
| bloom | Bloom | | 0 | 1 | 0.3 | | Soft glow from bright parts; 0 off |
| backdrop_amount | Background brightness | | 0 | 1 | 0.4 | | Brightness of the cover background |
| palette_drift | Palette drift | s | 0 | 120 | 0 | | Seconds per palette while drifting; 0 off |
| surface_amount | Surface strength | | 0 | 1 | 1 | | How far the 3D material look goes |
| star_speed | Star flight speed | | 0 | 6 | 0 | | Fly forward through the stars; 6 = streaks |
| star_bass | Star flight bass | | -1 | 1 | 0 | | Bass hits surge (up to 5x) or hold back the flight |
| star_brightness | Star brightness | | 0 | 1 | 0.4 | | |
| star_density | Star density | | 0 | 1 | 0.5 | | |
| star_variety | Star size variety | | 0 | 1 | 0.5 | | 0 alike; 1 mostly small, a few large |
| star_turn | Star flight turn | | 0 | 1 | 0 | | Bass hits throw the flight into a turn |
| star_turn_hold | Star flight turn hold | s | 0 | 4 | 0 | | How long a turn is held before straightening |
| lyrics_active | Active line strength | | 0 | 1 | 0.5 | | How much the line/word being sung stands out |
| kick_sensitivity | Kick sensitivity | | 0 | 1 | 0.5 | | Kick trigger: how readily a sound counts as a kick |
| kick_interval | Kick min interval | ms | 30 | 500 | 100 | yes | Kick trigger: shortest time between hits |

### 15.2 Switches and choices (stored in presets)

| Key | Name | Values | Default |
|---|---|---|---|
| shape | Shape | Cross, Circle | Cross |
| mirror | Mirror (cross only) | Off, Quadrants, LeftRight, TopBottom | Quadrants |
| flip_x, flip_y | Flip x, Flip y | bool | off |
| stereo | Stereo | bool | **on** |
| auto_gain | Auto-gain | bool | on |
| bass_boost | Bass boost | bool | on |
| reverse_palette | Reverse palette | bool | off |
| bass_flare | Bass also flares the whole frame | bool | off |
| bass_style | Style | Pulse, Underlay ("Fill dark areas") | Pulse |
| bass_trigger | Follows | Bass, Kick | Bass |
| bass_colour | Custom bass colour | null or RGB | null (palette accent) |
| surround_colour | Custom surround colour | null or RGB | (1, 0, 0) |
| lyrics_preview | Show the next line | bool | on |
| lyrics_place | Place | Top, Centre ("Middle"), Bottom, Circle, Crawl | Bottom |
| lyrics_justify | Justify the crawl | bool | off |
| lyrics_upright | Letters stand up in 3D | bool | on |
| palette_from_cover | Colours from the album cover | bool | off |
| backdrop | Background | Off ("Black"), Cover | Off |
| stars | Show stars | bool | off |
| material | Surface | Matte, Gloss, Metal, Glass | Matte |

### 15.3 App settings (not in presets)

Audio source (default output on desktop, test signal on Android first run), Vsync on, HDR off, Descriptions on hover on, FPS counter/graph off, controller picture off, Show lyrics off, per-app lyrics offsets, Show track title on start on, Fly the title in off, folded sections none, MIDI bindings default.

### 15.4 Fixed constants (no control)

36 bins/octave, 9 octaves from 27.5 Hz; window minimum 32 samples; silence -140 dB; absolute gate -90 dBFS; relative gate 70 dB below the loudest bin; auto-gain floor -55 dBFS; bass meter window 23.2 ms; bass range 30 dB; flare 0.5x to 1.45x; soft-combine floor 0.35; stereo smoothing 150 ms and 6 bins; parameter glide 30 ms; transform rebuild after 0.3 s still; max 24,000 raindrops; cover 256x256.

---

## 16. Packaging and delivery

- **Windows installer** (Inno Setup 6): installs to Program Files\AudioVis (admin, x64 only, Windows 10+), Start menu shortcuts for AudioVis, "AudioVis guide" (an HTML page built from the README with developer-only sections removed) and uninstall, optional desktop icon. Silently installs the Visual C++ 2015-2022 x64 runtime if the registry says it's missing. Refuses to install, with a friendly message, if `vulkan-1.dll` isn't in System32 (no Vulkan driver). Offers to launch the app and opens the guide at the end. Output `AudioVis-Setup-<version>.exe`. The exe is unsigned (Windows SmartScreen "More info → Run anyway").
- **macOS**: build `aarch64-apple-darwin` and `x86_64-apple-darwin` with `MACOSX_DEPLOYMENT_TARGET=14.6`, `lipo` into a universal binary in `AudioVis.app` with an Info.plist (version, minimum OS, `NSAudioCaptureUsageDescription` and `NSMicrophoneUsageDescription` strings), ad-hoc codesign unless a Developer ID is given, and package as a compressed DMG with an Applications link (retry `hdiutil` on "Resource busy"). CI on GitHub Actions (macos runner) builds it and runs a self-test screenshot.
- **Android**: build the Rust library as a `cdylib` for `aarch64-linux-android` and `x86_64-linux-android` (NDK), package with Gradle (JDK 17, Gradle 8.9+) and the Java layer into an APK. Signed with a keystore from environment/CI secrets (`ANDROID_KEYSTORE_*`), or a throwaway key otherwise (a differently signed build won't install over an older one). CI builds it, starts it in an emulator, and keeps a screenshot and the app's log.
- Version in one place (the crate version), shown in the installer names and the lyrics User-Agent. Keep a CHANGELOG.
- Licence intent: MIT for the project, with third-party notices for dependencies (also shipped in the installer). Bundled lyrics are never redistributed; they are fetched for display only.

---

## 17. Acceptance checklist

A build meets this spec when:

1. With the test signal, the cross view (defaults) shows a black background, a lattice of bright points for the chord about a third of the way out from the centre, a pulse in the Ember palette's cyan bass colour from the centre on every kick, a moving bright area for the bass line near the centre, and the chord leaning left/right with the pan; the hi-hats, being out of phase, tint towards red (the surround colour).
2. A 1 kHz tone burst appears within one frame of arriving in the ring buffer (no waiting on long windows); a full-scale sine at a bin's centre frequency reads about 0 dBFS in that bin.
3. Silence (or a paused player with loopback) gives a black picture within about 60 ms.
4. At 3840 x 2160 with vsync on a 120 Hz+ display, the flat views hold the refresh rate (self-test: 99th percentile and worst frame times within the refresh interval, about 8.3 ms at 120 Hz), and analysis takes under 1 ms.
5. All kick-detector tests in 5.6 pass.
6. Every setting in Section 15 is in the panel, saved in presets by key, settable with `--set`, MIDI-learnable, and resets to its default on double-click.
7. Default nanoKONTROL2 mapping works with soft pickup; the controller picture shows hardware and setting positions.
8. Settings survive restart; presets load across versions with missing or extra keys.
9. With lyrics on and a player reporting a track with synced lyrics on LRCLIB, lines appear about 150 ms before they're sung, and the per-app offset is remembered.
10. Turning on 3D tilt shows the same picture as terrain without holes or stepped-over thin walls.

---

## 18. Design history and rationale

Useful context for why things are the way they are:

- The project started as a 3D "spiral tunnel" (angle = pitch class, radius = octave, depth = time, 4 s of history). Offline previews looked sluggish next to SPAN, so it was dropped in favour of a flat, history-free view: first an "octave grid", then the **cross** (frequency × frequency), which was chosen. The bass flare and then the four-quadrant mirror were added on request; Flip Y was also liked. Experimental 3D was later built *on top of* the cross rather than replacing it.
- A plain FFT was rejected because it squeezes the bottom octaves (where bass lines and chords live) into a handful of points. The variable-Q transform with right-aligned windows keeps pitch layout and responsiveness.
- The bass effect deliberately doesn't use the spectrum: even capped, low bins are too slow, and a kick drawn 200 ms late looks wrong. The waveform Butterworth + 23 ms RMS is the "fast bass".
- The plain bass meter fires on held bass notes, hence the kick trigger. Neural beat trackers (BeatNet, Beat This!, madmom) were researched and rejected for now: they predict from tempo (the app should only react), need seconds to lock, and some model licences are non-commercial or GPL.
- Lyrics: Windows SMTC + LRCLIB was chosen; Spotify/Tidal private lyrics endpoints (terms of service), Musixmatch's free tier (unsynced, partial) and the Spotify Web API (developer-mode limits) were rejected. Estimated per-word timing was removed at the user's request because it didn't stay with the singer.
- Early additive 3D rendering overflowed 16-bit float where walls were edge-on; the map now stores coarse + remainder and the colour is clamped.

## 19. Ideas not built yet

- A second nanoKONTROL2 layer switched by CYCLE, putting the newer sliders on faders and knobs, plus buttons for bass style, flare, 3D on/off, flight, storm, FPS, presets (R2..R8, marker < >), freeze picture, fullscreen and screenshot. Proposal only.
- Optional causal beat tracking as a third bass trigger.
- Different spectra per axis (left channel on x, right on y), which the two-row data layout already allows.
- A palette editor and more 3D materials (explicitly agreed not to build for now).

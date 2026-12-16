//! Offline/real-time music analysis: FFT, log bands, envelopes, beat/bass
//! detection and tempo estimation. Pure Rust, no audio or DSP dependencies.

use std::collections::VecDeque;
use std::f32::consts::TAU;

use sonora_core::audio::{BAND_MAX_HZ, BAND_MIN_HZ};
use sonora_core::{AudioFrame, AudioSettings, BAND_COUNT, WAVE_COUNT};

/// FFT window length. 2048 samples at 48 kHz is ~42.7 ms.
pub const FFT_SIZE: usize = 2048;
/// Samples advanced between analysed frames. 512 at 48 kHz is ~10.7 ms (~94 Hz).
const HOP: usize = 512;
const MAX_HISTORY: usize = 64;
const BASS_HISTORY: usize = 48;

const GROUPS: [(f32, f32); 5] = [
    (30.0, 140.0),
    (140.0, 400.0),
    (400.0, 1200.0),
    (1200.0, 3500.0),
    (3500.0, 16_000.0),
];

/// In-place radix-2 Cooley–Tukey FFT plan with precomputed twiddles and bit reversal.
pub(crate) struct FftPlan {
    n: usize,
    bitrev: Vec<usize>,
    cos: Vec<f32>,
    sin_neg: Vec<f32>,
}

impl FftPlan {
    pub(crate) fn new(n: usize) -> Self {
        debug_assert!(n.is_power_of_two());
        let bits = n.trailing_zeros();
        let mut bitrev = vec![0usize; n];
        for (i, slot) in bitrev.iter_mut().enumerate() {
            *slot = i.reverse_bits() >> (usize::BITS - bits);
        }
        let mut cos = vec![0.0f32; n / 2];
        let mut sin_neg = vec![0.0f32; n / 2];
        for k in 0..n / 2 {
            let angle = TAU * k as f32 / n as f32;
            cos[k] = angle.cos();
            sin_neg[k] = -angle.sin();
        }
        Self {
            n,
            bitrev,
            cos,
            sin_neg,
        }
    }

    /// Forward transform. `re` and `im` must have length `n`.
    pub(crate) fn transform(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        debug_assert_eq!(re.len(), n);
        debug_assert_eq!(im.len(), n);
        for i in 0..n {
            let j = self.bitrev[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2usize;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..half {
                    let wr = self.cos[k * step];
                    let wi = self.sin_neg[k * step];
                    let a = start + k;
                    let b = a + half;
                    let br = re[b];
                    let bi = im[b];
                    let tr = wr * br - wi * bi;
                    let ti = wr * bi + wi * br;
                    let ar = re[a];
                    let ai = im[a];
                    re[a] = ar + tr;
                    im[a] = ai + ti;
                    re[b] = ar - tr;
                    im[b] = ai - ti;
                }
            }
            len <<= 1;
        }
    }
}

fn bin_range(f_lo: f32, f_hi: f32, sample_rate: f32, max_bin: usize) -> (usize, usize) {
    let lo = ((f_lo * FFT_SIZE as f32 / sample_rate).floor() as usize).clamp(1, max_bin - 1);
    let hi = ((f_hi * FFT_SIZE as f32 / sample_rate).ceil() as usize).clamp(lo + 1, max_bin);
    (lo, hi)
}

fn rms_range(mags: &[f32], lo: usize, hi: usize) -> f32 {
    let mut sum = 0.0f32;
    let mut count = 0usize;
    for &m in &mags[lo..hi] {
        sum += m * m;
        count += 1;
    }
    if count == 0 {
        0.0
    } else {
        (sum / count as f32).sqrt()
    }
}

/// Map a linear amplitude to 0..1 over a decibel range `floor_db..0 dB`.
fn db_norm(amplitude: f32, floor_db: f32) -> f32 {
    let db = 20.0 * amplitude.max(1e-9).log10();
    ((db - floor_db) / -floor_db).clamp(0.0, 1.0)
}

fn history_stats(history: &VecDeque<f32>) -> (f32, f32) {
    if history.is_empty() {
        return (0.0, 0.0);
    }
    let n = history.len() as f32;
    let mean = history.iter().sum::<f32>() / n;
    let var = history.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
    (mean, var.max(0.0).sqrt())
}

fn follow(prev: f32, target: f32, attack: f32, release: f32) -> f32 {
    let alpha = if target > prev { attack } else { release };
    prev + (target - prev) * alpha
}

fn estimate_tempo(intervals: &VecDeque<f32>) -> f32 {
    if intervals.is_empty() {
        return 0.0;
    }
    let mut sorted: Vec<f32> = intervals.iter().copied().collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = sorted.len() / 2;
    let median = if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) * 0.5
    } else {
        sorted[mid]
    };
    if median <= 0.0 {
        0.0
    } else {
        (60.0 / median).clamp(45.0, 210.0)
    }
}

/// Stateful audio analyser. Feed it mono samples at the configured sample rate.
pub struct Analyzer {
    sample_rate: f32,
    fft: FftPlan,
    window: Vec<f32>,
    window_sum: f32,
    ring: Vec<f32>,
    ring_pos: usize,
    pending: Vec<f32>,

    raw: Vec<f32>,
    fft_re: Vec<f32>,
    fft_im: Vec<f32>,
    mags: Vec<f32>,
    band_bins: [(usize, usize); BAND_COUNT],
    group_bins: [(usize, usize); 5],

    prev_bands: [f32; BAND_COUNT],
    prev_level: f32,
    prev_bass: f32,
    flux_hist: VecDeque<f32>,
    bass_hist: VecDeque<f32>,

    smooth_bands: [f32; BAND_COUNT],
    smooth_groups: [f32; 5],
    smooth_level: f32,
    smooth_energy: f32,

    time: f32,
    beat_env: f32,
    bass_env: f32,
    last_beat_time: Option<f32>,
    last_bass_time: Option<f32>,
    intervals: VecDeque<f32>,
    tempo: f32,
    silence_time: f32,
    last_frame: AudioFrame,
}

impl Analyzer {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && (8_000.0..=384_000.0).contains(&sample_rate)
        {
            sample_rate
        } else {
            48_000.0
        };
        let mut window = vec![0.0f32; FFT_SIZE];
        let mut window_sum = 0.0f32;
        for (i, w) in window.iter_mut().enumerate() {
            // Periodic Hann window: standard for spectral analysis.
            let v = 0.5 - 0.5 * (TAU * i as f32 / FFT_SIZE as f32).cos();
            *w = v;
            window_sum += v;
        }
        let max_bin = FFT_SIZE / 2;
        let ratio = BAND_MAX_HZ / BAND_MIN_HZ;
        let mut band_bins = [(1usize, 2usize); BAND_COUNT];
        for (i, slot) in band_bins.iter_mut().enumerate() {
            let f_lo = BAND_MIN_HZ * ratio.powf(i as f32 / BAND_COUNT as f32);
            let f_hi = BAND_MIN_HZ * ratio.powf((i + 1) as f32 / BAND_COUNT as f32);
            *slot = bin_range(f_lo, f_hi, sample_rate, max_bin);
        }
        let mut group_bins = [(1usize, 2usize); 5];
        for (slot, (lo, hi)) in group_bins.iter_mut().zip(GROUPS.iter()) {
            *slot = bin_range(*lo, *hi, sample_rate, max_bin);
        }
        Self {
            sample_rate,
            fft: FftPlan::new(FFT_SIZE),
            window,
            window_sum,
            ring: vec![0.0; FFT_SIZE],
            ring_pos: 0,
            pending: Vec::with_capacity(HOP * 2),
            raw: vec![0.0; FFT_SIZE],
            fft_re: vec![0.0; FFT_SIZE],
            fft_im: vec![0.0; FFT_SIZE],
            mags: vec![0.0; max_bin],
            band_bins,
            group_bins,
            prev_bands: [0.0; BAND_COUNT],
            prev_level: 0.0,
            prev_bass: 0.0,
            flux_hist: VecDeque::with_capacity(MAX_HISTORY),
            bass_hist: VecDeque::with_capacity(BASS_HISTORY),
            smooth_bands: [0.0; BAND_COUNT],
            smooth_groups: [0.0; 5],
            smooth_level: 0.0,
            smooth_energy: 0.0,
            time: 0.0,
            beat_env: 0.0,
            bass_env: 0.0,
            last_beat_time: None,
            last_bass_time: None,
            intervals: VecDeque::new(),
            tempo: 0.0,
            silence_time: 0.0,
            last_frame: AudioFrame::silent(),
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn reset(&mut self) {
        let sr = self.sample_rate;
        *self = Self::new(sr);
    }

    /// Latest analysed frame.
    pub fn latest(&self) -> &AudioFrame {
        &self.last_frame
    }

    /// Feed mono f32 samples at the analyser's sample rate. Samples are
    /// buffered and processed in 512-sample hops; the most recent frame is
    /// returned. Non-finite inputs are treated as silence.
    pub fn push_samples(&mut self, mono: &[f32], settings: &AudioSettings) -> AudioFrame {
        let settings = settings.clone().normalized();
        self.pending.extend(mono.iter().map(|v| {
            if v.is_finite() {
                v.clamp(-8.0, 8.0)
            } else {
                0.0
            }
        }));
        let mut offset = 0usize;
        let mut block = [0.0f32; HOP];
        while self.pending.len() - offset >= HOP {
            block.copy_from_slice(&self.pending[offset..offset + HOP]);
            self.process_hop(&block, &settings);
            offset += HOP;
        }
        if offset > 0 {
            self.pending.drain(..offset);
        }
        self.last_frame.clone()
    }

    fn process_hop(&mut self, block: &[f32; HOP], settings: &AudioSettings) {
        let dt = HOP as f32 / self.sample_rate;
        self.time += dt;

        // Push into the ring buffer.
        for &v in block.iter() {
            self.ring[self.ring_pos] = v;
            self.ring_pos = (self.ring_pos + 1) % FFT_SIZE;
        }

        // Chronological window copy, windowing and RMS.
        let mut sum_sq = 0.0f32;
        for i in 0..FFT_SIZE {
            let v = self.ring[(self.ring_pos + i) % FFT_SIZE];
            self.raw[i] = v;
            self.fft_re[i] = v * self.window[i];
            self.fft_im[i] = 0.0;
            sum_sq += v * v;
        }
        let rms = (sum_sq / FFT_SIZE as f32).sqrt();
        let raw_level = db_norm(rms, -60.0);

        self.fft.transform(&mut self.fft_re, &mut self.fft_im);
        let scale = 2.0 / self.window_sum;
        for k in 0..FFT_SIZE / 2 {
            self.mags[k] =
                (self.fft_re[k] * self.fft_re[k] + self.fft_im[k] * self.fft_im[k]).sqrt() * scale;
        }

        // 32 log bands + 5 group bands, mapped from amplitude over -66..0 dB.
        let mut raw_bands = [0.0f32; BAND_COUNT];
        for (raw_band, (lo, hi)) in raw_bands.iter_mut().zip(self.band_bins.iter()) {
            let amp = rms_range(&self.mags, *lo, *hi);
            *raw_band = db_norm(amp, -66.0);
        }
        let mut raw_groups = [0.0f32; 5];
        for (raw_group, (lo, hi)) in raw_groups.iter_mut().zip(self.group_bins.iter()) {
            let amp = rms_range(&self.mags, *lo, *hi);
            *raw_group = db_norm(amp, -66.0);
        }

        // Downsampled waveform for display.
        let mut waveform = [0.0f32; WAVE_COUNT];
        let block_len = FFT_SIZE / WAVE_COUNT;
        for (i, w) in waveform.iter_mut().enumerate() {
            let start = i * block_len;
            let mut sum = 0.0f32;
            for &v in &self.raw[start..start + block_len] {
                sum += v;
            }
            *w = (sum / block_len as f32).clamp(-1.0, 1.0);
        }

        let sens = settings.sensitivity.clamp(0.25, 4.0);
        let sens_sqrt = sens.sqrt();
        let smooth = settings.smoothing.clamp(0.0, 0.95);

        // ---- Onset flux for beat detection ----
        let mut flux = 0.0f32;
        for (i, (raw, prev)) in raw_bands.iter().zip(self.prev_bands.iter()).enumerate() {
            let delta = *raw - *prev;
            if delta > 0.0 {
                flux += delta * if i < 8 { 1.35 } else { 0.8 };
            }
        }
        let level_delta = raw_level - self.prev_level;
        if level_delta > 0.0 {
            flux += level_delta * 0.6;
        }

        self.beat_env *= (-dt / 0.17).exp();
        self.bass_env *= (-dt / 0.23).exp();

        let (f_mean, f_std) = history_stats(&self.flux_hist);
        let threshold = (f_mean + (1.55 / sens_sqrt) * f_std.max(0.02)).max(0.085 / sens_sqrt);
        let can_beat = self.last_beat_time.is_none_or(|t| self.time - t >= 0.11);
        let beat_triggered =
            self.flux_hist.len() >= 10 && can_beat && flux > threshold && flux > 0.12 / sens_sqrt;
        self.flux_hist.push_back(flux);
        if self.flux_hist.len() > MAX_HISTORY {
            self.flux_hist.pop_front();
        }

        if beat_triggered {
            if let Some(last) = self.last_beat_time {
                let interval = self.time - last;
                if (0.24..=1.8).contains(&interval) {
                    self.intervals.push_back(interval);
                    if self.intervals.len() > 12 {
                        self.intervals.pop_front();
                    }
                    if self.intervals.len() >= 2 {
                        self.tempo = estimate_tempo(&self.intervals);
                    }
                }
            }
            self.last_beat_time = Some(self.time);
            self.beat_env = 1.0;
        }

        // ---- Bass onset detection (30–140 Hz) ----
        let bass_raw = raw_groups[0];
        let (b_mean, b_std) = history_stats(&self.bass_hist);
        let bass_threshold = (b_mean + (1.15 / sens_sqrt) * b_std.max(0.03)).max(0.20 / sens_sqrt);
        let can_bass = self.last_bass_time.is_none_or(|t| self.time - t >= 0.12);
        let bass_rising = bass_raw - self.prev_bass > 0.045 / sens_sqrt;
        let bass_triggered =
            self.bass_hist.len() >= 8 && can_bass && bass_rising && bass_raw > bass_threshold;
        self.bass_hist.push_back(bass_raw);
        if self.bass_hist.len() > BASS_HISTORY {
            self.bass_hist.pop_front();
        }
        if bass_triggered {
            self.last_bass_time = Some(self.time);
            self.bass_env = 1.0;
        }

        // ---- Smoothing ----
        let attack_tau = 0.008 + 0.12 * smooth;
        let release_tau = 0.035 + 0.70 * smooth;
        let a_att = 1.0 - (-dt / attack_tau).exp();
        let a_rel = 1.0 - (-dt / release_tau).exp();
        let e_att = 1.0 - (-dt / (0.10 + 0.25 * smooth)).exp();
        let e_rel = 1.0 - (-dt / (0.40 + 1.10 * smooth)).exp();

        self.smooth_level = follow(self.smooth_level, raw_level, a_att, a_rel);
        for (smoothed, raw) in self.smooth_bands.iter_mut().zip(raw_bands.iter()) {
            *smoothed = follow(*smoothed, *raw, a_att, a_rel);
        }
        for (smoothed, raw) in self.smooth_groups.iter_mut().zip(raw_groups.iter()) {
            *smoothed = follow(*smoothed, *raw, a_att, a_rel);
        }
        let energy_target = raw_level * 0.55 + bass_raw * 0.45;
        self.smooth_energy = follow(self.smooth_energy, energy_target, e_att, e_rel);

        // ---- Beat phase + tempo decay on long silence ----
        if raw_level < 0.025 {
            self.silence_time += dt;
        } else {
            self.silence_time = 0.0;
        }
        if self.silence_time > 2.5 {
            self.intervals.clear();
            self.tempo = 0.0;
            self.last_beat_time = None;
        }
        let period = if self.tempo > 0.0 {
            60.0 / self.tempo
        } else {
            0.5
        };
        let beat_phase = match self.last_beat_time {
            Some(last) => ((self.time - last) / period).rem_euclid(1.0),
            None => 0.0,
        };

        let env_gain = (0.65 + 0.35 * sens).clamp(0.5, 1.25);
        let out = |v: f32| (v * sens).clamp(0.0, 1.0);
        let mut frame = AudioFrame {
            level: out(self.smooth_level),
            bass: out(self.smooth_groups[0]),
            low_mid: out(self.smooth_groups[1]),
            mid: out(self.smooth_groups[2]),
            high_mid: out(self.smooth_groups[3]),
            treble: out(self.smooth_groups[4]),
            beat: (self.beat_env * env_gain).clamp(0.0, 1.0),
            beat_phase,
            bass_pulse: (self.bass_env * env_gain).clamp(0.0, 1.0),
            tempo: self.tempo,
            energy: out(self.smooth_energy),
            bands: [0.0; BAND_COUNT],
            waveform,
        };
        for (dst, src) in frame.bands.iter_mut().zip(self.smooth_bands.iter()) {
            *dst = out(*src);
        }
        frame.sanitize();

        self.prev_bands = raw_bands;
        self.prev_level = raw_level;
        self.prev_bass = bass_raw;
        self.last_frame = frame;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonora_core::{AudioSettings, AudioSource};

    const SR: f32 = 48_000.0;

    fn settings(sensitivity: f32, smoothing: f32) -> AudioSettings {
        AudioSettings {
            sensitivity,
            smoothing,
            source: AudioSource::System,
        }
    }

    fn sine(freq: f32, amplitude: f32, t: f32) -> f32 {
        amplitude * (TAU * freq * t).sin()
    }

    /// Feed a generated signal for `seconds` and return all analysed frames.
    fn analyze<F: Fn(f32) -> f32>(signal: F, seconds: f32, s: &AudioSettings) -> Vec<AudioFrame> {
        let mut analyzer = Analyzer::new(SR);
        let mut frames = Vec::new();
        let chunk = 480usize;
        let total = (seconds * SR) as usize;
        let mut produced = 0usize;
        while produced < total {
            let n = chunk.min(total - produced);
            let mut mono = Vec::with_capacity(n);
            for i in 0..n {
                mono.push(signal((produced + i) as f32 / SR));
            }
            frames.push(analyzer.push_samples(&mono, s));
            produced += n;
        }
        frames
    }

    fn count_beat_onsets(frames: &[AudioFrame]) -> usize {
        let mut prev = 0.0f32;
        let mut count = 0usize;
        for f in frames {
            if f.beat > 0.8 && prev < 0.45 {
                count += 1;
            }
            prev = f.beat;
        }
        count
    }

    fn peak_band(frame: &AudioFrame) -> usize {
        let mut best = 0usize;
        for i in 1..BAND_COUNT {
            if frame.bands[i] > frame.bands[best] {
                best = i;
            }
        }
        best
    }

    #[test]
    fn fft_finds_the_expected_bin() {
        let fft = FftPlan::new(1024);
        let k = 64usize;
        let mut re: Vec<f32> = (0..1024)
            .map(|i| (TAU * k as f32 * i as f32 / 1024.0).sin())
            .collect();
        let mut im = vec![0.0f32; 1024];
        fft.transform(&mut re, &mut im);
        let mag = |i: usize| (re[i] * re[i] + im[i] * im[i]).sqrt();
        let peak = (0..512)
            .max_by(|a, b| mag(*a).partial_cmp(&mag(*b)).unwrap())
            .unwrap();
        assert_eq!(peak, k);
        assert!(mag(k) > 400.0);
    }

    #[test]
    fn detects_bass_and_not_treble() {
        let s = settings(1.0, 0.3);
        let frames = analyze(|t| sine(60.0, 0.8, t), 1.2, &s);
        let f = frames.last().unwrap();
        assert!(f.bass > 0.55, "bass={} level={}", f.bass, f.level);
        assert!(
            f.bass > f.treble + 0.35,
            "bass={} treble={}",
            f.bass,
            f.treble
        );
        assert!(f.level > 0.4, "level={}", f.level);
        assert!(f.tempo.is_finite());
        let dominant = peak_band(f);
        assert!(
            dominant <= 7,
            "60 Hz should sit in a low band, got band {dominant}"
        );
        assert!(f.waveform.iter().any(|v| v.abs() > 0.05));
    }

    #[test]
    fn detects_treble_and_not_bass() {
        let s = settings(1.0, 0.3);
        let frames = analyze(|t| sine(8_000.0, 0.8, t), 1.2, &s);
        let f = frames.last().unwrap();
        assert!(f.treble > 0.5, "treble={} level={}", f.treble, f.level);
        assert!(
            f.treble > f.bass + 0.35,
            "bass={} treble={}",
            f.bass,
            f.treble
        );
        let dominant = peak_band(f);
        assert!(
            dominant >= 24,
            "8 kHz should sit in a high band, got band {dominant}"
        );
    }

    #[test]
    fn band_mapping_matches_group_ranges() {
        let s = settings(1.0, 0.2);
        let f_low = analyze(|t| sine(250.0, 0.7, t), 0.9, &s).pop().unwrap();
        assert!(
            f_low.low_mid > f_low.bass + 0.25,
            "low_mid={} bass={}",
            f_low.low_mid,
            f_low.bass
        );
        let f_mid = analyze(|t| sine(800.0, 0.7, t), 0.9, &s).pop().unwrap();
        assert!(
            f_mid.mid > f_mid.low_mid + 0.25,
            "mid={} low_mid={}",
            f_mid.mid,
            f_mid.low_mid
        );
        let f_hi = analyze(|t| sine(2_200.0, 0.7, t), 0.9, &s).pop().unwrap();
        assert!(
            f_hi.high_mid > f_hi.mid + 0.2,
            "high_mid={} mid={}",
            f_hi.high_mid,
            f_hi.mid
        );
    }

    #[test]
    fn detects_beats_and_tempo_at_120_bpm() {
        let s = settings(1.0, 0.35);
        let beat_len = 0.5f32;
        let frames = analyze(
            |t| {
                let bt = t.rem_euclid(beat_len);
                let env = (-bt * 16.0).exp();
                let kick = sine(55.0, 0.95, bt) * env + sine(110.0, 0.4, bt) * env;
                let click = (TAU * 3_500.0 * bt).sin() * (-bt * 140.0).exp() * 0.35;
                let pad = sine(330.0, 0.08, t) * (0.5 + 0.5 * (t * 0.7).sin());
                kick + click + pad
            },
            4.2,
            &s,
        );
        let onsets = count_beat_onsets(&frames);
        let last = frames.last().unwrap();
        assert!(onsets >= 6, "expected at least 6 beat onsets, got {onsets}");
        assert!(
            (105.0..=135.0).contains(&last.tempo),
            "tempo={} (onsets={onsets})",
            last.tempo
        );
        assert!(last.beat_phase >= 0.0 && last.beat_phase < 1.0);
        let peak_pulse = frames.iter().map(|f| f.bass_pulse).fold(0.0f32, f32::max);
        assert!(peak_pulse > 0.8, "bass pulse peak={peak_pulse}");
    }

    #[test]
    fn silence_decays_envelopes_after_sound() {
        let s = settings(1.0, 0.55);
        let mut analyzer = Analyzer::new(SR);
        let chunk = 480usize;
        let mut t = 0.0f32;
        // 1.2 s of loud 60 Hz tone.
        for _ in 0..120 {
            let mut mono = Vec::with_capacity(chunk);
            for _ in 0..chunk {
                mono.push(sine(60.0, 0.9, t));
                t += 1.0 / SR;
            }
            analyzer.push_samples(&mono, &s);
        }
        let loud = analyzer.latest().clone();
        assert!(loud.level > 0.4 && loud.bass > 0.5);
        // 1.5 s of silence.
        let zeros = vec![0.0f32; chunk];
        for _ in 0..150 {
            analyzer.push_samples(&zeros, &s);
        }
        let quiet = analyzer.latest().clone();
        assert!(quiet.level < 0.03, "level after silence={}", quiet.level);
        assert!(quiet.bass < 0.06, "bass after silence={}", quiet.bass);
        assert!(quiet.beat < 0.01, "beat after silence={}", quiet.beat);
        assert!(
            quiet.bass_pulse < 0.01,
            "bass_pulse after silence={}",
            quiet.bass_pulse
        );
        assert!(
            quiet.bands.iter().all(|b| *b < 0.12),
            "bands after silence={:?}",
            quiet.bands
        );
    }

    #[test]
    fn sensitivity_scales_outputs() {
        let low = analyze(|t| sine(120.0, 0.15, t), 1.0, &settings(0.5, 0.4))
            .pop()
            .unwrap();
        let high = analyze(|t| sine(120.0, 0.15, t), 1.0, &settings(2.0, 0.4))
            .pop()
            .unwrap();
        assert!(
            high.level > low.level * 1.4,
            "low={} high={}",
            low.level,
            high.level
        );
        assert!(
            high.bass > low.bass * 1.4,
            "low={} high={}",
            low.bass,
            high.bass
        );
        assert!(high.bands.iter().zip(low.bands.iter()).all(|(h, l)| h >= l));
        assert!(high.bands.iter().any(|h| *h > 0.0));
    }

    #[test]
    fn smoothing_reduces_jitter() {
        let s_lo = settings(1.0, 0.0);
        let s_hi = settings(1.0, 0.9);
        let signal = |t: f32| sine(440.0, 0.5 + 0.45 * (TAU * 3.0 * t).sin(), t);
        // Skip the first 0.8 s (attack) and measure level variance over 3 s.
        let variance = |frames: &[AudioFrame]| {
            let tail: Vec<f32> = frames
                .iter()
                .skip(frames.len() * 2 / 5)
                .map(|f| f.level)
                .collect();
            let mean = tail.iter().sum::<f32>() / tail.len() as f32;
            tail.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / tail.len() as f32
        };
        let v_lo = variance(&analyze(signal, 3.5, &s_lo));
        let v_hi = variance(&analyze(signal, 3.5, &s_hi));
        assert!(
            v_hi < v_lo * 0.6,
            "smoothed variance {v_hi} should be lower than raw-ish variance {v_lo}"
        );
    }

    #[test]
    fn non_finite_input_is_safe() {
        let s = settings(1.0, 0.5);
        let mut analyzer = Analyzer::new(SR);
        let mut garbage = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30];
        garbage.resize(1200, 1e30);
        let frame = analyzer.push_samples(&garbage, &s);
        assert!(frame.level.is_finite() && frame.bass.is_finite());
        assert!(frame
            .bands
            .iter()
            .all(|b| b.is_finite() && (0.0..=1.0).contains(b)));
        assert!(frame
            .waveform
            .iter()
            .all(|w| w.is_finite() && (-1.0..=1.0).contains(w)));
    }

    #[test]
    fn tiny_chunks_are_buffered_until_a_hop_is_ready() {
        let s = settings(1.0, 0.3);
        let mut analyzer = Analyzer::new(SR);
        let mut last = AudioFrame::silent();
        for i in 0..HOP * 40 {
            let v = sine(220.0, 0.8, i as f32 / SR);
            last = analyzer.push_samples(&[v], &s);
        }
        assert!(
            last.level > 0.2,
            "small chunks should accumulate; level={}",
            last.level
        );
    }
}

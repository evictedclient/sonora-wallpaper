use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

pub const BAND_COUNT: usize = 32;
pub const WAVE_COUNT: usize = 64;
pub const BAND_MIN_HZ: f32 = 30.0;
pub const BAND_MAX_HZ: f32 = 16_000.0;

/// One analysed audio frame. All fields are normalised to roughly 0..1
/// except `tempo` (BPM, or 0 when unknown) and `waveform` (-1..1).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AudioFrame {
    /// Smoothed RMS level.
    pub level: f32,
    /// 30–140 Hz.
    pub bass: f32,
    /// 140–400 Hz.
    pub low_mid: f32,
    /// 400–1200 Hz.
    pub mid: f32,
    /// 1.2–3.5 kHz.
    pub high_mid: f32,
    /// 3.5–16 kHz.
    pub treble: f32,
    /// Decaying beat envelope: 1 on a beat, falling towards 0.
    pub beat: f32,
    /// Position inside the estimated beat interval, 0..1.
    pub beat_phase: f32,
    /// Decaying bass-onset envelope.
    pub bass_pulse: f32,
    /// Estimated tempo in beats per minute, 0 when unknown.
    pub tempo: f32,
    /// Slow-moving energy envelope.
    pub energy: f32,
    /// 32 log-spaced bands from 30 Hz to 16 kHz.
    pub bands: [f32; BAND_COUNT],
    /// 64 downsampled time-domain samples, -1..1.
    #[serde(with = "serde_big_array::BigArray")]
    pub waveform: [f32; WAVE_COUNT],
}

impl Default for AudioFrame {
    fn default() -> Self {
        Self::silent()
    }
}

impl AudioFrame {
    pub fn silent() -> Self {
        Self {
            level: 0.0,
            bass: 0.0,
            low_mid: 0.0,
            mid: 0.0,
            high_mid: 0.0,
            treble: 0.0,
            beat: 0.0,
            beat_phase: 0.0,
            bass_pulse: 0.0,
            tempo: 0.0,
            energy: 0.0,
            bands: [0.0; BAND_COUNT],
            waveform: [0.0; WAVE_COUNT],
        }
    }

    /// Replace non-finite values and clamp every channel into its valid range.
    pub fn sanitize(&mut self) {
        fn fix(v: &mut f32) {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
        for v in [
            &mut self.level,
            &mut self.bass,
            &mut self.low_mid,
            &mut self.mid,
            &mut self.high_mid,
            &mut self.treble,
            &mut self.beat,
            &mut self.bass_pulse,
            &mut self.energy,
            &mut self.tempo,
        ] {
            fix(v);
        }
        for v in [&mut self.level, &mut self.bass, &mut self.low_mid, &mut self.mid, &mut self.high_mid, &mut self.treble, &mut self.beat, &mut self.bass_pulse, &mut self.energy] {
            *v = v.clamp(0.0, 1.0);
        }
        fix(&mut self.beat_phase);
        self.beat_phase = self.beat_phase.rem_euclid(1.0);
        for v in &mut self.bands {
            fix(v);
            *v = v.clamp(0.0, 1.0);
        }
        for v in &mut self.waveform {
            fix(v);
            *v = v.clamp(-1.0, 1.0);
        }
    }

    /// A deterministic, vivid 120 BPM demo signal. Used by thumbnails, tests
    /// and the "Demo signal" source when no music is playing.
    pub fn demo_at(t: f32) -> Self {
        let t = t.max(0.0);
        let bpm = 120.0_f32;
        let beat_len = 60.0 / bpm;
        let beat_pos = t / beat_len;
        let beat_index = beat_pos.floor() as i32;
        let bt = beat_pos.fract() * beat_len;

        let accent = if beat_index.rem_euclid(4) == 0 { 1.0 } else { 0.82 };
        let kick = (-bt * 10.0).exp() * accent;
        let bass_pulse = (-bt * 8.0).exp() * accent;

        let eighth_pos = t / (beat_len * 0.5);
        let eighth_index = eighth_pos.floor() as i32;
        let eighth_phase = eighth_pos.fract();
        let hat_env = (-eighth_phase * 26.0).exp();
        let hat = hat_env * if eighth_index.rem_euclid(2) == 1 { 1.0 } else { 0.55 };
        let offbeat = ((t / (beat_len * 0.5)) + 1.0).fract();
        let hat2 = (-offbeat * 32.0).exp() * 0.28;

        let arp = (0.5 + 0.5 * (t * 1.5 * TAU * 0.5).sin()).powf(1.6);
        let low_mid = (0.20 + 0.38 * bass_pulse + 0.10 * arp).min(1.0);
        let mid = (0.26 + 0.24 * arp + 0.10 * (t * 0.9).sin().abs()).min(1.0);
        let treble = (0.06 + 0.50 * hat + 0.18 * hat2).min(1.0);
        let high_mid = (0.14 + 0.20 * hat + 0.10 * arp).min(1.0);

        let level = (0.40 * low_mid + 0.30 * mid + 0.16 * high_mid + 0.14 * treble + 0.22 * bass_pulse).min(1.0);
        let energy = (0.50 * level + 0.42 * bass_pulse + 0.08).min(1.0);

        let mut bands = [0.0_f32; BAND_COUNT];
        for (i, band) in bands.iter_mut().enumerate() {
            let f = BAND_MIN_HZ * (BAND_MAX_HZ / BAND_MIN_HZ).powf(i as f32 / (BAND_COUNT - 1) as f32);
            let lf = f.ln();
            let g = |c: f32, w: f32| (-((lf - c.ln()).powi(2)) / (2.0 * w * w)).exp();
            let amp = 0.95 * g(58.0, 0.26) * bass_pulse
                + 0.64 * g(120.0, 0.24) * low_mid
                + 0.50 * g(320.0, 0.36) * (0.35 + 0.65 * arp)
                + 0.44 * g(880.0, 0.40) * mid
                + 0.34 * g(2600.0, 0.36) * (0.45 + 0.55 * hat)
                + 0.62 * g(7600.0, 0.34) * treble
                + 0.045 * (1.0 + (t * 3.0 + i as f32 * 0.7).sin());
            *band = amp.clamp(0.0, 1.0);
        }

        let mut waveform = [0.0_f32; WAVE_COUNT];
        for (i, sample) in waveform.iter_mut().enumerate() {
            let ph = t * 55.0 + i as f32 / WAVE_COUNT as f32;
            let v = (TAU * ph).sin() * 0.55 * bass_pulse
                + (TAU * ph * 2.01).sin() * 0.22 * mid
                + (TAU * ph * 5.3).sin() * 0.16 * treble
                + (TAU * ph * 0.5).sin() * 0.12;
            *sample = v.clamp(-1.0, 1.0);
        }

        Self {
            level,
            bass: (0.10 + 0.85 * bass_pulse).min(1.0),
            low_mid,
            mid,
            high_mid,
            treble,
            beat: kick.clamp(0.0, 1.0),
            beat_phase: beat_pos.fract(),
            bass_pulse: bass_pulse.clamp(0.0, 1.0),
            tempo: if t > 0.75 { bpm } else { 0.0 },
            energy,
            bands,
            waveform,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_is_finite_and_reacts_to_beats() {
        let a = AudioFrame::demo_at(0.0);
        let b = AudioFrame::demo_at(0.24);
        assert!(a.beat > 0.9, "beat should peak on the beat");
        assert!(b.beat < 0.2, "beat envelope should decay before the next beat");
        assert!(a.bass > 0.8 && a.bass_pulse > 0.8);
        assert!(a.level > 0.3 && a.energy > 0.3);
        assert!(a.bands.iter().any(|v| *v > 0.5));
        assert!(a.waveform.iter().any(|v| *v != 0.0));
        assert!(a.bands.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
    }

    #[test]
    fn silent_frame_is_zero() {
        let f = AudioFrame::silent();
        assert_eq!(f.level, 0.0);
        assert_eq!(f.bands, [0.0; BAND_COUNT]);
        assert_eq!(f.waveform, [0.0; WAVE_COUNT]);
    }
}

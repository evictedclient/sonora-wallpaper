//! Real-time system-audio capture (WASAPI loopback) and music analysis.
//!
//! Public contract (implemented in this crate):
//! - `AudioEngine::spawn(settings) -> AudioEngine`: starts background capture and analysis.
//! - `AudioEngine::frame() -> AudioFrame`: latest analysed frame, cheap and non-blocking.
//! - `AudioEngine::status() -> AudioStatus`: capture source, device, sample rate, errors, BPM.
//! - `AudioEngine::update_settings(settings)`: apply sensitivity/smoothing/source live.
//! - `AudioEngine::stop()`: stop background threads.

use serde::{Deserialize, Serialize};
use sonora_core::{AudioFrame, AudioSettings, AudioSource};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AudioStatus {
    pub source: AudioSource,
    pub active: bool,
    pub device_name: Option<String>,
    pub sample_rate: u32,
    pub channels: u16,
    pub latency_ms: f32,
    pub error: Option<String>,
    pub bpm: f32,
}

impl Default for AudioStatus {
    fn default() -> Self {
        Self {
            source: AudioSource::System,
            active: false,
            device_name: None,
            sample_rate: 0,
            channels: 0,
            latency_ms: 0.0,
            error: Some("Audio engine not started".into()),
            bpm: 0.0,
        }
    }
}

pub struct AudioEngine;

impl AudioEngine {
    pub fn spawn(_settings: AudioSettings) -> Self {
        unimplemented!("sonora-audio stub")
    }
    pub fn frame(&self) -> AudioFrame {
        AudioFrame::silent()
    }
    pub fn status(&self) -> AudioStatus {
        AudioStatus::default()
    }
    pub fn update_settings(&self, _settings: AudioSettings) {}
    pub fn stop(&self) {}
}

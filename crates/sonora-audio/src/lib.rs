//! Real-time system-audio capture (WASAPI loopback) and music analysis.
//!
//! The engine runs one dedicated background thread. In `System` mode it
//! captures the default Windows render endpoint through WASAPI loopback, so
//! anything playing on that endpoint (Spotify, browsers, games, …) is picked up
//! without per-app integrations. In `Demo` mode it publishes a deterministic
//! 120 BPM signal for previews and machines without an audio device.
//!
//! Callers only ever lock a small frame/status slot (`frame()`, `status()`) or
//! swap settings (`update_settings()`), so audio never blocks rendering or UI.

mod analyze;
#[cfg(windows)]
mod wasapi;

pub use analyze::Analyzer;

use serde::{Deserialize, Serialize};
use sonora_core::{AudioFrame, AudioSettings, AudioSource};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// How often the demo source publishes a new frame.
const DEMO_TICK: Duration = Duration::from_millis(16);
/// Initial retry delay after a capture failure; doubles up to 2 seconds.
const INITIAL_BACKOFF: Duration = Duration::from_millis(200);
const MAX_BACKOFF: Duration = Duration::from_secs(2);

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

impl AudioStatus {
    /// Short human-readable summary for worker status files and the UI.
    pub fn summary(&self) -> String {
        if self.active {
            let device = self.device_name.as_deref().unwrap_or("audio input");
            if self.bpm > 0.0 {
                format!("{device} · {} Hz · {:.0} BPM", self.sample_rate, self.bpm)
            } else {
                format!("{device} · {} Hz", self.sample_rate)
            }
        } else if let Some(err) = &self.error {
            err.clone()
        } else {
            "Connecting…".to_string()
        }
    }
}

/// Lock helper that ignores poisoning: audio state is plain data, and a
/// poisoned lock must never take the UI or renderer down.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Why a capture/session loop returned to the engine controller.
pub(crate) enum SessionEnd {
    Stopped,
    SourceChanged,
    /// The default output device changed; reconnect quietly.
    Reconnect(String),
    Failed(String),
}

/// State shared between the public handle and the background thread.
pub(crate) struct Shared {
    frame: Mutex<AudioFrame>,
    status: Mutex<AudioStatus>,
    settings: Mutex<AudioSettings>,
    stop: AtomicBool,
}

impl Shared {
    pub(crate) fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub(crate) fn current_settings(&self) -> AudioSettings {
        lock(&self.settings).clone().normalized()
    }

    /// Publish a frame from the system capture session.
    pub(crate) fn publish_system(&self, frame: &AudioFrame) {
        *lock(&self.frame) = frame.clone();
        let mut status = lock(&self.status);
        status.source = AudioSource::System;
        status.active = true;
        status.error = None;
        status.bpm = frame.tempo;
    }

    /// Mark the system session as connected and report its stream format.
    pub(crate) fn set_system_ready(
        &self,
        sample_rate: u32,
        channels: u16,
        latency_ms: f32,
        device_name: &str,
    ) {
        let mut status = lock(&self.status);
        status.source = AudioSource::System;
        status.active = true;
        status.device_name = Some(device_name.to_string());
        status.sample_rate = sample_rate;
        status.channels = channels;
        status.latency_ms = latency_ms;
        status.error = None;
        status.bpm = 0.0;
    }

    /// Record a failure and clear the current frame so stale loud values are
    /// never shown while no audio is available.
    pub(crate) fn set_error(&self, source: AudioSource, message: String) {
        *lock(&self.frame) = AudioFrame::silent();
        let mut status = lock(&self.status);
        status.source = source;
        status.active = false;
        status.error = Some(message);
        status.bpm = 0.0;
        if source == AudioSource::Demo {
            status.device_name = None;
            status.sample_rate = 0;
            status.channels = 0;
            status.latency_ms = 0.0;
        }
    }

    fn replace_status(&self, status: AudioStatus) {
        *lock(&self.status) = status;
    }

    fn publish_demo(&self, frame: &AudioFrame) {
        *lock(&self.frame) = frame.clone();
        let mut status = lock(&self.status);
        status.source = AudioSource::Demo;
        status.active = true;
        status.error = None;
        // The demo signal is always 120 BPM; core's demo frame reports tempo 0
        // for the first 0.75 s while its beat estimate warms up.
        status.bpm = if frame.tempo > 0.0 {
            frame.tempo
        } else {
            120.0
        };
    }
}

/// Handle to the running audio engine. Dropping it stops the background thread.
pub struct AudioEngine {
    inner: Arc<Shared>,
    handles: Mutex<Vec<JoinHandle<()>>>,
}

impl AudioEngine {
    /// Start capture/analysis on a dedicated thread. Never blocks on audio.
    pub fn spawn(settings: AudioSettings) -> Self {
        let settings = settings.normalized();
        let source = settings.source;
        let shared = Arc::new(Shared {
            frame: Mutex::new(AudioFrame::silent()),
            status: Mutex::new(AudioStatus {
                source,
                error: None,
                ..AudioStatus::default()
            }),
            settings: Mutex::new(settings),
            stop: AtomicBool::new(false),
        });
        let thread_shared = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("sonora-audio".into())
            .spawn(move || engine_loop(thread_shared))
            .ok();
        if handle.is_none() {
            shared.set_error(source, "Could not start the audio thread".into());
        }
        Self {
            inner: shared,
            handles: Mutex::new(handle.into_iter().collect()),
        }
    }

    /// Latest analysed frame (non-blocking; returns a copy).
    pub fn frame(&self) -> AudioFrame {
        lock(&self.inner.frame).clone()
    }

    /// Latest capture status (non-blocking; returns a copy).
    pub fn status(&self) -> AudioStatus {
        lock(&self.inner.status).clone()
    }

    /// Apply new sensitivity, smoothing or capture source without restarting.
    pub fn update_settings(&self, settings: AudioSettings) {
        let settings = settings.normalized();
        {
            let mut guard = lock(&self.inner.settings);
            let source_changed = guard.source != settings.source;
            *guard = settings.clone();
            if source_changed {
                // Report the requested source immediately; the loop switches within a few ms.
                let mut status = lock(&self.inner.status);
                status.source = settings.source;
                status.error = None;
                status.active = false;
                status.bpm = 0.0;
            }
        }
    }

    /// Stop background threads and wait for them to finish. Idempotent.
    pub fn stop(&self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        let handles: Vec<JoinHandle<()>> = {
            let mut guard = lock(&self.handles);
            std::mem::take(&mut *guard)
        };
        for handle in handles {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn engine_loop(shared: Arc<Shared>) {
    let mut last_source: Option<AudioSource> = None;
    let mut backoff = INITIAL_BACKOFF;

    while !shared.is_stopped() {
        let settings = shared.current_settings();
        if last_source != Some(settings.source) {
            if settings.source == AudioSource::System {
                // Do not carry demo or stale system levels into a fresh capture session.
                *lock(&shared.frame) = AudioFrame::silent();
                shared.replace_status(AudioStatus {
                    source: AudioSource::System,
                    error: None,
                    ..AudioStatus::default()
                });
            }
            last_source = Some(settings.source);
        }

        match settings.source {
            AudioSource::Demo => {
                backoff = INITIAL_BACKOFF;
                run_demo(&shared);
            }
            AudioSource::System => {
                let started = Instant::now();
                let end = run_system(&shared);
                if started.elapsed() > Duration::from_secs(2) {
                    backoff = INITIAL_BACKOFF;
                }
                match end {
                    SessionEnd::Stopped => break,
                    SessionEnd::SourceChanged => {
                        backoff = INITIAL_BACKOFF;
                    }
                    SessionEnd::Reconnect(message) => {
                        shared.set_error(AudioSource::System, message);
                        sleep_interruptible(&shared, Duration::from_millis(300));
                    }
                    SessionEnd::Failed(message) => {
                        shared.set_error(AudioSource::System, message);
                        sleep_interruptible(&shared, backoff);
                        backoff = (backoff * 2).min(MAX_BACKOFF);
                    }
                }
            }
        }
    }
}

/// Sleep in small slices so a stop or source change is handled promptly.
fn sleep_interruptible(shared: &Shared, total: Duration) {
    let deadline = Instant::now() + total;
    loop {
        if shared.is_stopped() {
            return;
        }
        let source = shared.current_settings().source;
        if source != AudioSource::System {
            return;
        }
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let remaining = deadline - now;
        thread::sleep(remaining.min(Duration::from_millis(25)));
    }
}

#[cfg(windows)]
fn run_system(shared: &Shared) -> SessionEnd {
    wasapi::run_session(shared)
}

#[cfg(not(windows))]
fn run_system(_shared: &Shared) -> SessionEnd {
    SessionEnd::Failed("WASAPI loopback capture is only available on Windows.".into())
}

/// Apply the sensitivity setting to the deterministic demo frame so the
/// sensitivity control is visible in demo mode too.
fn demo_frame(t: f32, settings: &AudioSettings) -> AudioFrame {
    let mut frame = AudioFrame::demo_at(t);
    let gain = (0.5 + 0.5 * settings.sensitivity.clamp(0.25, 4.0)).clamp(0.6, 1.6);
    frame.level = (frame.level * gain).clamp(0.0, 1.0);
    frame.bass = (frame.bass * gain).clamp(0.0, 1.0);
    frame.low_mid = (frame.low_mid * gain).clamp(0.0, 1.0);
    frame.mid = (frame.mid * gain).clamp(0.0, 1.0);
    frame.high_mid = (frame.high_mid * gain).clamp(0.0, 1.0);
    frame.treble = (frame.treble * gain).clamp(0.0, 1.0);
    frame.beat = (frame.beat * gain).clamp(0.0, 1.0);
    frame.bass_pulse = (frame.bass_pulse * gain).clamp(0.0, 1.0);
    frame.energy = (frame.energy * gain).clamp(0.0, 1.0);
    for band in &mut frame.bands {
        *band = (*band * gain).clamp(0.0, 1.0);
    }
    frame.sanitize();
    frame
}

fn run_demo(shared: &Shared) {
    shared.replace_status(AudioStatus {
        source: AudioSource::Demo,
        active: true,
        device_name: Some("Built-in demo signal".into()),
        sample_rate: 48_000,
        channels: 2,
        latency_ms: 0.0,
        error: None,
        bpm: 120.0,
    });
    let start = Instant::now();
    loop {
        if shared.is_stopped() {
            return;
        }
        let settings = shared.current_settings();
        if settings.source != AudioSource::Demo {
            return;
        }
        let t = start.elapsed().as_secs_f32();
        let frame = demo_frame(t, &settings);
        shared.publish_demo(&frame);
        thread::sleep(DEMO_TICK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for<F: FnMut() -> bool>(timeout: Duration, mut condition: F) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if condition() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        condition()
    }

    #[test]
    fn demo_engine_publishes_frames_and_status() {
        let engine = AudioEngine::spawn(AudioSettings {
            source: AudioSource::Demo,
            ..AudioSettings::default()
        });
        assert!(
            wait_for(Duration::from_millis(600), || engine.frame().level > 0.05),
            "demo frames did not arrive"
        );
        let frame = engine.frame();
        let status = engine.status();
        assert!(frame.level.is_finite() && frame.level > 0.0);
        assert!(frame.beat_phase >= 0.0 && frame.beat_phase < 1.0);
        assert_eq!(status.source, AudioSource::Demo);
        assert!(status.active);
        assert_eq!(status.error, None);
        assert_eq!(status.device_name.as_deref(), Some("Built-in demo signal"));
        assert_eq!(status.bpm, 120.0);
        assert!(status.sample_rate == 48_000 && status.channels == 2);
        assert!(status.summary().contains("120"));
        engine.stop();
    }

    #[test]
    fn demo_respects_sensitivity() {
        let low = AudioEngine::spawn(AudioSettings {
            source: AudioSource::Demo,
            sensitivity: 0.25,
            smoothing: 0.5,
        });
        let high = AudioEngine::spawn(AudioSettings {
            source: AudioSource::Demo,
            sensitivity: 4.0,
            smoothing: 0.5,
        });
        assert!(wait_for(Duration::from_millis(500), || low.frame().level
            > 0.02
            && high.frame().level > 0.02));
        let low_level = low.frame().level;
        let high_level = high.frame().level;
        assert!(high_level > low_level, "high={high_level} low={low_level}");
        low.stop();
        high.stop();
    }

    #[test]
    fn source_switches_live_without_restart_errors() {
        let engine = AudioEngine::spawn(AudioSettings {
            source: AudioSource::Demo,
            ..AudioSettings::default()
        });
        assert!(wait_for(Duration::from_millis(500), || engine
            .status()
            .source
            == AudioSource::Demo
            && engine.frame().level > 0.02));

        // Switch to the system source. On machines without an output device this
        // reports an error, but the requested source must still become active
        // immediately and the loop must not panic or hang.
        engine.update_settings(AudioSettings {
            source: AudioSource::System,
            ..AudioSettings::default()
        });
        assert_eq!(engine.status().source, AudioSource::System);
        assert!(
            wait_for(Duration::from_millis(1500), || engine.status().source
                == AudioSource::System),
            "status never switched to system"
        );

        // And back to demo: frames must resume quickly.
        engine.update_settings(AudioSettings {
            source: AudioSource::Demo,
            sensitivity: 1.0,
            smoothing: 0.5,
        });
        assert!(
            wait_for(Duration::from_millis(2000), || {
                let s = engine.status();
                s.source == AudioSource::Demo && s.active && engine.frame().level > 0.02
            }),
            "demo frames did not resume after switching back; status={:?}",
            engine.status()
        );
        engine.stop();
    }

    #[test]
    fn stop_is_idempotent_and_non_blocking() {
        let engine = AudioEngine::spawn(AudioSettings {
            source: AudioSource::Demo,
            ..AudioSettings::default()
        });
        thread::sleep(Duration::from_millis(60));
        let started = Instant::now();
        engine.stop();
        assert!(
            started.elapsed() < Duration::from_millis(750),
            "stop took too long: {:?}",
            started.elapsed()
        );
        engine.stop();
    }

    /// Manual smoke test for real loopback capture. Read-only: it captures
    /// whatever is playing on the default output for ~0.8 s and prints status.
    #[test]
    #[ignore = "needs a real Windows audio output device"]
    fn live_loopback_smoke() {
        let engine = AudioEngine::spawn(AudioSettings {
            source: AudioSource::System,
            ..AudioSettings::default()
        });
        let got = wait_for(Duration::from_millis(2500), || {
            let s = engine.status();
            s.active || s.error.is_some()
        });
        assert!(got, "engine never left the starting state");
        let status = engine.status();
        let frame = engine.frame();
        println!("live status: {status:?}");
        println!(
            "live frame: level={:.3} bass={:.3} bpm={:.1}",
            frame.level, frame.bass, frame.tempo
        );
        if status.active {
            assert_eq!(status.source, AudioSource::System);
            assert!(status.sample_rate >= 8_000, "sample rate should be valid");
            assert!(status.channels >= 1);
            assert!(frame.level.is_finite());
            // Let a few periods of silence/audio flow to exercise the packet loop.
            thread::sleep(Duration::from_millis(700));
            let after = engine.status();
            let later_frame = engine.frame();
            println!(
                "live status after 700ms: {after:?}, frame level={:.3} bass={:.3} beat={:.3} bpm={:.1}",
                later_frame.level, later_frame.bass, later_frame.beat, later_frame.tempo
            );
            assert!(after.active, "session should stay active: {after:?}");
        } else {
            eprintln!("no live loopback on this machine: {status:?}");
        }
        engine.stop();
    }

    #[test]
    fn demo_frame_is_sanitised() {
        let f = demo_frame(
            0.1,
            &AudioSettings {
                source: AudioSource::Demo,
                sensitivity: 4.0,
                smoothing: 0.5,
            },
        );
        assert!(f.level <= 1.0 && f.beat <= 1.0 && f.bass_pulse <= 1.0);
        assert!(f.bands.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(f.waveform.iter().all(|v| (-1.0..=1.0).contains(v)));
    }
}

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::model::ParamMap;

pub const DEFAULT_WALLPAPER_ID: &str = "bass-bloom";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    /// WASAPI loopback of the default render endpoint.
    #[default]
    System,
    /// Deterministic built-in 120 BPM demo signal.
    Demo,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AudioSettings {
    /// Multiplier applied to analysed levels (0.25..=4.0).
    pub sensitivity: f32,
    /// Level-smoothing amount (0.0..=0.95). Higher is smoother and slower.
    pub smoothing: f32,
    pub source: AudioSource,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            sensitivity: 1.0,
            smoothing: 0.55,
            source: AudioSource::System,
        }
    }
}

impl AudioSettings {
    pub fn normalized(mut self) -> Self {
        if !self.sensitivity.is_finite() {
            self.sensitivity = 1.0;
        }
        if !self.smoothing.is_finite() {
            self.smoothing = 0.55;
        }
        self.sensitivity = self.sensitivity.clamp(0.25, 4.0);
        self.smoothing = self.smoothing.clamp(0.0, 0.95);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    /// 60 FPS target, 100% render scale.
    #[default]
    Quality,
    /// 45 FPS target, 90% render scale.
    Balanced,
    /// 30 FPS target, 75% render scale.
    Efficiency,
}

impl PerformanceProfile {
    pub fn label(self) -> &'static str {
        match self {
            PerformanceProfile::Quality => "Quality",
            PerformanceProfile::Balanced => "Balanced",
            PerformanceProfile::Efficiency => "Efficiency",
        }
    }

    pub fn target_fps(self) -> f32 {
        match self {
            PerformanceProfile::Quality => 60.0,
            PerformanceProfile::Balanced => 45.0,
            PerformanceProfile::Efficiency => 30.0,
        }
    }

    pub fn render_scale(self) -> f32 {
        match self {
            PerformanceProfile::Quality => 1.0,
            PerformanceProfile::Balanced => 0.9,
            PerformanceProfile::Efficiency => 0.75,
        }
    }

    pub fn particle_scale(self) -> f32 {
        match self {
            PerformanceProfile::Quality => 1.0,
            PerformanceProfile::Balanced => 0.8,
            PerformanceProfile::Efficiency => 0.6,
        }
    }
}

fn default_active() -> String {
    DEFAULT_WALLPAPER_ID.to_string()
}
fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Wallpaper used on monitors without a specific assignment.
    pub active_wallpaper: String,
    /// Optional per-monitor overrides keyed by monitor id (e.g. `DISPLAY2`).
    pub assignments: BTreeMap<String, String>,
    /// Per-wallpaper parameter overrides for desktop playback.
    pub overrides: BTreeMap<String, ParamMap>,
    pub profile: PerformanceProfile,
    /// Lower internal render resolution when the frame budget is exceeded.
    pub adaptive_quality: bool,
    /// Pause monitors covered by a fullscreen app or game.
    pub pause_on_fullscreen: bool,
    /// Pause when the desktop is hidden, locked or in presentation mode.
    pub pause_when_hidden: bool,
    /// Pause on battery. When false, rendering drops to a low frame rate.
    pub pause_on_battery: bool,
    /// Manual pause from the tray or UI.
    pub paused: bool,
    pub audio: AudioSettings,
    pub launch_at_startup: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            active_wallpaper: default_active(),
            assignments: BTreeMap::new(),
            overrides: BTreeMap::new(),
            profile: PerformanceProfile::Quality,
            adaptive_quality: true,
            pause_on_fullscreen: true,
            pause_when_hidden: true,
            pause_on_battery: false,
            paused: false,
            audio: AudioSettings::default(),
            launch_at_startup: false,
        }
    }
}

impl Settings {
    pub fn wallpaper_for(&self, monitor_id: &str) -> &str {
        self.assignments
            .get(monitor_id)
            .map(String::as_str)
            .unwrap_or(self.active_wallpaper.as_str())
    }

    /// Apply a wallpaper to every monitor by clearing per-monitor overrides.
    pub fn set_active_everywhere(&mut self, wallpaper_id: &str) {
        self.active_wallpaper = wallpaper_id.to_string();
        self.assignments.clear();
    }

    pub fn normalized(mut self) -> Self {
        self.audio = self.audio.normalized();
        self
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MonitorStatus {
    pub monitor: String,
    pub name: String,
    pub wallpaper: String,
    pub wallpaper_name: String,
    pub fps: f32,
    pub width: u32,
    pub height: u32,
    /// Empty when running, otherwise `fullscreen`, `battery`, `hidden`, `locked`, `user` or `error`.
    pub paused: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkerStatus {
    pub pid: u32,
    /// Unix time in milliseconds when the worker last wrote this status.
    pub updated_at_ms: u64,
    pub running: bool,
    pub gpu: String,
    pub profile: String,
    pub audio_summary: String,
    pub error: Option<String>,
    pub monitors: Vec<MonitorStatus>,
}

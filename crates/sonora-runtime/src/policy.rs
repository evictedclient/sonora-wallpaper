//! Pause, frame-rate and adaptive-resolution policies.
//!
//! The worker asks these pure functions what to do for each monitor. Keeping
//! the rules free of Win32 and GPU state makes them easy to test.

use sonora_core::{PerformanceProfile, Settings};
use sonora_desktop::EnvironmentState;

/// Lowest internal render scale adaptive quality will choose.
pub const MIN_RENDER_SCALE: f32 = 0.5;

/// Why a monitor should stop rendering right now, if at all. The returned
/// string is stored in `MonitorStatus.paused` and shown in the Studio.
pub fn pause_reason(settings: &Settings, monitor_id: &str, env: &EnvironmentState) -> Option<&'static str> {
    if settings.paused {
        return Some("user");
    }
    if env.locked {
        return Some("locked");
    }
    if env.desktop_hidden || env.presentation {
        return Some("hidden");
    }
    if settings.pause_on_fullscreen {
        match env.foreground_fullscreen.as_deref() {
            Some("*") => return Some("fullscreen"),
            Some(id) if id == monitor_id => return Some("fullscreen"),
            _ => {}
        }
    }
    if settings.pause_on_battery && env.on_battery {
        return Some("battery");
    }
    None
}

/// Target frames per second for active monitors. Battery power lowers the cap
/// even when rendering is not paused, and manual pause does not change it.
pub fn target_fps(settings: &Settings, env: &EnvironmentState) -> f32 {
    let mut fps = settings.profile.target_fps();
    if env.on_battery {
        fps = fps.min(30.0);
    }
    fps.max(1.0)
}

/// Per-monitor adaptive state. `scale` is the current internal render scale;
/// `average_ms` is an exponential moving average of measured GPU frame time.
#[derive(Clone, Debug)]
pub struct AdaptiveState {
    pub scale: f32,
    pub average_ms: f32,
}

impl AdaptiveState {
    pub fn new(profile: PerformanceProfile) -> Self {
        Self {
            scale: profile.render_scale(),
            average_ms: 0.0,
        }
    }

    /// Drop stale load measurements, e.g. after a pause or wallpaper change.
    pub fn reset_load(&mut self, profile: PerformanceProfile) {
        self.average_ms = 0.0;
        self.scale = self.scale.clamp(MIN_RENDER_SCALE, profile.render_scale());
    }

    /// Called when the performance profile changes.
    pub fn set_profile(&mut self, profile: PerformanceProfile) {
        self.scale = self.scale.min(profile.render_scale()).max(MIN_RENDER_SCALE);
    }
}

/// Update the adaptive render scale from one measured frame time and return
/// the scale to use next. Without adaptive quality the profile's scale is
/// returned unchanged.
pub fn adapt_scale(
    settings: &Settings,
    env: &EnvironmentState,
    state: &mut AdaptiveState,
    frame_ms: f32,
) -> f32 {
    let base = settings.profile.render_scale();
    if !settings.adaptive_quality {
        state.average_ms = 0.0;
        state.scale = base;
        return base;
    }
    if !frame_ms.is_finite() || frame_ms <= 0.0 {
        return state.scale;
    }
    state.average_ms = if state.average_ms <= 0.0 {
        frame_ms
    } else {
        state.average_ms * 0.85 + frame_ms * 0.15
    };
    let budget = 1000.0 / target_fps(settings, env);
    if state.average_ms > budget * 1.12 {
        state.scale -= 0.06;
    } else if state.average_ms < budget * 0.70 {
        state.scale += 0.03;
    }
    state.scale = state.scale.clamp(MIN_RENDER_SCALE, base);
    state.scale
}

/// Seconds between frames for a target FPS.
pub fn frame_interval_secs(fps: f32) -> f32 {
    1.0 / fps.max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> EnvironmentState {
        EnvironmentState::default()
    }

    #[test]
    fn fullscreen_pauses_only_the_covered_monitor() {
        let settings = Settings::default();
        let mut e = env();
        e.foreground_fullscreen = Some("DISPLAY2".into());
        assert_eq!(pause_reason(&settings, "DISPLAY1", &e), None);
        assert_eq!(pause_reason(&settings, "DISPLAY2", &e), Some("fullscreen"));

        e.foreground_fullscreen = Some("*".into());
        assert_eq!(pause_reason(&settings, "DISPLAY1", &e), Some("fullscreen"));
        assert_eq!(pause_reason(&settings, "DISPLAY2", &e), Some("fullscreen"));

        let relaxed = Settings {
            pause_on_fullscreen: false,
            ..Settings::default()
        };
        assert_eq!(pause_reason(&relaxed, "DISPLAY2", &e), None);
    }

    #[test]
    fn hidden_locked_user_and_battery_rules() {
        let settings = Settings::default();
        let mut e = env();
        e.desktop_hidden = true;
        assert_eq!(pause_reason(&settings, "DISPLAY1", &e), Some("hidden"));
        e.desktop_hidden = false;
        e.locked = true;
        assert_eq!(pause_reason(&settings, "DISPLAY1", &e), Some("locked"));
        e.locked = false;
        e.presentation = true;
        assert_eq!(pause_reason(&settings, "DISPLAY1", &e), Some("hidden"));
        e.presentation = false;

        e.on_battery = true;
        assert_eq!(pause_reason(&settings, "DISPLAY1", &e), None);
        let mut battery_pause = Settings {
            pause_on_battery: true,
            ..Settings::default()
        };
        assert_eq!(pause_reason(&battery_pause, "DISPLAY1", &e), Some("battery"));
        // User pause wins over everything else.
        battery_pause.paused = true;
        assert_eq!(pause_reason(&battery_pause, "DISPLAY1", &e), Some("user"));
    }

    #[test]
    fn battery_lowers_the_frame_cap() {
        let mut settings = Settings {
            profile: PerformanceProfile::Quality,
            ..Settings::default()
        };
        let mut e = env();
        assert_eq!(target_fps(&settings, &e), 60.0);
        e.on_battery = true;
        assert_eq!(target_fps(&settings, &e), 30.0);
        settings.profile = PerformanceProfile::Efficiency;
        assert_eq!(target_fps(&settings, &e), 30.0);
        settings.profile = PerformanceProfile::Balanced;
        assert_eq!(target_fps(&settings, &e), 30.0);
        e.on_battery = false;
        assert_eq!(target_fps(&settings, &e), 45.0);
    }

    #[test]
    fn adaptive_scale_drops_under_load_and_recovers() {
        let settings = Settings::default();
        let e = env();
        let mut state = AdaptiveState::new(settings.profile);
        assert_eq!(state.scale, 1.0);
        // Budget at 60 FPS is 16.7 ms; 30 ms frames are over budget.
        for _ in 0..20 {
            adapt_scale(&settings, &e, &mut state, 30.0);
        }
        assert!(state.scale < 0.75, "scale should drop under load, got {}", state.scale);
        let low = state.scale;
        assert!(low >= MIN_RENDER_SCALE);
        // Fast frames let it climb back up, never above the profile scale.
        for _ in 0..200 {
            adapt_scale(&settings, &e, &mut state, 2.0);
        }
        assert!((state.scale - settings.profile.render_scale()).abs() < 0.001);
    }

    #[test]
    fn adaptive_scale_respects_profile_and_toggle() {
        let mut settings = Settings {
            profile: PerformanceProfile::Efficiency,
            ..Settings::default()
        };
        let e = env();
        let mut state = AdaptiveState::new(settings.profile);
        for _ in 0..30 {
            adapt_scale(&settings, &e, &mut state, 100.0);
        }
        assert!(state.scale >= MIN_RENDER_SCALE - 0.001 && state.scale <= 0.75);
        assert_eq!(state.scale, MIN_RENDER_SCALE);

        settings.adaptive_quality = false;
        settings.profile = PerformanceProfile::Balanced;
        state.set_profile(PerformanceProfile::Balanced);
        for _ in 0..30 {
            adapt_scale(&settings, &e, &mut state, 200.0);
        }
        assert_eq!(state.scale, 0.9);
    }
}

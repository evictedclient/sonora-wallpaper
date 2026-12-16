//! Non-Windows fallbacks so the workspace still compiles on other platforms.

use crate::{DesktopError, EnvironmentState, MonitorInfo, WallpaperWindow};

pub fn init_process_dpi() {}

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    Vec::new()
}

pub fn create_attached_window(_monitor: &MonitorInfo) -> Result<WallpaperWindow, DesktopError> {
    Err(DesktopError::msg(
        "Desktop wallpapers are only supported on Windows.",
    ))
}

pub fn window_is_attached(_window: &WallpaperWindow) -> bool {
    false
}

pub fn probe_environment() -> EnvironmentState {
    EnvironmentState::default()
}

pub fn autostart_enabled() -> bool {
    false
}

pub fn set_autostart(_enabled: bool) -> Result<(), DesktopError> {
    Err(DesktopError::msg("Autostart is only supported on Windows."))
}

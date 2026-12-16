//! Windows desktop integration for Sonora.
//!
//! - Physical-pixel monitor enumeration with DPI and refresh rate.
//! - Attaching render windows behind desktop icons on both the classic
//!   WorkerW layout and the Windows 11 24H2+ raised Progman layout.
//! - Read-only probes for fullscreen apps, the locked/presentation session,
//!   and battery power.
//! - Current-user autostart through `HKCU\...\Run`.
//!
//! The attachment code relies on undocumented Explorer window hierarchy
//! details; each attach re-detects the current layout instead of assuming an
//! OS build number.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(windows)]
#[path = "platform_windows.rs"]
mod platform;
#[cfg(not(windows))]
#[path = "platform_stub.rs"]
mod platform;
mod pure;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DesktopError {
    #[error("{0}")]
    Message(String),
}

impl DesktopError {
    pub fn msg(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f32,
    pub refresh_hz: u32,
    pub primary: bool,
}

impl Default for MonitorInfo {
    fn default() -> Self {
        Self {
            id: "DISPLAY1".into(),
            name: "Display".into(),
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale_factor: 1.0,
            refresh_hz: 60,
            primary: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EnvironmentState {
    pub on_battery: bool,
    /// `Some(monitor_id)` when a fullscreen app covers that monitor.
    /// `Some("*")` means exclusive-fullscreen was reported but no single
    /// monitor could be identified, so every monitor should pause.
    pub foreground_fullscreen: Option<String>,
    /// Session is locked, screensaver active, presentation mode, or the
    /// desktop is otherwise not visible.
    pub desktop_hidden: bool,
    pub presentation: bool,
    pub locked: bool,
}

#[derive(Clone, Debug)]
pub struct WallpaperWindow {
    pub hwnd: isize,
    pub parent: isize,
    pub monitor_id: String,
    pub width: u32,
    pub height: u32,
    /// True when the window was attached as a layered child of Progman
    /// (the raised Windows 11 24H2+ layout) instead of a classic WorkerW.
    pub raised: bool,
}

/// Opt this process into per-monitor-v2 DPI awareness. Safe to call often;
/// only the first call has an effect.
pub fn init_process_dpi() {
    platform::init_process_dpi();
}

/// Enumerate active monitors in physical pixels, primary first, then by
/// virtual-screen position.
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    platform::enumerate_monitors()
}

/// Create a hidden window for `monitor`, attach it behind desktop icons and
/// return its handle. The caller creates the wgpu surface after this returns.
pub fn create_attached_window(monitor: &MonitorInfo) -> Result<WallpaperWindow, DesktopError> {
    platform::create_attached_window(monitor)
}

/// True while both our window and its desktop parent exist and stay linked.
pub fn window_is_attached(window: &WallpaperWindow) -> bool {
    platform::window_is_attached(window)
}

/// Read-only probe of fullscreen, session, presentation and power state.
/// Intended to be polled about every 500 ms.
pub fn probe_environment() -> EnvironmentState {
    platform::probe_environment()
}

/// True when the current user's Run key has a `Sonora` autostart entry.
pub fn autostart_enabled() -> bool {
    platform::autostart_enabled()
}

/// Enable or disable launching Sonora at sign-in (`<exe> --autostart`).
pub fn set_autostart(enabled: bool) -> Result<(), DesktopError> {
    platform::set_autostart(enabled)
}

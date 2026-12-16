//! Windows desktop integration: monitor enumeration, WorkerW/Progman
//! wallpaper attachment, fullscreen/battery/session probes and autostart.
//!
//! Public contract (implemented in this crate):
//! - `enumerate_monitors() -> Vec<MonitorInfo>`
//! - `create_attached_window(&MonitorInfo) -> Result<WallpaperWindow, DesktopError>`
//! - `window_is_attached(&WallpaperWindow) -> bool`
//! - `probe_environment() -> EnvironmentState`
//! - `autostart_enabled() -> bool`, `set_autostart(bool) -> Result<(), DesktopError>`
//! - `init_process_dpi()`

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DesktopError {
    #[error("{0}")]
    Message(String),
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
    pub foreground_fullscreen: Option<String>,
    /// Session is locked, screensaver is active, presentation mode or busy.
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
    pub raised: bool,
}

pub fn init_process_dpi() {}

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    Vec::new()
}

pub fn create_attached_window(_monitor: &MonitorInfo) -> Result<WallpaperWindow, DesktopError> {
    Err(DesktopError::Message("sonora-desktop stub".into()))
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
    Err(DesktopError::Message("sonora-desktop stub".into()))
}

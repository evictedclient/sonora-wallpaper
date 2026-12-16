//! Pure helpers shared by the Windows backend and its tests. Keeping these
//! free of Win32 calls lets them run on any machine.

pub(crate) const WINDOW_CLASS: &str = "SonoraWallpaper";

// Window style bits (stable Win32 values; duplicated here so pure logic can
// be tested without linking user32).
pub(crate) const STYLE_VISIBLE: u32 = 0x1000_0000;
pub(crate) const STYLE_CHILD: u32 = 0x4000_0000;
pub(crate) const STYLE_POPUP: u32 = 0x8000_0000;
pub(crate) const STYLE_CAPTION: u32 = 0x00C0_0000;
pub(crate) const STYLE_THICKFRAME: u32 = 0x0004_0000;
pub(crate) const STYLE_DLGFRAME: u32 = 0x0040_0000;
pub(crate) const STYLE_SYSMENU: u32 = 0x0008_0000;
pub(crate) const STYLE_MINIMIZEBOX: u32 = 0x0002_0000;
pub(crate) const STYLE_MAXIMIZEBOX: u32 = 0x0001_0000;
pub(crate) const STYLE_CLIPSIBLINGS: u32 = 0x0400_0000;
pub(crate) const STYLE_CLIPCHILDREN: u32 = 0x0200_0000;

pub(crate) const EX_APPWINDOW: u32 = 0x0004_0000;
pub(crate) const EX_WINDOWEDGE: u32 = 0x0000_0100;
pub(crate) const EX_TOOLWINDOW: u32 = 0x0000_0080;
pub(crate) const EX_LAYERED: u32 = 0x0008_0000;
pub(crate) const EX_NOACTIVATE: u32 = 0x0800_0000;
pub(crate) const EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub(crate) fn width(&self) -> u32 {
        (self.right as i64 - self.left as i64).max(0) as u32
    }

    pub(crate) fn height(&self) -> u32 {
        (self.bottom as i64 - self.top as i64).max(0) as u32
    }
}

/// Normalise a display device name (`\\.\DISPLAY1`) into a stable key (`DISPLAY1`).
pub(crate) fn normalize_device_id(device: &str) -> String {
    let trimmed = device.trim();
    let stripped = trimmed
        .strip_prefix(r"\\.\")
        .or_else(|| trimmed.strip_prefix(r"\\?\"))
        .unwrap_or(trimmed);
    let cleaned = stripped.trim_matches('\\').trim();
    if cleaned.is_empty() {
        "DISPLAY".to_string()
    } else {
        cleaned.to_ascii_uppercase()
    }
}

/// Human-readable monitor name derived from the device name.
pub(crate) fn display_name(device: &str) -> String {
    let id = normalize_device_id(device);
    let digits: String = id
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if !digits.is_empty() {
        format!("Display {digits}")
    } else if id == "DISPLAY" {
        "Display".to_string()
    } else {
        id
    }
}

/// True when `outer` covers `inner` on every edge, allowing `tolerance`
/// physical pixels of slack (DWM invisible borders, rounding).
pub(crate) fn rect_covers(outer: RectI, inner: RectI, tolerance: i32) -> bool {
    let t = tolerance.max(0) as i64;
    let outer_left = outer.left as i64;
    let outer_top = outer.top as i64;
    let outer_right = outer.right as i64;
    let outer_bottom = outer.bottom as i64;
    let inner_left = inner.left as i64;
    let inner_top = inner.top as i64;
    let inner_right = inner.right as i64;
    let inner_bottom = inner.bottom as i64;
    outer_left <= inner_left + t
        && outer_top <= inner_top + t
        && outer_right >= inner_right - t
        && outer_bottom >= inner_bottom - t
}

/// True when the window is a plausible borderless fullscreen app: visible,
/// not minimized/cloaked, no thick or dialog frame, and no tool/window edge.
pub(crate) fn fullscreen_candidate(style: u32, ex_style: u32, iconic: bool, cloaked: bool) -> bool {
    if iconic || cloaked {
        return false;
    }
    if style & STYLE_VISIBLE == 0 {
        return false;
    }
    if style & (STYLE_THICKFRAME | STYLE_DLGFRAME) != 0 {
        return false;
    }
    if ex_style & (EX_TOOLWINDOW | EX_WINDOWEDGE) != 0 {
        return false;
    }
    true
}

/// Shell/desktop windows are never treated as fullscreen applications.
pub(crate) fn is_shell_class(class: &str) -> bool {
    let lower = class.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "progman" | "workerw" | "sonorawallpaper" | "windows.ui.core.corewindow"
    ) || lower.starts_with("shell_")
}

/// On battery when ACLineStatus is 0 (offline). 255 (unknown) is not battery.
pub(crate) fn battery_on(ac_line_status: u8) -> bool {
    ac_line_status == 0
}

/// Windows reports 0 or 1 Hz for "hardware default"; use 60 in that case.
pub(crate) fn sanitize_refresh(hz: u32) -> u32 {
    if hz <= 1 {
        60
    } else {
        hz
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_ids_normalise() {
        assert_eq!(normalize_device_id(r"\\.\DISPLAY1"), "DISPLAY1");
        assert_eq!(normalize_device_id(r"\\.\display12"), "DISPLAY12");
        assert_eq!(normalize_device_id(r"\\?\DISPLAY3"), "DISPLAY3");
        assert_eq!(normalize_device_id("  "), "DISPLAY");
        assert_eq!(normalize_device_id("DISPLAY2"), "DISPLAY2");
    }

    #[test]
    fn display_names_are_readable() {
        assert_eq!(display_name(r"\\.\DISPLAY1"), "Display 1");
        assert_eq!(display_name(r"\\.\DISPLAY12"), "Display 12");
        assert_eq!(display_name(""), "Display");
    }

    #[test]
    fn rect_cover_checks_all_edges_with_tolerance() {
        let monitor = RectI {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        assert!(rect_covers(monitor, monitor, 0));
        assert!(rect_covers(
            RectI {
                left: -8,
                top: -8,
                right: 1928,
                bottom: 1088
            },
            monitor,
            2
        ));
        assert!(!rect_covers(
            RectI {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040
            },
            monitor,
            2
        ));
        assert!(!rect_covers(
            RectI {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1077
            },
            monitor,
            2
        ));
        assert!(rect_covers(
            RectI {
                left: 2,
                top: 0,
                right: 1918,
                bottom: 1080
            },
            monitor,
            2
        ));
    }

    #[test]
    fn negative_origin_monitor_rects_work() {
        let monitor = RectI {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 880,
        };
        assert_eq!(monitor.width(), 1920);
        assert_eq!(monitor.height(), 1080);
        assert!(rect_covers(
            RectI {
                left: -1928,
                top: -208,
                right: 8,
                bottom: 888
            },
            monitor,
            2
        ));
    }

    #[test]
    fn fullscreen_candidates_filter_chrome() {
        let borderless = STYLE_POPUP | STYLE_VISIBLE;
        assert!(fullscreen_candidate(borderless, 0, false, false));
        // Chrome F11-style window with an extended client area but no thick frame.
        assert!(fullscreen_candidate(
            STYLE_VISIBLE,
            EX_APPWINDOW,
            false,
            false
        ));
        assert!(!fullscreen_candidate(
            borderless | STYLE_THICKFRAME,
            0,
            false,
            false
        ));
        assert!(!fullscreen_candidate(
            borderless | STYLE_DLGFRAME,
            0,
            false,
            false
        ));
        assert!(!fullscreen_candidate(
            borderless,
            EX_TOOLWINDOW,
            false,
            false
        ));
        assert!(!fullscreen_candidate(
            borderless,
            EX_WINDOWEDGE,
            false,
            false
        ));
        assert!(!fullscreen_candidate(borderless, 0, true, false));
        assert!(!fullscreen_candidate(borderless, 0, false, true));
        assert!(!fullscreen_candidate(STYLE_POPUP, 0, false, false));
    }

    #[test]
    fn shell_classes_are_excluded() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "SonoraWallpaper",
            "Windows.UI.Core.CoreWindow",
        ] {
            assert!(is_shell_class(class), "{class} should be treated as shell");
        }
        assert!(!is_shell_class("Chrome_WidgetWin_1"));
        assert!(!is_shell_class("UnityWndClass"));
        assert!(!is_shell_class(""));
    }

    #[test]
    fn battery_and_refresh_rules() {
        assert!(battery_on(0));
        assert!(!battery_on(1));
        assert!(!battery_on(255));
        assert_eq!(sanitize_refresh(0), 60);
        assert_eq!(sanitize_refresh(1), 60);
        assert_eq!(sanitize_refresh(144), 144);
    }
}

//! Windows implementation. All geometry is in physical pixels.

use std::ffi::c_void;
use std::mem::size_of;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, ScreenToClient,
    DEVMODEW, ENUM_CURRENT_SETTINGS, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST,
};

const MONITORINFOF_PRIMARY: u32 = 0x0000_0001;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows, FindWindowExW, FindWindowW,
    GetClassNameW, GetForegroundWindow, GetParent, GetWindowLongPtrW, GetWindowRect, IsIconic,
    IsWindow, IsWindowVisible, RegisterClassExW, SendMessageTimeoutW, SetLayeredWindowAttributes,
    SetParent, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_BOTTOM,
    LWA_ALPHA, SET_WINDOW_POS_FLAGS, SMTO_ABORTIFHUNG, SMTO_NORMAL, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
    WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW, WNDCLASS_STYLES,
};

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::pure::{
    battery_on, display_name, fullscreen_candidate, is_shell_class, normalize_device_id,
    rect_covers, sanitize_refresh, RectI, EX_APPWINDOW, EX_LAYERED, EX_NOACTIVATE,
    EX_NOREDIRECTIONBITMAP, EX_TOOLWINDOW, EX_WINDOWEDGE, STYLE_CAPTION, STYLE_CHILD,
    STYLE_CLIPCHILDREN, STYLE_CLIPSIBLINGS, STYLE_DLGFRAME, STYLE_MAXIMIZEBOX, STYLE_MINIMIZEBOX,
    STYLE_POPUP, STYLE_SYSMENU, STYLE_THICKFRAME, WINDOW_CLASS,
};
use crate::{DesktopError, EnvironmentState, MonitorInfo, WallpaperWindow};

const PROGMAN_SPAWN_WORKER_MESSAGE: u32 = 0x052C;
const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const FULLSCREEN_TOLERANCE_PX: i32 = 2;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE: &str = "Sonora";

// ---------------------------------------------------------------------------
// Small adapters that accept either BOOL or Result/HRESULT return types.
// ---------------------------------------------------------------------------

trait WinOk {
    fn win_ok(self) -> bool;
}

impl WinOk for BOOL {
    fn win_ok(self) -> bool {
        self.as_bool()
    }
}

impl WinOk for windows::core::Result<()> {
    fn win_ok(self) -> bool {
        self.is_ok()
    }
}

impl WinOk for windows::core::HRESULT {
    fn win_ok(self) -> bool {
        self.is_ok()
    }
}

trait WinHwnd {
    fn win_hwnd(self) -> Option<HWND>;
}

impl WinHwnd for HWND {
    fn win_hwnd(self) -> Option<HWND> {
        if !self.0.is_null() {
            Some(self)
        } else {
            None
        }
    }
}

impl WinHwnd for windows::core::Result<HWND> {
    fn win_hwnd(self) -> Option<HWND> {
        self.ok().filter(|h| !h.0.is_null())
    }
}

fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn to_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

fn hwnd_raw(h: HWND) -> isize {
    h.0 as isize
}

// ---------------------------------------------------------------------------
// DPI
// ---------------------------------------------------------------------------

static DPI_INIT: OnceLock<()> = OnceLock::new();

pub fn init_process_dpi() {
    DPI_INIT.get_or_init(|| {
        // Fails harmlessly if the awareness was already set (e.g. by a host).
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    });
}

// ---------------------------------------------------------------------------
// Monitors
// ---------------------------------------------------------------------------

unsafe extern "system" fn monitor_enum_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    if lparam.0 != 0 {
        let list = &mut *(lparam.0 as *mut Vec<HMONITOR>);
        list.push(hmonitor);
    }
    BOOL(1)
}

fn monitor_details(hmonitor: HMONITOR) -> Option<(RectI, bool, String)> {
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let ok =
        unsafe { GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut MONITORINFO) }.win_ok();
    if !ok {
        return None;
    }
    let r = info.monitorInfo.rcMonitor;
    let rect = RectI {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    };
    let len = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    let device = String::from_utf16_lossy(&info.szDevice[..len]);
    let primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
    Some((rect, primary, device))
}

fn dpi_scale_for(hmonitor: HMONITOR) -> f32 {
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let ok =
        unsafe { GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.win_ok();
    if ok && dpi_x > 0 {
        ((dpi_x as f32 / 96.0) * 100.0).round() / 100.0
    } else {
        1.0
    }
}

fn refresh_for_device(device: &str) -> u32 {
    let wide = wide_null(device);
    let mut devmode: DEVMODEW = unsafe { std::mem::zeroed() };
    devmode.dmSize = size_of::<DEVMODEW>() as u16;
    let ok =
        unsafe { EnumDisplaySettingsW(PCWSTR(wide.as_ptr()), ENUM_CURRENT_SETTINGS, &mut devmode) }
            .win_ok();
    if ok {
        sanitize_refresh(devmode.dmDisplayFrequency)
    } else {
        60
    }
}

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    init_process_dpi();
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(monitor_enum_proc),
            LPARAM(&mut handles as *mut Vec<HMONITOR> as isize),
        );
    }

    let mut monitors = Vec::with_capacity(handles.len());
    for hmon in handles {
        let Some((rect, primary, device)) = monitor_details(hmon) else {
            continue;
        };
        let width = rect.width();
        let height = rect.height();
        if width == 0 || height == 0 {
            continue;
        }
        let id = normalize_device_id(&device);
        monitors.push(MonitorInfo {
            id,
            name: display_name(&device),
            x: rect.left,
            y: rect.top,
            width,
            height,
            scale_factor: dpi_scale_for(hmon),
            refresh_hz: refresh_for_device(&device),
            primary,
        });
    }
    monitors.sort_by(|a, b| {
        b.primary
            .cmp(&a.primary)
            .then_with(|| a.x.cmp(&b.x))
            .then_with(|| a.y.cmp(&b.y))
            .then_with(|| a.id.cmp(&b.id))
    });
    monitors
}

// ---------------------------------------------------------------------------
// Window helpers
// ---------------------------------------------------------------------------

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn window_style(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

fn window_ex_style(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn find_top(class: &str) -> Option<HWND> {
    let wide = wide_null(class);
    unsafe { FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null()) }.win_hwnd()
}

fn find_child_after(parent: Option<HWND>, after: Option<HWND>, class: &str) -> Option<HWND> {
    let wide = wide_null(class);
    unsafe {
        FindWindowExW(
            parent.unwrap_or_default(),
            after.unwrap_or_default(),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
        )
    }
    .win_hwnd()
}

unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 != 0 {
        let list = &mut *(lparam.0 as *mut Vec<HWND>);
        list.push(hwnd);
    }
    BOOL(1)
}

fn top_level_windows() -> Vec<HWND> {
    let mut list: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(enum_window_proc),
            LPARAM(&mut list as *mut Vec<HWND> as isize),
        );
    }
    list
}

fn parent_of(hwnd: HWND) -> Option<HWND> {
    unsafe { GetParent(hwnd) }.win_hwnd()
}

fn set_pos(
    hwnd: HWND,
    insert_after: HWND,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    flags: SET_WINDOW_POS_FLAGS,
) -> bool {
    unsafe { SetWindowPos(hwnd, insert_after, x, y, cx, cy, flags) }.win_ok()
}

fn destroy_window(hwnd: HWND) {
    if !hwnd.0.is_null() {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

// ---------------------------------------------------------------------------
// Desktop host detection and window attachment
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Host {
    /// Classic layout: an empty WorkerW immediately behind the icon-host WorkerW.
    Classic { parent: HWND },
    /// Raised Windows 11 24H2+ layout (or icons hosted directly by Progman):
    /// a layered child of Progman inserted just under SHELLDLL_DefView.
    Progman { parent: HWND, defview: HWND },
}

impl Host {
    fn parent(self) -> HWND {
        match self {
            Host::Classic { parent } | Host::Progman { parent, .. } => parent,
        }
    }

    fn raised(self) -> bool {
        matches!(self, Host::Progman { .. })
    }

    fn defview(self) -> Option<HWND> {
        match self {
            Host::Progman { defview, .. } => Some(defview),
            Host::Classic { .. } => None,
        }
    }
}

fn detect_classic_host(progman: HWND) -> Option<Host> {
    // Classic layout: the icon-host top-level window has SHELLDLL_DefView as a
    // direct child; the empty WorkerW immediately after it is the wallpaper host.
    for icon_host in top_level_windows() {
        if icon_host == progman {
            continue;
        }
        if find_child_after(Some(icon_host), None, "SHELLDLL_DefView").is_none() {
            continue;
        }
        if let Some(worker) = find_child_after(None, Some(icon_host), "WorkerW") {
            if worker != icon_host && worker != progman {
                return Some(Host::Classic { parent: worker });
            }
        }
    }
    None
}

fn detect_host(progman: HWND, allow_progman_fallback: bool) -> Option<Host> {
    let raised_flag = window_ex_style(progman) & EX_NOREDIRECTIONBITMAP != 0;

    if raised_flag {
        // Raised Windows 11 24H2+ layout: SHELLDLL_DefView stays directly under
        // Progman and a shell WorkerW (usually one per display) sits beneath it.
        if let Some(defview) = find_child_after(Some(progman), None, "SHELLDLL_DefView") {
            return Some(Host::Progman {
                parent: progman,
                defview,
            });
        }
        // Third-party shells can still use a classic top-level WorkerW host.
        return detect_classic_host(progman);
    }

    if let Some(host) = detect_classic_host(progman) {
        return Some(host);
    }

    if allow_progman_fallback {
        // After a 0x052C probe, some builds keep SHELLDLL_DefView under Progman
        // and add a child WorkerW beneath it without setting
        // WS_EX_NOREDIRECTIONBITMAP. Treat that as the Progman-layered layout.
        // Before the probe we deliberately do NOT take this path: an unsplit
        // classic desktop also has DefView directly under Progman.
        if let Some(defview) = find_child_after(Some(progman), None, "SHELLDLL_DefView") {
            if find_child_after(Some(progman), None, "WorkerW").is_some() {
                return Some(Host::Progman {
                    parent: progman,
                    defview,
                });
            }
        }
    }
    None
}

fn resolve_host(progman: HWND) -> Result<Host, DesktopError> {
    if let Some(host) = detect_host(progman, false) {
        return Ok(host);
    }

    // Send the spawn message once; never in a retry loop, because a second
    // message can tear down and rebuild the whole shell hierarchy.
    unsafe {
        let _ = SendMessageTimeoutW(
            progman,
            PROGMAN_SPAWN_WORKER_MESSAGE,
            WPARAM(0xD),
            LPARAM(0x1),
            SMTO_NORMAL | SMTO_ABORTIFHUNG,
            1000,
            None,
        );
    }

    // WorkerW creation is asynchronous. Probe for up to ~1 second.
    let deadline = Instant::now() + Duration::from_millis(1100);
    loop {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(host) = detect_host(progman, true) {
            return Ok(host);
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    Err(DesktopError::msg(
        "Could not find the desktop wallpaper host (WorkerW/Progman). Explorer may be restarting.",
    ))
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

static CLASS_REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();

fn module_instance() -> Result<HINSTANCE, DesktopError> {
    let module = unsafe { GetModuleHandleW(None) }
        .map_err(|e| DesktopError::msg(format!("GetModuleHandleW failed: {e}")))?;
    Ok(HINSTANCE(module.0))
}

fn ensure_window_class(hinstance: HINSTANCE) -> Result<(), DesktopError> {
    let result = CLASS_REGISTERED.get_or_init(|| {
        let class_wide = wide_null(WINDOW_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: Default::default(),
            hCursor: Default::default(),
            hbrBackground: Default::default(),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: PCWSTR(class_wide.as_ptr()),
            hIconSm: Default::default(),
        };
        let atom = unsafe { RegisterClassExW(&wc) };
        if atom == 0 {
            let code = unsafe { windows::Win32::Foundation::GetLastError() }.0;
            if code != ERROR_CLASS_ALREADY_EXISTS {
                return Err(format!("RegisterClassExW failed (Win32 error {code})"));
            }
        }
        Ok(())
    });
    result.clone().map_err(DesktopError::msg)
}

/// Move shell-owned child WorkerW windows beneath our layer so a layered child
/// inserted after DefView stays above the shell's wallpaper worker.
fn lower_shell_workers(progman: HWND, own: HWND) {
    let mut previous: Option<HWND> = None;
    while let Some(worker) = find_child_after(Some(progman), previous, "WorkerW") {
        if worker != own {
            let _ = set_pos(
                worker,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
        previous = Some(worker);
    }
}

pub fn create_attached_window(monitor: &MonitorInfo) -> Result<WallpaperWindow, DesktopError> {
    init_process_dpi();

    let width = monitor.width.max(1);
    let height = monitor.height.max(1);
    let hinstance = module_instance()?;
    ensure_window_class(hinstance)?;

    let class_wide = wide_null(WINDOW_CLASS);
    let title_wide = wide_null("Sonora Wallpaper");

    // Start as a hidden, borderless, non-activating top-level window. It is
    // reparented below before it is ever shown.
    let initial_ex = WINDOW_EX_STYLE(EX_NOACTIVATE | EX_TOOLWINDOW);
    let initial_style = WINDOW_STYLE(STYLE_POPUP | STYLE_CLIPCHILDREN | STYLE_CLIPSIBLINGS);
    let hwnd = unsafe {
        CreateWindowExW(
            initial_ex,
            PCWSTR(class_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            initial_style,
            0,
            0,
            width as i32,
            height as i32,
            None,
            None,
            hinstance,
            None,
        )
    }
    .win_hwnd()
    .ok_or_else(|| DesktopError::msg("CreateWindowExW failed for the wallpaper window."))?;

    let progman = match find_top("Progman") {
        Some(h) => h,
        None => {
            destroy_window(hwnd);
            return Err(DesktopError::msg("Progman window not found."));
        }
    };
    let host = match resolve_host(progman) {
        Ok(h) => h,
        Err(e) => {
            destroy_window(hwnd);
            return Err(e);
        }
    };
    let parent = host.parent();
    let raised = host.raised();

    let old_style = window_style(hwnd);
    let clear_style = STYLE_POPUP
        | STYLE_CAPTION
        | STYLE_THICKFRAME
        | STYLE_DLGFRAME
        | STYLE_SYSMENU
        | STYLE_MINIMIZEBOX
        | STYLE_MAXIMIZEBOX;
    let new_style =
        (old_style & !clear_style) | STYLE_CHILD | STYLE_CLIPSIBLINGS | STYLE_CLIPCHILDREN;
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_STYLE, new_style as isize);
    }

    let old_ex = window_ex_style(hwnd);
    let mut new_ex = (old_ex & !(EX_APPWINDOW | EX_WINDOWEDGE)) | EX_NOACTIVATE | EX_TOOLWINDOW;
    if raised {
        new_ex |= EX_LAYERED;
    }
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex as isize);
    }

    if raised {
        // Important: add the layered style and alpha before SetParent, or
        // DirectComposition presents can fail on the raised desktop.
        let ok = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) }.win_ok();
        if !ok {
            destroy_window(hwnd);
            return Err(DesktopError::msg(
                "SetLayeredWindowAttributes failed for the raised-desktop wallpaper window.",
            ));
        }
    }

    // Reparent. The previous parent is null (our window starts top-level and
    // hidden), so success is verified with GetParent afterwards.
    unsafe {
        let _ = SetParent(hwnd, parent);
    }
    if parent_of(hwnd) != Some(parent) {
        destroy_window(hwnd);
        return Err(DesktopError::msg(format!(
            "SetParent failed: could not attach the wallpaper window to the desktop host ({}).",
            if raised {
                "Progman raised layout"
            } else {
                "WorkerW classic layout"
            }
        )));
    }

    if let Some(defview) = host.defview() {
        // Keep the shell WorkerW at the bottom, then insert our child directly
        // after (visually beneath) SHELLDLL_DefView.
        lower_shell_workers(parent, hwnd);
        let queued = set_pos(
            hwnd,
            defview,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
        if !queued {
            let _ = set_pos(
                hwnd,
                defview,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    // Convert the monitor's physical screen origin into the host's client
    // coordinates, because SetParent keeps the child's top-left relative to
    // its new parent.
    let mut origin = POINT {
        x: monitor.x,
        y: monitor.y,
    };
    let converted = unsafe { ScreenToClient(parent, &mut origin) }.win_ok();
    if !converted {
        // Without a valid client origin the window would land in the wrong
        // place; fail cleanly rather than showing a misplaced wallpaper.
        destroy_window(hwnd);
        return Err(DesktopError::msg(
            "ScreenToClient failed while positioning the wallpaper window.",
        ));
    }

    let positioned = set_pos(
        hwnd,
        HWND::default(),
        origin.x,
        origin.y,
        width as i32,
        height as i32,
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS,
    );
    if !positioned {
        destroy_window(hwnd);
        return Err(DesktopError::msg(
            "SetWindowPos failed while positioning the wallpaper window.",
        ));
    }

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }

    if parent_of(hwnd) != Some(parent) {
        destroy_window(hwnd);
        return Err(DesktopError::msg(
            "The wallpaper window detached from the desktop host during setup.",
        ));
    }

    Ok(WallpaperWindow {
        hwnd: hwnd_raw(hwnd),
        parent: hwnd_raw(parent),
        monitor_id: monitor.id.clone(),
        width,
        height,
        raised,
    })
}

pub fn window_is_attached(window: &WallpaperWindow) -> bool {
    let own = to_hwnd(window.hwnd);
    let parent = to_hwnd(window.parent);
    let our_window_alive = unsafe { IsWindow(own) }.win_ok();
    let parent_alive = unsafe { IsWindow(parent) }.win_ok();
    our_window_alive && parent_alive && parent_of(own) == Some(parent)
}

// ---------------------------------------------------------------------------
// Environment probes
// ---------------------------------------------------------------------------

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        )
    }
    .win_ok();
    ok && cloaked != 0
}

fn window_bounds(hwnd: HWND) -> Option<RectI> {
    let mut rect = RECT::default();
    let dwt_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        )
    }
    .win_ok();
    if !dwt_ok || rect.right <= rect.left || rect.bottom <= rect.top {
        let raw_ok = unsafe { GetWindowRect(hwnd, &mut rect) }.win_ok();
        if !raw_ok {
            return None;
        }
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    Some(RectI {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

fn foreground_fullscreen_monitor() -> Option<String> {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return None;
    }
    if !unsafe { IsWindowVisible(fg) }.win_ok() {
        return None;
    }
    let class = class_name(fg);
    if class.is_empty() || is_shell_class(&class) {
        return None;
    }
    let style = window_style(fg);
    let ex_style = window_ex_style(fg);
    let iconic = unsafe { IsIconic(fg) }.win_ok();
    if !fullscreen_candidate(style, ex_style, iconic, is_cloaked(fg)) {
        return None;
    }
    let bounds = window_bounds(fg)?;
    let hmon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
    let (monitor_rect, _primary, device) = monitor_details(hmon)?;
    if rect_covers(bounds, monitor_rect, FULLSCREEN_TOLERANCE_PX) {
        Some(normalize_device_id(&device))
    } else {
        None
    }
}

pub fn probe_environment() -> EnvironmentState {
    let mut env = EnvironmentState::default();

    let mut power = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut power) }.win_ok() {
        env.on_battery = battery_on(power.ACLineStatus);
    }

    let mut fullscreen_reported = false;
    if let Ok(query) = unsafe { SHQueryUserNotificationState() } {
        if query == QUNS_NOT_PRESENT {
            // Locked, screensaver active, or inactive user session.
            env.locked = true;
            env.desktop_hidden = true;
        } else if query == QUNS_PRESENTATION_MODE {
            env.presentation = true;
            env.desktop_hidden = true;
        } else if query == QUNS_RUNNING_D3D_FULL_SCREEN {
            // Exclusive D3D fullscreen is reported globally, not per monitor.
            fullscreen_reported = true;
        } else if query == QUNS_BUSY {
            // "A full-screen application is running or Presentation Settings
            // are applied." Geometry below still lets us attribute it to one
            // monitor when possible.
            fullscreen_reported = true;
        }
    }

    // A lock/presentation session pauses everything; no need to inspect the
    // foreground window there.
    if !env.desktop_hidden {
        if let Some(monitor_id) = foreground_fullscreen_monitor() {
            env.foreground_fullscreen = Some(monitor_id);
        } else if fullscreen_reported {
            // The OS reports a busy/fullscreen state that we could not attribute
            // to one monitor (e.g. exclusive D3D or Presentation Settings).
            // "*" asks the runtime to pause all monitors.
            env.foreground_fullscreen = Some("*".to_string());
        }
    }

    env
}

// ---------------------------------------------------------------------------
// Autostart (current-user Run key)
// ---------------------------------------------------------------------------

pub fn autostart_enabled() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .ok()
        .and_then(|key| key.get_value::<String, _>(AUTOSTART_VALUE).ok())
        .is_some()
}

pub fn set_autostart(enabled: bool) -> Result<(), DesktopError> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        let exe = std::env::current_exe().map_err(|e| {
            DesktopError::msg(format!(
                "Cannot locate the Sonora executable for startup: {e}"
            ))
        })?;
        let exe_text = exe.to_string_lossy();
        if exe_text.contains('"') {
            return Err(DesktopError::msg(
                "The Sonora executable path contains a quote and cannot be registered for startup.",
            ));
        }
        let command = format!("\"{exe_text}\" --autostart");
        let (key, _) = hkcu.create_subkey(RUN_KEY).map_err(|e| {
            DesktopError::msg(format!("Cannot open the Windows startup registry key: {e}"))
        })?;
        key.set_value(AUTOSTART_VALUE, &command).map_err(|e| {
            DesktopError::msg(format!("Cannot write the Windows startup entry: {e}"))
        })?;
        Ok(())
    } else {
        match hkcu.open_subkey(RUN_KEY) {
            Ok(key) => match key.delete_value(AUTOSTART_VALUE) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(DesktopError::msg(format!(
                    "Cannot remove the Windows startup entry: {e}"
                ))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(DesktopError::msg(format!(
                "Cannot open the Windows startup registry key: {e}"
            ))),
        }
    }
}

// ---------------------------------------------------------------------------
// Read-only tests. Window attachment is intentionally not exercised here so
// tests never disturb the live desktop.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_ids_are_unique_and_sorted() {
        init_process_dpi();
        let monitors = enumerate_monitors();
        if monitors.is_empty() {
            return; // headless CI session
        }
        let mut ids = std::collections::BTreeSet::new();
        for m in &monitors {
            assert!(ids.insert(m.id.clone()), "duplicate monitor id {}", m.id);
            assert!(m.width > 0 && m.height > 0, "zero-size monitor {}", m.id);
            assert!(
                m.refresh_hz >= 30,
                "unexpected refresh rate {} on {}",
                m.refresh_hz,
                m.id
            );
            assert!(
                m.scale_factor > 0.25 && m.scale_factor <= 8.0,
                "bad scale {}",
                m.scale_factor
            );
            assert!(!m.name.is_empty());
        }
        let mut sorted = monitors.clone();
        sorted.sort_by(|a, b| {
            b.primary
                .cmp(&a.primary)
                .then_with(|| a.x.cmp(&b.x))
                .then_with(|| a.y.cmp(&b.y))
                .then_with(|| a.id.cmp(&b.id))
        });
        assert_eq!(
            monitors, sorted,
            "monitors should be primary-first then x/y"
        );
        assert!(monitors.iter().filter(|m| m.primary).count() <= 1);
    }

    #[test]
    fn environment_probe_is_safe_to_poll() {
        init_process_dpi();
        for _ in 0..3 {
            let env = probe_environment();
            if let Some(id) = &env.foreground_fullscreen {
                assert!(
                    id == "*" || id.starts_with("DISPLAY"),
                    "unexpected fullscreen id {id}"
                );
            }
            if env.locked {
                assert!(env.desktop_hidden, "a locked session is hidden");
            }
            if env.presentation {
                assert!(env.desktop_hidden, "presentation mode is hidden");
            }
        }
    }

    #[test]
    fn autostart_state_can_be_read() {
        // Read-only check: never writes the real Run key in tests.
        let _ = autostart_enabled();
    }

    #[test]
    fn class_name_helper_never_panics_on_invalid_handle() {
        assert!(class_name(to_hwnd(0)).is_empty());
        assert!(!window_is_attached(&WallpaperWindow {
            hwnd: 0,
            parent: 0,
            monitor_id: "DISPLAY1".into(),
            width: 1,
            height: 1,
            raised: false,
        }));
    }
}

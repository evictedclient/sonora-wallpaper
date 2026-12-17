//! The wallpaper worker: a headless process that renders wallpapers onto the
//! desktop behind icons, listens to system audio and obeys performance and
//! pause policies. The Studio starts it as `sonora-studio.exe --worker
//! [--parent <pid>] [--data-dir <path>]` and watches `status.json`.

use std::path::PathBuf;

/// Options parsed from the command line by the host executable.
#[derive(Clone, Debug, Default)]
pub struct WorkerOptions {
    pub data_dir: Option<PathBuf>,
    /// When set, the worker exits with code 3 as soon as this process is gone.
    pub parent_pid: Option<u32>,
}

/// Run the worker loop on the current thread. Returns the process exit code:
/// 0 normal stop, 1 startup/library error, 2 GPU error, 3 parent exited.
pub fn run_worker(options: WorkerOptions) -> i32 {
    #[cfg(windows)]
    {
        windows_impl(options)
    }
    #[cfg(not(windows))]
    {
        let _ = options;
        eprintln!("The Sonora desktop worker runs on Windows only.");
        1
    }
}

#[cfg(windows)]
mod win {
    use std::fs;
    use std::num::NonZeroIsize;
    use std::path::PathBuf;
    use std::process;
    use std::thread;
    use std::time::{Duration, Instant};

    use raw_window_handle::{
        RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
    };
    use sonora_audio::AudioEngine;
    use sonora_core::{MonitorStatus, ParamMap, Settings, WorkerStatus};
    use sonora_desktop::{EnvironmentState, MonitorInfo, WallpaperWindow};
    use sonora_render::{Renderer, Viewport, WallpaperInstance};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyWindow, DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };

    use crate::library::{log_line, sonora_now_ms, Library};
    use crate::policy::{adapt_scale, pause_reason, target_fps, AdaptiveState};
    use crate::status::{clear_status, write_status};
    use crate::worker::WorkerOptions;

    const ENV_POLL: Duration = Duration::from_millis(500);
    const MONITOR_SCAN: Duration = Duration::from_secs(3);
    const STATUS_INTERVAL: Duration = Duration::from_millis(500);

    struct MonitorOutput {
        monitor: MonitorInfo,
        window: WallpaperWindow,
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
        viewport: Viewport,
        instance: WallpaperInstance,
        wallpaper_id: String,
        wallpaper_name: String,
        adaptive: AdaptiveState,
        last_render: Option<Instant>,
        fps: f32,
        paused: String,
    }

    fn pump_messages() {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn close_window(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            let _ = DestroyWindow(HWND(hwnd as *mut core::ffi::c_void));
        }
    }

    /// True while the process with this pid is still running.
    fn process_alive(pid: u32) -> bool {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(handle) => {
                    let mut code: u32 = 0;
                    let ok = GetExitCodeProcess(handle, &mut code).is_ok();
                    let _ = CloseHandle(handle);
                    ok && code == 259 // STILL_ACTIVE
                }
                Err(_) => false,
            }
        }
    }

    fn monitor_signature(monitors: &[MonitorInfo]) -> String {
        let mut parts: Vec<String> = monitors
            .iter()
            .map(|m| {
                format!(
                    "{}:{}x{}@{},{}:{:.2}:{}",
                    m.id, m.width, m.height, m.x, m.y, m.scale_factor, m.refresh_hz
                )
            })
            .collect();
        parts.sort();
        parts.join("|")
    }

    fn create_output(
        renderer: &mut Renderer,
        lib: &Library,
        settings: &Settings,
        monitor: &MonitorInfo,
        window: WallpaperWindow,
    ) -> Result<MonitorOutput, String> {
        let wanted = settings.wallpaper_for(&monitor.id).to_string();
        let (loaded, params) = lib.load_for_display(&wanted, settings.overrides.get(&wanted))?;

        let handle = NonZeroIsize::new(window.hwnd).ok_or_else(|| "invalid window handle".to_string())?;
        let mut win32 = Win32WindowHandle::new(handle);
        win32.hinstance = NonZeroIsize::new(unsafe {
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .map(|m| m.0 as isize)
                .unwrap_or(0)
        });
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
            raw_window_handle: RawWindowHandle::Win32(win32),
        };
        // Safety: the HWND belongs to the attached window that lives in this
        // same MonitorOutput and is only destroyed after the surface is dropped.
        let surface: wgpu::Surface<'static> = unsafe { renderer.gpu.instance.create_surface_unsafe(target) }
            .map_err(|e| format!("monitor {}: cannot create surface: {e}", monitor.id))?;
        let caps = surface.get_capabilities(&renderer.gpu.adapter);
        if caps.formats.is_empty() {
            return Err(format!("monitor {}: surface has no usable formats", monitor.id));
        }
        let width = window.width.max(1);
        let height = window.height.max(1);
        let mut config = surface
            .get_default_config(&renderer.gpu.adapter, width, height)
            .ok_or_else(|| format!("monitor {}: no default surface configuration", monitor.id))?;
        if let Some(srgb) = caps.formats.iter().copied().find(|f| f.is_srgb()) {
            config.format = srgb;
        }
        config.desired_maximum_frame_latency = 2;
        surface.configure(&renderer.gpu.device, &config);

        let instance = WallpaperInstance::new(renderer, loaded.doc.clone(), &params, &loaded.assets)
            .map_err(|e| format!("monitor {}: wallpaper `{}` failed: {e}", monitor.id, loaded.doc.id))?;
        let viewport = Viewport::new(renderer, width, height, settings.profile.render_scale());
        Ok(MonitorOutput {
            monitor: monitor.clone(),
            window,
            surface,
            config,
            viewport,
            wallpaper_id: loaded.doc.id.clone(),
            wallpaper_name: loaded.doc.name.clone(),
            instance,
            adaptive: AdaptiveState::new(settings.profile),
            last_render: None,
            fps: 0.0,
            paused: String::new(),
        })
    }

    fn build_outputs(
        renderer: &mut Renderer,
        lib: &Library,
        settings: &Settings,
        monitors: &[MonitorInfo],
        errors: &mut Vec<String>,
    ) -> Vec<MonitorOutput> {
        let mut outputs = Vec::new();
        for monitor in monitors {
            let window = match sonora_desktop::create_attached_window(monitor) {
                Ok(w) => w,
                Err(e) => {
                    errors.push(format!("monitor {}: cannot attach desktop window: {e}", monitor.id));
                    continue;
                }
            };
            match create_output(renderer, lib, settings, monitor, window.clone()) {
                Ok(output) => {
                    log_line(
                        lib.dir(),
                        &format!(
                            "monitor {} attached ({}) {}x{} @{}Hz wallpaper={} raised={}",
                            output.monitor.id,
                            output.window.monitor_id,
                            output.config.width,
                            output.config.height,
                            output.monitor.refresh_hz,
                            output.wallpaper_id,
                            output.window.raised
                        ),
                    );
                    outputs.push(output);
                }
                Err(e) => {
                    close_window(window.hwnd);
                    errors.push(e);
                }
            }
        }
        outputs
    }

    fn dispose_outputs(outputs: &mut Vec<MonitorOutput>) {
        // Drop surfaces before their windows so no swapchain outlives its HWND.
        for output in outputs.drain(..) {
            let hwnd = output.window.hwnd;
            drop(output);
            close_window(hwnd);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_settings(
        renderer: &mut Renderer,
        audio: &AudioEngine,
        lib: &Library,
        current: &mut Settings,
        next: Settings,
        outputs: &mut [MonitorOutput],
    ) {
        let next = next.normalized();
        let audio_changed = next.audio != current.audio;
        let profile_changed = next.profile != current.profile;
        let overrides_changed = next.overrides != current.overrides;
        let assignment_changed =
            next.active_wallpaper != current.active_wallpaper || next.assignments != current.assignments;
        let autostart_changed = next.launch_at_startup != current.launch_at_startup;
        *current = next;

        if audio_changed {
            audio.update_settings(current.audio.clone());
            log_line(lib.dir(), &format!("audio settings updated: {:?}", current.audio));
        }
        if profile_changed {
            renderer.particle_scale = current.profile.particle_scale();
            for output in outputs.iter_mut() {
                output.adaptive.set_profile(current.profile);
            }
            log_line(lib.dir(), &format!("performance profile: {}", current.profile.label()));
        }
        if autostart_changed {
            if let Err(e) = sonora_desktop::set_autostart(current.launch_at_startup) {
                log_line(lib.dir(), &format!("autostart update failed: {e}"));
            }
        }
        if !assignment_changed && !overrides_changed {
            return;
        }
        for output in outputs.iter_mut() {
            let wanted = current.wallpaper_for(&output.monitor.id).to_string();
            let overrides: Option<&ParamMap> = current.overrides.get(&wanted);
            if wanted != output.wallpaper_id {
                match lib.load_for_display(&wanted, overrides) {
                    Ok((loaded, params)) => {
                        match WallpaperInstance::new(renderer, loaded.doc.clone(), &params, &loaded.assets) {
                            Ok(instance) => {
                                log_line(
                                    lib.dir(),
                                    &format!("monitor {}: wallpaper -> {}", output.monitor.id, loaded.doc.id),
                                );
                                output.instance = instance;
                                output.wallpaper_id = loaded.doc.id.clone();
                                output.wallpaper_name = loaded.doc.name.clone();
                                output.adaptive.reset_load(current.profile);
                                output.last_render = None;
                                output.fps = 0.0;
                            }
                            Err(e) => {
                                log_line(lib.dir(), &format!("monitor {}: cannot build `{}`: {e}", output.monitor.id, wanted));
                            }
                        }
                    }
                    Err(e) => log_line(lib.dir(), &format!("monitor {}: cannot load `{wanted}`: {e}", output.monitor.id)),
                }
            } else if overrides_changed {
                output.instance.update_params(overrides.unwrap_or(&ParamMap::new()));
                output.adaptive.reset_load(current.profile);
            }
        }
    }

    fn worker_status(
        renderer: &Renderer,
        settings: &Settings,
        audio: &AudioEngine,
        outputs: &[MonitorOutput],
        error: Option<String>,
    ) -> WorkerStatus {
        WorkerStatus {
            pid: process::id(),
            updated_at_ms: sonora_now_ms(),
            running: true,
            gpu: format!("{} · {}", renderer.gpu.info.name, renderer.gpu.info.backend),
            profile: settings.profile.label().to_string(),
            audio_summary: audio.status().summary(),
            error,
            monitors: outputs
                .iter()
                .map(|o| MonitorStatus {
                    monitor: o.monitor.id.clone(),
                    name: o.monitor.name.clone(),
                    wallpaper: o.wallpaper_id.clone(),
                    wallpaper_name: o.wallpaper_name.clone(),
                    fps: (o.fps * 10.0).round() / 10.0,
                    width: o.config.width,
                    height: o.config.height,
                    paused: o.paused.clone(),
                })
                .collect(),
        }
    }

    pub fn run(options: WorkerOptions) -> i32 {
        let dir: PathBuf = options.data_dir.clone().unwrap_or_else(crate::library::default_data_dir);
        let lib = match Library::new(&dir) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("Sonora worker: {e}");
                return 1;
            }
        };
        let _ = fs::remove_file(lib.stop_path());
        let _ = lib.ensure_settings_file();
        log_line(&dir, &format!("worker starting (pid {}, parent {:?})", process::id(), options.parent_pid));
        sonora_desktop::init_process_dpi();

        let mut settings = lib.load_settings();
        let mut settings_stamp = lib.settings_stamp();

        let mut renderer = match Renderer::new_desktop() {
            Ok(r) => r,
            Err(e) => {
                let msg = format!("GPU initialisation failed: {e}");
                log_line(&dir, &msg);
                // Best-effort status so the Studio can show the reason.
                let status = WorkerStatus {
                    pid: process::id(),
                    updated_at_ms: sonora_now_ms(),
                    running: true,
                    error: Some(msg.clone()),
                    ..WorkerStatus::default()
                };
                let _ = write_status(&lib.status_path(), &status);
                return 2;
            }
        };
        renderer.particle_scale = settings.profile.particle_scale();
        log_line(
            &dir,
            &format!(
                "GPU: {} ({}, driver {})",
                renderer.gpu.info.name, renderer.gpu.info.backend, renderer.gpu.info.driver
            ),
        );

        let audio = AudioEngine::spawn(settings.audio.clone());
        let mut monitors: Vec<MonitorInfo> = sonora_desktop::enumerate_monitors();
        let _ = sonora_desktop::set_autostart(settings.launch_at_startup);
        let mut errors: Vec<String> = Vec::new();
        let mut outputs = build_outputs(&mut renderer, &lib, &settings, &monitors, &mut errors);
        for e in errors.drain(..) {
            log_line(&dir, &e);
        }
        let mut last_error: Option<String> = None;

        let mut env: EnvironmentState = sonora_desktop::probe_environment();
        let mut last_env = Instant::now();
        let mut last_scan = Instant::now();
        let mut last_status = Instant::now() - STATUS_INTERVAL;
        let start = Instant::now();
        let mut last_time = start;
        let mut exit_code = 0;

        loop {
            if lib.stop_path().is_file() {
                log_line(&dir, "stop requested");
                break;
            }
            if let Some(pid) = options.parent_pid {
                if !process_alive(pid) {
                    log_line(&dir, &format!("parent process {pid} exited; worker stopping"));
                    exit_code = 3;
                    break;
                }
            }
            pump_messages();

            let now = Instant::now();
            if now.duration_since(last_env) >= ENV_POLL {
                last_env = now;
                env = sonora_desktop::probe_environment();

                let stamp = lib.settings_stamp();
                if stamp.is_some() && stamp != settings_stamp {
                    settings_stamp = stamp;
                    let next = lib.load_settings();
                    apply_settings(&mut renderer, &audio, &lib, &mut settings, next, &mut outputs);
                }
            }

            if now.duration_since(last_scan) >= MONITOR_SCAN {
                last_scan = now;
                let fresh = sonora_desktop::enumerate_monitors();
                let detached = outputs
                    .iter()
                    .any(|o| !sonora_desktop::window_is_attached(&o.window));
                if monitor_signature(&fresh) != monitor_signature(&monitors)
                    || detached
                    || outputs.len() != fresh.len()
                {
                    log_line(
                        &dir,
                        &format!(
                            "display layout changed (monitors {}, attached {}, detached={detached}); rebuilding",
                            fresh.len(),
                            outputs.len()
                        ),
                    );
                    dispose_outputs(&mut outputs);
                    monitors = fresh;
                    errors.clear();
                    outputs = build_outputs(&mut renderer, &lib, &settings, &monitors, &mut errors);
                    for e in errors.drain(..) {
                        log_line(&dir, &e);
                    }
                }
            }

            let time = start.elapsed().as_secs_f32();
            let wall_dt = now.duration_since(last_time).as_secs_f32().clamp(0.0, 0.1).max(0.0001);
            last_time = now;
            let frame = audio.frame();
            let fps_target = target_fps(&settings, &env);
            let interval = Duration::from_secs_f32(1.0 / fps_target);
            let mut any_active = false;

            for output in outputs.iter_mut() {
                let reason = pause_reason(&settings, &output.monitor.id, &env);
                output.paused = reason.unwrap_or("").to_string();
                if reason.is_some() {
                    output.adaptive.reset_load(settings.profile);
                    output.last_render = None;
                    output.fps = 0.0;
                    continue;
                }
                any_active = true;
                if let Some(last) = output.last_render {
                    if last.elapsed() < interval {
                        continue;
                    }
                }

                let frame_start = Instant::now();
                let width = output.config.width.max(1);
                let height = output.config.height.max(1);
                output.viewport.resize(&renderer, width, height, output.adaptive.scale);
                if let Err(e) = output.viewport.render(
                    &renderer,
                    &mut output.instance,
                    &frame,
                    time,
                    wall_dt,
                    time,
                ) {
                    output.paused = "error".into();
                    output.fps = 0.0;
                    last_error = Some(format!("{}: render failed: {e}", output.monitor.id));
                    continue;
                }

                match output.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(st)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(st) => {
                        let view = st.texture.create_view(&wgpu::TextureViewDescriptor::default());
                        match output.viewport.blit(&mut renderer, &view, output.config.format) {
                            Ok(()) => {
                                renderer.gpu.queue.present(st);
                            }
                            Err(e) => {
                                last_error = Some(format!("{}: present failed: {e}", output.monitor.id));
                                continue;
                            }
                        }
                    }
                    wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                        output.surface.configure(&renderer.gpu.device, &output.config);
                        output.last_render = None;
                        continue;
                    }
                    wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                        continue;
                    }
                    wgpu::CurrentSurfaceTexture::Validation => {
                        last_error = Some(format!("{}: surface validation error", output.monitor.id));
                        continue;
                    }
                }

                let render_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
                let presented = Instant::now();
                if let Some(last) = output.last_render {
                    let inst_fps = 1.0 / presented.duration_since(last).as_secs_f32().max(0.0001);
                    output.fps = if output.fps <= 0.0 {
                        inst_fps
                    } else {
                        output.fps * 0.9 + inst_fps * 0.1
                    };
                }
                output.last_render = Some(presented);
                output.adaptive.scale = adapt_scale(&settings, &env, &mut output.adaptive, render_ms);
            }

            let now = Instant::now();
            if now.duration_since(last_status) >= STATUS_INTERVAL {
                last_status = now;
                let status = worker_status(&renderer, &settings, &audio, &outputs, last_error.clone());
                if let Err(e) = write_status(&lib.status_path(), &status) {
                    log_line(&dir, &format!("status write failed: {e}"));
                }
            }

            if any_active {
                thread::sleep(Duration::from_millis(2));
            } else {
                thread::sleep(Duration::from_millis(40));
            }
        }

        audio.stop();
        clear_status(&lib.status_path());
        dispose_outputs(&mut outputs);
        let _ = fs::remove_file(lib.stop_path());
        log_line(&dir, &format!("worker exited with code {exit_code}"));
        exit_code
    }
}

#[cfg(windows)]
use win::run as windows_impl;

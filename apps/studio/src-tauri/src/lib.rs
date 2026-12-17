//! Sonora Studio backend: Tauri commands for the library, live preview
//! renderer, audio engine, settings, worker supervision and system tray.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, State};

use sonora_audio::{AudioEngine, AudioStatus};
use sonora_core::{
    doc_has_audio_reactivity, validate_document, validate_issues, validate_shader, AudioFrame,
    AudioSettings, GraphOutput, Settings, WallpaperDoc, WallpaperSummary, WorkerStatus,
};
use sonora_desktop::MonitorInfo;
use sonora_render::{
    encode_jpeg, render_thumbnail, Renderer, Viewport, WallpaperInstance,
};
use sonora_runtime::{clear_status, is_fresh, log_line, read_status, sonora_now_ms, Library};
use sonora_wallpapers::starter_template;

const PREVIEW_QUALITY: u8 = 82;
const THUMB_WIDTH: u32 = 640;
const THUMB_HEIGHT: u32 = 360;
const WORKER_FRESH_MS: u64 = 3_000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn data_url(jpeg: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg))
}

// ---------------------------------------------------------------------------
// Preview engine
// ---------------------------------------------------------------------------

struct PreviewState {
    renderer: Option<Renderer>,
    init_error: Option<String>,
    viewport: Option<Viewport>,
    instance: Option<WallpaperInstance>,
    doc_hash: u64,
    width: u32,
    height: u32,
    last_time: f32,
}

impl PreviewState {
    fn new() -> Self {
        Self {
            renderer: None,
            init_error: None,
            viewport: None,
            instance: None,
            doc_hash: 0,
            width: 0,
            height: 0,
            last_time: 0.0,
        }
    }

    fn ensure_renderer(&mut self) -> Result<(), String> {
        if self.renderer.is_some() {
            return Ok(());
        }
        if let Some(err) = &self.init_error {
            return Err(err.clone());
        }
        match Renderer::new_headless() {
            Ok(renderer) => {
                self.renderer = Some(renderer);
                Ok(())
            }
            Err(e) => {
                let msg = format!("Preview GPU unavailable: {e}");
                self.init_error = Some(msg.clone());
                Err(msg)
            }
        }
    }

    fn set_doc(&mut self, doc: WallpaperDoc, assets: BTreeMap<String, Vec<u8>>) -> Result<(), String> {
        validate_document(&doc).map_err(|e| e.to_string())?;
        let mut hash_bytes = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        for (name, bytes) in &assets {
            hash_bytes.extend_from_slice(name.as_bytes());
            hash_bytes.extend_from_slice(bytes);
        }
        let hash = fnv1a64(&hash_bytes);
        if hash == self.doc_hash && self.instance.is_some() {
            return Ok(());
        }
        self.ensure_renderer()?;
        let renderer = self.renderer.as_mut().ok_or("preview renderer unavailable")?;
        let params = doc.default_params();
        let instance = WallpaperInstance::new(renderer, doc.clone(), &params, &assets)
            .map_err(|e| format!("cannot build preview: {e}"))?;
        self.instance = Some(instance);
        self.doc_hash = hash;
        Ok(())
    }

    fn frame(
        &mut self,
        time: f32,
        audio: &AudioFrame,
        width: u32,
        height: u32,
    ) -> Result<PreviewFrame, String> {
        self.ensure_renderer()?;
        let width = width.clamp(320, 1920);
        let height = height.clamp(180, 1080);
        let renderer = self.renderer.as_mut().ok_or("preview renderer unavailable")?;
        let instance = self.instance.as_mut().ok_or("no wallpaper loaded in preview")?;
        if self.viewport.is_none() || self.width != width || self.height != height {
            self.viewport = Some(Viewport::new(renderer, width, height, 1.0));
            self.width = width;
            self.height = height;
        }
        let dt = if self.last_time > 0.0 && time > self.last_time {
            (time - self.last_time).clamp(0.001, 0.1)
        } else {
            1.0 / 60.0
        };
        self.last_time = time;
        let viewport = self.viewport.as_mut().ok_or("preview viewport unavailable")?;
        viewport
            .render(renderer, instance, audio, time, dt, time)
            .map_err(|e| format!("preview render failed: {e}"))?;
        let readback = viewport
            .read_rgba(renderer)
            .map_err(|e| format!("preview readback failed: {e}"))?;
        let jpeg = encode_jpeg(&readback, PREVIEW_QUALITY).map_err(|e| e.to_string())?;
        let eval = instance.eval();
        Ok(PreviewFrame {
            jpeg: data_url(&jpeg),
            slots: eval.slots.clone(),
            node_values: eval.node_values.clone(),
            audio: audio.clone(),
            width,
            height,
        })
    }
}

fn render_thumb_bytes(
    renderer: &mut Renderer,
    doc: &WallpaperDoc,
    assets: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let params = doc.default_params();
    let audio = AudioFrame::demo_at(0.05);
    let readback = render_thumbnail(renderer, doc, &params, assets, THUMB_WIDTH, THUMB_HEIGHT, &audio, 0.05)
        .map_err(|e| e.to_string())?;
    encode_jpeg(&readback, PREVIEW_QUALITY).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------

struct AppState {
    lib: Library,
    data_dir: PathBuf,
    preview: Arc<Mutex<PreviewState>>,
    audio: AudioEngine,
    worker: Mutex<Option<Child>>,
    settings: Mutex<Settings>,
}

#[derive(Serialize)]
struct WorkerInfo {
    running: bool,
    fresh: bool,
    status: Option<WorkerStatus>,
    log_tail: Vec<String>,
}

#[derive(Serialize)]
struct Bootstrap {
    version: String,
    data_dir: String,
    wallpapers: Vec<WallpaperSummary>,
    settings: Settings,
    monitors: Vec<MonitorInfo>,
    audio_status: AudioStatus,
    autostart_enabled: bool,
    worker: WorkerInfo,
}

#[derive(Serialize)]
struct LoadedDoc {
    doc: WallpaperDoc,
    builtin: bool,
    thumbnail: Option<String>,
    /// Referenced image assets, keyed by relative asset name, base64 encoded.
    assets: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct PreviewFrame {
    jpeg: String,
    slots: BTreeMap<String, f32>,
    node_values: BTreeMap<String, f32>,
    audio: AudioFrame,
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct ValidationInfo {
    issues: Vec<String>,
    reactive: bool,
    outputs: Vec<GraphOutput>,
}

fn spawn_worker(state: &AppState) -> Result<(), String> {
    let mut guard = lock(&state.worker);
    if let Some(child) = guard.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return Ok(());
        }
    }
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate Sonora executable: {e}"))?;
    let mut cmd = Command::new(exe);
    cmd.arg("--worker")
        .arg("--parent")
        .arg(std::process::id().to_string())
        .arg("--data-dir")
        .arg(&state.data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let child = cmd.spawn().map_err(|e| format!("cannot start wallpaper worker: {e}"))?;
    log_line(&state.data_dir, &format!("studio started worker pid {}", child.id()));
    *guard = Some(child);
    Ok(())
}

fn stop_worker(state: &AppState) -> Result<(), String> {
    let _ = fs::write(state.lib.stop_path(), b"stop");
    let deadline = Instant::now() + Duration::from_millis(2500);
    let mut guard = lock(&state.worker);
    if let Some(child) = guard.as_mut() {
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(40)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
    }
    *guard = None;
    let _ = fs::remove_file(state.lib.stop_path());
    clear_status(&state.lib.status_path());
    Ok(())
}

fn worker_info(state: &AppState) -> WorkerInfo {
    let mut guard = lock(&state.worker);
    let mut running = false;
    if let Some(child) = guard.as_mut() {
        match child.try_wait() {
            Ok(Some(_)) => {
                *guard = None;
            }
            Ok(None) => running = true,
            Err(_) => running = false,
        }
    }
    let status = read_status(&state.lib.status_path());
    let fresh = running
        && status
            .as_ref()
            .map(|s| is_fresh(s, sonora_now_ms(), WORKER_FRESH_MS))
            .unwrap_or(false);
    let log_tail = fs::read_to_string(state.lib.worker_log_path())
        .map(|text| {
            let lines: Vec<&str> = text.lines().collect();
            let start = lines.len().saturating_sub(40);
            lines[start..].iter().map(|s| s.to_string()).collect()
        })
        .unwrap_or_default();
    WorkerInfo {
        running,
        fresh,
        status,
        log_tail,
    }
}

fn ensure_thumbnails(state: &AppState, ids: &[String]) {
    let mut guard = lock(&state.preview);
    if guard.ensure_renderer().is_err() {
        return;
    }
    for id in ids {
        if state.lib.load_thumbnail(id).is_some() {
            continue;
        }
        let Ok(loaded) = state.lib.load(id) else { continue };
        let Some(renderer) = guard.renderer.as_mut() else { break };
        match render_thumb_bytes(renderer, &loaded.doc, &loaded.assets) {
            Ok(jpeg) => {
                if let Err(e) = state.lib.save_thumbnail(id, &jpeg) {
                    log_line(&state.data_dir, &format!("thumbnail save failed for {id}: {e}"));
                }
            }
            Err(e) => log_line(&state.data_dir, &format!("thumbnail render failed for {id}: {e}")),
        }
    }
}

fn thumbnail_for(state: &AppState, id: &str) -> Option<String> {
    if let Some(bytes) = state.lib.load_thumbnail(id) {
        return Some(data_url(&bytes));
    }
    if state.lib.exists(id) {
        ensure_thumbnails(state, &[id.to_string()]);
        if let Some(bytes) = state.lib.load_thumbnail(id) {
            return Some(data_url(&bytes));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Commands: bootstrap, library
// ---------------------------------------------------------------------------

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> Bootstrap {
    let _ = state.lib.ensure_settings_file();
    let listed = state.lib.list();
    let ids: Vec<String> = listed.iter().map(|s| s.id.clone()).collect();
    ensure_thumbnails(&state, &ids);
    let settings = lock(&state.settings).clone();
    Bootstrap {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: state.data_dir.display().to_string(),
        wallpapers: state.lib.list(),
        settings,
        monitors: sonora_desktop::enumerate_monitors(),
        audio_status: state.audio.status(),
        autostart_enabled: sonora_desktop::autostart_enabled(),
        worker: worker_info(&state),
    }
}

#[tauri::command]
fn list_wallpapers(state: State<'_, AppState>) -> Vec<WallpaperSummary> {
    state.lib.list()
}

#[tauri::command]
fn load_wallpaper(state: State<'_, AppState>, id: String) -> Result<LoadedDoc, String> {
    let loaded = state.lib.load(&id)?;
    let thumbnail = thumbnail_for(&state, &id);
    let assets = loaded
        .assets
        .into_iter()
        .map(|(name, bytes)| (name, STANDARD.encode(bytes)))
        .collect();
    Ok(LoadedDoc {
        doc: loaded.doc,
        builtin: loaded.builtin,
        thumbnail,
        assets,
    })
}

#[tauri::command]
fn thumbnail(state: State<'_, AppState>, id: String) -> Option<String> {
    thumbnail_for(&state, &id)
}

#[tauri::command]
fn refresh_thumbnail(state: State<'_, AppState>, id: String) -> Result<Option<String>, String> {
    let loaded = state.lib.load(&id)?;
    let mut guard = lock(&state.preview);
    guard.ensure_renderer()?;
    let renderer = guard.renderer.as_mut().ok_or("preview renderer unavailable")?;
    let jpeg = render_thumb_bytes(renderer, &loaded.doc, &loaded.assets)?;
    state.lib.save_thumbnail(&id, &jpeg)?;
    Ok(Some(data_url(&jpeg)))
}

fn decode_assets(assets: &BTreeMap<String, String>) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    for (name, encoded) in assets {
        let bytes = STANDARD
            .decode(encoded.as_bytes())
            .map_err(|e| format!("asset `{name}` is not valid base64: {e}"))?;
        out.insert(name.clone(), bytes);
    }
    Ok(out)
}

#[tauri::command]
fn save_wallpaper(
    state: State<'_, AppState>,
    doc: WallpaperDoc,
    assets: BTreeMap<String, String>,
) -> Result<(), String> {
    let decoded = decode_assets(&assets)?;
    state.lib.save_user_doc(&doc, &decoded)
}

#[tauri::command]
fn new_wallpaper(state: State<'_, AppState>, name: String) -> Result<WallpaperDoc, String> {
    let mut doc = starter_template();
    let trimmed = name.trim();
    let display = if trimmed.is_empty() { "Untitled Wallpaper" } else { trimmed };
    doc.id = state.lib.unique_id(display);
    doc.name = display.chars().take(60).collect();
    doc.author = "You".into();
    doc.tags = vec!["custom".into()];
    state.lib.save_user_doc(&doc, &BTreeMap::new())?;
    Ok(doc)
}

#[tauri::command]
fn duplicate_wallpaper(state: State<'_, AppState>, id: String) -> Result<WallpaperDoc, String> {
    let loaded = state.lib.load(&id)?;
    let mut doc = loaded.doc;
    doc.id = state.lib.unique_id(&format!("{}-remix", doc.id));
    doc.name = format!("{} Remix", doc.name).chars().take(60).collect();
    doc.author = "You".into();
    state.lib.save_user_doc(&doc, &loaded.assets)?;
    Ok(doc)
}

#[tauri::command]
fn delete_wallpaper(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.lib.delete_user_doc(&id)?;
    let mut settings = lock(&state.settings);
    let mut changed = false;
    if settings.active_wallpaper == id {
        settings.active_wallpaper = sonora_core::settings::DEFAULT_WALLPAPER_ID.to_string();
        changed = true;
    }
    let before = settings.assignments.len();
    settings.assignments.retain(|_, v| v != &id);
    if settings.assignments.len() != before {
        changed = true;
    }
    settings.overrides.remove(&id);
    if changed {
        state.lib.save_settings(&settings)?;
    }
    Ok(())
}

#[tauri::command]
fn rename_wallpaper(state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    state.lib.rename_user_doc(&id, &name)
}

#[tauri::command]
fn import_package(state: State<'_, AppState>, bytes: String) -> Result<WallpaperDoc, String> {
    let data = STANDARD
        .decode(bytes.as_bytes())
        .map_err(|e| format!("package is not valid base64: {e}"))?;
    let doc = state.lib.import_package(&data)?;
    ensure_thumbnails(&state, &[doc.id.clone()]);
    Ok(doc)
}

#[tauri::command]
fn export_package(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let bytes = state.lib.export_package(&id)?;
    let loaded = state.lib.load(&id)?;
    let exports = state.data_dir.join("exports");
    fs::create_dir_all(&exports).map_err(|e| format!("cannot create exports folder: {e}"))?;
    let file = exports.join(format!("{}-{}.sonora", loaded.doc.id, loaded.doc.version));
    fs::write(&file, &bytes).map_err(|e| format!("cannot write package: {e}"))?;
    Ok(file.display().to_string())
}

#[tauri::command]
fn apply_wallpaper(state: State<'_, AppState>, id: String) -> Result<Settings, String> {
    let mut settings = lock(&state.settings);
    settings.set_active_everywhere(&id);
    state.lib.save_settings(&settings)?;
    let snapshot = settings.clone();
    drop(settings);
    spawn_worker(&state)?;
    Ok(snapshot)
}

#[tauri::command]
fn assign_monitor(
    state: State<'_, AppState>,
    monitor: String,
    wallpaper: String,
) -> Result<Settings, String> {
    let mut settings = lock(&state.settings);
    if wallpaper.is_empty() {
        settings.assignments.remove(&monitor);
    } else {
        settings.assignments.insert(monitor, wallpaper);
    }
    state.lib.save_settings(&settings)?;
    let snapshot = settings.clone();
    drop(settings);
    spawn_worker(&state)?;
    Ok(snapshot)
}

// ---------------------------------------------------------------------------
// Commands: settings, audio, worker
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    lock(&state.settings).clone()
}

#[tauri::command]
fn update_settings(state: State<'_, AppState>, settings: Settings) -> Result<Settings, String> {
    let next = settings.normalized();
    let mut current = lock(&state.settings);
    let autostart_changed = next.launch_at_startup != current.launch_at_startup;
    let audio_changed = next.audio != current.audio;
    state.lib.save_settings(&next)?;
    *current = next.clone();
    drop(current);
    if audio_changed {
        state.audio.update_settings(next.audio.clone());
    }
    if autostart_changed {
        sonora_desktop::set_autostart(next.launch_at_startup)
            .map_err(|e| format!("cannot update startup setting: {e}"))?;
    }
    let _ = spawn_worker(&state);
    Ok(next)
}

#[tauri::command]
fn set_audio_settings(state: State<'_, AppState>, audio: AudioSettings) -> Result<Settings, String> {
    let mut settings = lock(&state.settings);
    settings.audio = audio.normalized();
    state.lib.save_settings(&settings)?;
    let snapshot = settings.clone();
    drop(settings);
    state.audio.update_settings(snapshot.audio.clone());
    Ok(snapshot)
}

#[tauri::command]
fn get_monitors() -> Vec<MonitorInfo> {
    sonora_desktop::enumerate_monitors()
}

#[tauri::command]
fn audio_status(state: State<'_, AppState>) -> AudioStatus {
    state.audio.status()
}

#[tauri::command]
fn audio_frame(state: State<'_, AppState>) -> AudioFrame {
    state.audio.frame()
}

#[tauri::command]
fn worker_status(state: State<'_, AppState>) -> WorkerInfo {
    worker_info(&state)
}

#[tauri::command]
fn worker_start(state: State<'_, AppState>) -> Result<WorkerInfo, String> {
    spawn_worker(&state)?;
    Ok(worker_info(&state))
}

#[tauri::command]
fn worker_stop(state: State<'_, AppState>) -> Result<WorkerInfo, String> {
    stop_worker(&state)?;
    Ok(worker_info(&state))
}

// ---------------------------------------------------------------------------
// Commands: preview, validation, utilities
// ---------------------------------------------------------------------------

#[tauri::command]
async fn preview_set_doc(
    state: State<'_, AppState>,
    doc: WallpaperDoc,
    assets: BTreeMap<String, String>,
) -> Result<(), String> {
    let preview = Arc::clone(&state.preview);
    tauri::async_runtime::spawn_blocking(move || {
        let decoded = decode_assets(&assets)?;
        let mut guard = lock(&preview);
        guard.set_doc(doc, decoded)
    })
    .await
    .map_err(|e| format!("preview task failed: {e}"))?
}

#[tauri::command]
async fn preview_frame(
    state: State<'_, AppState>,
    time: f32,
    signal: String,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<PreviewFrame, String> {
    let preview = Arc::clone(&state.preview);
    let live = state.audio.frame();
    let width = width.unwrap_or(960);
    let height = height.unwrap_or(540);
    tauri::async_runtime::spawn_blocking(move || {
        let audio = match signal.as_str() {
            "demo" => AudioFrame::demo_at(time.max(0.0)),
            "silent" => AudioFrame::silent(),
            _ => live,
        };
        let mut guard = lock(&preview);
        guard.frame(time, &audio, width, height)
    })
    .await
    .map_err(|e| format!("preview task failed: {e}"))?
}

#[tauri::command]
fn validate_doc(doc: WallpaperDoc) -> ValidationInfo {
    ValidationInfo {
        issues: validate_issues(&doc),
        reactive: doc_has_audio_reactivity(&doc),
        outputs: doc.graph.outputs.clone(),
    }
}

#[tauri::command]
fn validate_shader_source(source: String) -> Result<(), String> {
    validate_shader(&source)
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    let target = if p.exists() {
        path.clone()
    } else {
        p.parent().map(|x| x.display().to_string()).unwrap_or(path.clone())
    };
    #[cfg(windows)]
    {
        let mut cmd = Command::new("explorer");
        if p.is_file() {
            cmd.arg(format!("/select,{target}"));
        } else {
            cmd.arg(&target);
        }
        cmd.spawn().map_err(|e| format!("cannot open Explorer: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Err("Explorer integration is Windows-only.".into())
    }
}

#[tauri::command]
fn open_data_dir(state: State<'_, AppState>) -> Result<(), String> {
    reveal_path(state.data_dir.display().to_string())
}

// ---------------------------------------------------------------------------
// Tray + app entry
// ---------------------------------------------------------------------------

fn toggle_pause(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut settings = lock(&state.settings);
    settings.paused = !settings.paused;
    let _ = state.lib.save_settings(&settings);
    let paused = settings.paused;
    drop(settings);
    if !paused {
        let _ = spawn_worker(&state);
    }
}

fn next_wallpaper(app: &AppHandle) {
    let state = app.state::<AppState>();
    let listed = state.lib.list();
    if listed.is_empty() {
        return;
    }
    let mut settings = lock(&state.settings);
    let current = settings.active_wallpaper.clone();
    let index = listed.iter().position(|w| w.id == current).unwrap_or(0);
    let next = listed[(index + 1) % listed.len()].id.clone();
    settings.set_active_everywhere(&next);
    let _ = state.lib.save_settings(&settings);
    drop(settings);
    let _ = spawn_worker(&state);
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Sonora Studio", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle_pause", "Pause / resume wallpaper", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Next wallpaper", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Sonora", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &toggle, &next, &quit])?;
    let mut builder = TrayIconBuilder::with_id("sonora-tray")
        .tooltip("Sonora — music-reactive wallpapers")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            "toggle_pause" => toggle_pause(app),
            "next" => next_wallpaper(app),
            "quit" => {
                let state = app.state::<AppState>();
                let _ = stop_worker(&state);
                app.exit(0);
            }
            _ => {}
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn parse_data_dir_arg() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--data-dir" {
            return args.get(i + 1).map(PathBuf::from);
        }
        i += 1;
    }
    None
}

pub fn run() {
    let data_dir = parse_data_dir_arg().unwrap_or_else(sonora_runtime::default_data_dir);
    let lib = Library::new(&data_dir).unwrap_or_else(|e| panic!("cannot open Sonora library: {e}"));
    let _ = lib.ensure_settings_file();
    let settings = lib.load_settings();
    let audio = AudioEngine::spawn(settings.audio.clone());
    let autostart_launch = std::env::args().any(|a| a == "--autostart" || a == "--minimized");

    let state = AppState {
        lib,
        data_dir,
        preview: Arc::new(Mutex::new(PreviewState::new())),
        audio,
        worker: Mutex::new(None),
        settings: Mutex::new(settings),
    };

    tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let state = app.state::<AppState>();
            let _ = spawn_worker(&state);
            let _ = build_tray(app);
            if autostart_launch {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            list_wallpapers,
            load_wallpaper,
            thumbnail,
            refresh_thumbnail,
            save_wallpaper,
            new_wallpaper,
            duplicate_wallpaper,
            delete_wallpaper,
            rename_wallpaper,
            import_package,
            export_package,
            apply_wallpaper,
            assign_monitor,
            get_settings,
            update_settings,
            set_audio_settings,
            get_monitors,
            audio_status,
            audio_frame,
            worker_status,
            worker_start,
            worker_stop,
            preview_set_doc,
            preview_frame,
            validate_doc,
            validate_shader_source,
            reveal_path,
            open_data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sonora Studio");
}

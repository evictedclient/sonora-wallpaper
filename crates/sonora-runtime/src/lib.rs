//! Wallpaper runtime and library storage.
//!
//! - `library`: built-ins, user wallpapers, `.sonora` packages, settings and
//!   thumbnails on disk.
//! - `policy`: pure pause / frame-rate / adaptive-resolution rules.
//! - `status`: the `status.json` heartbeat the worker writes.
//! - `worker`: the Windows desktop render loop (also compiled into the Studio
//!   executable behind `--worker`).

pub mod library;
pub mod policy;
pub mod status;
pub mod worker;

pub use library::{
    default_data_dir, log_line, placeholder_thumbnail, sonora_now_ms, Library, LoadedWallpaper,
};
pub use policy::{
    adapt_scale, frame_interval_secs, pause_reason, target_fps, AdaptiveState, MIN_RENDER_SCALE,
};
pub use status::{clear_status, is_fresh, read_status, write_status};
pub use worker::{run_worker, WorkerOptions};

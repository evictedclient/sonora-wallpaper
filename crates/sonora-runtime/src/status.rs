//! Worker status file: a small JSON heartbeat the Studio polls to show live
//! GPU, audio and per-monitor state.

use std::fs;
use std::path::Path;

use sonora_core::WorkerStatus;

use crate::library::sonora_now_ms;

/// Write `status.json` atomically so readers never see a half-written file.
pub fn write_status(path: &Path, status: &WorkerStatus) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create status folder: {e}"))?;
    }
    let json = serde_json::to_vec(status).map_err(|e| format!("cannot encode status: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &json).map_err(|e| format!("cannot write status: {e}"))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            let _ = fs::remove_file(&tmp);
            fs::write(path, &json).map_err(|e| format!("cannot write status: {e}"))
        }
    }
}

pub fn read_status(path: &Path) -> Option<WorkerStatus> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// True when the worker wrote the status recently and reported `running`.
pub fn is_fresh(status: &WorkerStatus, now_ms: u64, max_age_ms: u64) -> bool {
    status.running && now_ms.saturating_sub(status.updated_at_ms) <= max_age_ms
}

pub fn clear_status(path: &Path) {
    let _ = fs::remove_file(path);
}

pub fn now_ms() -> u64 {
    sonora_now_ms()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonora_core::{MonitorStatus, WorkerStatus};

    #[test]
    fn status_round_trips_and_freshness_works() {
        let dir = std::env::temp_dir().join(format!("sonora-status-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("status.json");
        let status = WorkerStatus {
            pid: 4242,
            updated_at_ms: 1_000,
            running: true,
            gpu: "Test GPU".into(),
            profile: "Quality".into(),
            audio_summary: "Speakers · 48000 Hz · 120 BPM".into(),
            error: None,
            monitors: vec![MonitorStatus {
                monitor: "DISPLAY1".into(),
                name: "Main".into(),
                wallpaper: "bass-bloom".into(),
                wallpaper_name: "Bass Bloom".into(),
                fps: 59.8,
                width: 1920,
                height: 1080,
                paused: String::new(),
            }],
        };
        write_status(&path, &status).expect("write");
        let read = read_status(&path).expect("read");
        assert_eq!(read, status);
        assert!(is_fresh(&read, 1_500, 2_000));
        assert!(!is_fresh(&read, 5_000, 2_000));
        let mut stopped = read.clone();
        stopped.running = false;
        assert!(!is_fresh(&stopped, 1_100, 2_000));
        clear_status(&path);
        assert!(read_status(&path).is_none());
        let _ = fs::remove_dir_all(dir);
    }
}

// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use sonora_runtime::WorkerOptions;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // The same executable hosts the desktop wallpaper worker. The Studio
    // starts it as `sonora-studio.exe --worker --parent <pid> --data-dir <dir>`.
    if args.iter().any(|a| a == "--worker") {
        let mut options = WorkerOptions::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--parent" => {
                    options.parent_pid = args.get(i + 1).and_then(|s| s.parse::<u32>().ok());
                    i += 1;
                }
                "--data-dir" => {
                    options.data_dir = args.get(i + 1).map(PathBuf::from);
                    i += 1;
                }
                _ => {}
            }
            i += 1;
        }
        std::process::exit(sonora_runtime::run_worker(options));
    }

    sonora_studio_lib::run();
}

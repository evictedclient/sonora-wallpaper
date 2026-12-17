import { invoke } from "@tauri-apps/api/core";
import type {
  AudioFrame,
  AudioSettings,
  AudioStatus,
  Bootstrap,
  LoadedDoc,
  MonitorInfo,
  PreviewFrame,
  PreviewSignal,
  Settings,
  ValidationInfo,
  WallpaperDoc,
  WallpaperSummary,
  WorkerInfo,
} from "./types";

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  listWallpapers: () => invoke<WallpaperSummary[]>("list_wallpapers"),
  loadWallpaper: (id: string) => invoke<LoadedDoc>("load_wallpaper", { id }),
  thumbnail: (id: string) => invoke<string | null>("thumbnail", { id }),
  refreshThumbnail: (id: string) => invoke<string | null>("refresh_thumbnail", { id }),
  saveWallpaper: (doc: WallpaperDoc, assets: Record<string, string>) =>
    invoke<void>("save_wallpaper", { doc, assets }),
  newWallpaper: (name: string) => invoke<WallpaperDoc>("new_wallpaper", { name }),
  duplicateWallpaper: (id: string) => invoke<WallpaperDoc>("duplicate_wallpaper", { id }),
  deleteWallpaper: (id: string) => invoke<void>("delete_wallpaper", { id }),
  renameWallpaper: (id: string, name: string) => invoke<void>("rename_wallpaper", { id, name }),
  importPackage: (bytes: string) => invoke<WallpaperDoc>("import_package", { bytes }),
  exportPackage: (id: string) => invoke<string>("export_package", { id }),
  applyWallpaper: (id: string) => invoke<Settings>("apply_wallpaper", { id }),
  assignMonitor: (monitor: string, wallpaper: string) =>
    invoke<Settings>("assign_monitor", { monitor, wallpaper }),
  getSettings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<Settings>("update_settings", { settings }),
  setAudioSettings: (audio: AudioSettings) => invoke<Settings>("set_audio_settings", { audio }),
  getMonitors: () => invoke<MonitorInfo[]>("get_monitors"),
  audioStatus: () => invoke<AudioStatus>("audio_status"),
  audioFrame: () => invoke<AudioFrame>("audio_frame"),
  workerStatus: () => invoke<WorkerInfo>("worker_status"),
  workerStart: () => invoke<WorkerInfo>("worker_start"),
  workerStop: () => invoke<WorkerInfo>("worker_stop"),
  previewSetDoc: (doc: WallpaperDoc, assets: Record<string, string>) =>
    invoke<void>("preview_set_doc", { doc, assets }),
  previewFrame: (time: number, signal: PreviewSignal, width = 960, height = 540) =>
    invoke<PreviewFrame>("preview_frame", { time, signal, width, height }),
  validateDoc: (doc: WallpaperDoc) => invoke<ValidationInfo>("validate_doc", { doc }),
  validateShader: (source: string) => invoke<void>("validate_shader_source", { source }),
  revealPath: (path: string) => invoke<void>("reveal_path", { path }),
  openDataDir: () => invoke<void>("open_data_dir"),
};

/** Read a browser File as base64 (without the data-URL prefix). */
export function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("Could not read the file."));
    reader.onload = () => {
      const result = String(reader.result ?? "");
      const comma = result.indexOf(",");
      resolve(comma >= 0 ? result.slice(comma + 1) : result);
    };
    reader.readAsDataURL(file);
  });
}

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
}

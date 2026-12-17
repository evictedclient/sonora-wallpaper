import type { AudioStatus, Settings, WallpaperSummary, WorkerInfo } from "../types";
import { Icon, type IconName } from "./Icons";

export type ViewName = "library" | "studio" | "audio" | "settings";

const NAV: { id: ViewName; label: string; icon: IconName }[] = [
  { id: "library", label: "Library", icon: "library" },
  { id: "studio", label: "Studio", icon: "studio" },
  { id: "audio", label: "Audio", icon: "audio" },
  { id: "settings", label: "Settings", icon: "settings" },
];

export function Sidebar({
  view,
  onNavigate,
  settings,
  wallpapers,
  worker,
  audioStatus,
}: {
  view: ViewName;
  onNavigate: (view: ViewName) => void;
  settings: Settings;
  wallpapers: WallpaperSummary[];
  worker: WorkerInfo;
  audioStatus: AudioStatus | null;
}) {
  const active = wallpapers.find((w) => w.id === settings.active_wallpaper);
  const live = worker.running && worker.fresh && worker.status;
  const paused = worker.status?.monitors.find((m) => m.paused)?.paused;
  const dotClass = !worker.running ? "" : settings.paused || paused ? "warn" : live ? "on" : "";
  const stateText = !worker.running
    ? "Wallpaper engine stopped"
    : settings.paused
      ? "Paused by you"
      : paused
        ? `Paused · ${paused}`
        : live
          ? "Rendering on desktop"
          : "Starting engine…";

  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark">
          <Icon name="logo" size={22} style={{ color: "var(--solar)" }} />
        </div>
        <div>
          <div className="brand-name">Sonora</div>
          <div className="brand-sub">Reactive wallpapers</div>
        </div>
      </div>

      <div className="nav-label">Workspace</div>
      <nav className="nav">
        {NAV.map((item) => (
          <button
            key={item.id}
            className={`nav-item ${view === item.id ? "active" : ""}`}
            onClick={() => onNavigate(item.id)}
          >
            <Icon name={item.icon} size={17} />
            {item.label}
            {item.id === "library" && <span className="nav-badge">{wallpapers.length}</span>}
          </button>
        ))}
      </nav>

      <div className="sidebar-spacer" />

      <div className="now-playing">
        <div className="np-label">
          <span className={`np-dot ${dotClass}`} />
          On your desktop
        </div>
        <div className="np-name">{active?.name ?? "No wallpaper"}</div>
        <div className="np-meta">{stateText}</div>
        {audioStatus && (
          <div className="np-meta" style={{ marginTop: 6, color: "var(--faint)" }}>
            {audioStatus.source === "demo" ? "Demo signal" : audioStatus.active ? audioStatus.device_name ?? "System audio" : "Waiting for audio"}
          </div>
        )}
      </div>

      <button className="worker-chip" onClick={() => onNavigate("settings")} title="Open engine settings">
        <span className={`dot ${dotClass}`} />
        <span style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {worker.status?.gpu ? worker.status.gpu.split(" · ")[0] : "Sonora engine"}
        </span>
        <Icon name="chevronRight" size={13} />
      </button>
    </aside>
  );
}

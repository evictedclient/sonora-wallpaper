import { useState } from "react";
import { api, errorText } from "../api";
import type {
  AudioStatus,
  MonitorInfo,
  PerformanceProfile,
  Settings,
  WorkerInfo,
} from "../types";
import { Icon } from "./Icons";

interface Props {
  settings: Settings;
  monitors: MonitorInfo[];
  worker: WorkerInfo;
  audioStatus: AudioStatus | null;
  dataDir: string;
  version: string;
  autostartEnabled: boolean;
  wallpaperCount: number;
  onSettingsChange: (settings: Settings) => Promise<void>;
  onRefresh: () => Promise<void>;
  onToast: (kind: "ok" | "error" | "info", text: string) => void;
}

const PROFILES: { id: PerformanceProfile; name: string; spec: string }[] = [
  { id: "quality", name: "Quality", spec: "60 fps target\n100% render scale\nFull particles & bloom" },
  { id: "balanced", name: "Balanced", spec: "45 fps target\n90% render scale\n80% particles" },
  { id: "efficiency", name: "Efficiency", spec: "30 fps target\n75% render scale\n60% particles" },
];

function Toggle({
  title,
  desc,
  checked,
  onChange,
}: {
  title: string;
  desc: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <div className="toggle-row">
      <div>
        <div className="t-title">{title}</div>
        <div className="t-desc">{desc}</div>
      </div>
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
    </div>
  );
}

export function SettingsView({
  settings,
  monitors,
  worker,
  audioStatus,
  dataDir,
  version,
  autostartEnabled,
  wallpaperCount,
  onSettingsChange,
  onRefresh,
  onToast,
}: Props) {
  const [busy, setBusy] = useState<string | null>(null);

  const update = async (patch: Partial<Settings>, label: string) => {
    try {
      await onSettingsChange({ ...settings, ...patch });
      if (label) onToast("ok", label);
    } catch (e) {
      onToast("error", errorText(e));
    }
  };

  const run = async (key: string, fn: () => Promise<void>) => {
    if (busy) return;
    setBusy(key);
    try {
      await fn();
    } catch (e) {
      onToast("error", errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const startWorker = () =>
    run("start", async () => {
      await api.workerStart();
      await onRefresh();
      onToast("ok", "Wallpaper engine started.");
    });

  const stopWorker = () =>
    run("stop", async () => {
      await api.workerStop();
      await onRefresh();
      onToast("info", "Wallpaper engine stopped. Your desktop returns to the normal background.");
    });

  const running = worker.running;
  const fresh = worker.fresh && worker.status;
  const status = worker.status;
  const logText = worker.log_tail.length > 0 ? worker.log_tail.join("\n") : "No log lines yet.";

  return (
    <div className="view narrow">
      <div className="page-head">
        <div>
          <div className="eyebrow">Settings</div>
          <h1>Engine, performance, startup.</h1>
          <p className="sub">
            Sonora runs the wallpaper engine as a separate worker process so the Studio stays responsive. Tune how much GPU it may use and when it should pause.
          </p>
        </div>
        <button className="btn" onClick={() => void onRefresh()}>
          <Icon name="refresh" size={15} /> Refresh
        </button>
      </div>

      <div className="settings-grid">
        <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
          <div className="card">
            <div className="card-head">
              <div>
                <div className="eyebrow" style={{ marginBottom: 3 }}>
                  Performance
                </div>
                <h3>Quality profile</h3>
              </div>
              <span className="pill solar">{settings.profile}</span>
            </div>
            <div className="profile-cards">
              {PROFILES.map((p) => (
                <button
                  key={p.id}
                  className={`profile-card ${settings.profile === p.id ? "on" : ""}`}
                  onClick={() => void update({ profile: p.id }, `Profile set to ${p.name}.`)}
                >
                  <div className="pc-name">{p.name}</div>
                  <div className="pc-spec">{p.spec}</div>
                </button>
              ))}
            </div>
            <div style={{ marginTop: 12 }}>
              <Toggle
                title="Adaptive quality"
                desc="Lower the render scale automatically when a monitor cannot hold its frame budget."
                checked={settings.adaptive_quality}
                onChange={(v) => void update({ adaptive_quality: v }, v ? "Adaptive quality on." : "Adaptive quality off.")}
              />
              <Toggle
                title="Pause when a fullscreen app is active"
                desc="Games and fullscreen video get the whole GPU. Rendering resumes when you return to the desktop."
                checked={settings.pause_on_fullscreen}
                onChange={(v) => void update({ pause_on_fullscreen: v }, "")}
              />
              <Toggle
                title="Pause when the desktop is hidden"
                desc="Stops rendering while a fullscreen window or another virtual desktop covers the wallpaper."
                checked={settings.pause_when_hidden}
                onChange={(v) => void update({ pause_when_hidden: v }, "")}
              />
              <Toggle
                title="Pause on battery"
                desc="Saves power on laptops by pausing the engine while unplugged."
                checked={settings.pause_on_battery}
                onChange={(v) => void update({ pause_on_battery: v }, "")}
              />
              <Toggle
                title="Launch at startup"
                desc="Starts Sonora minimised to the tray when you sign in to Windows."
                checked={settings.launch_at_startup}
                onChange={(v) => void update({ launch_at_startup: v }, v ? "Sonora will start with Windows." : "Startup launch disabled.")}
              />
            </div>
          </div>

          <div className="card">
            <div className="card-head">
              <div>
                <div className="eyebrow" style={{ marginBottom: 3 }}>
                  Engine
                </div>
                <h3>Desktop renderer</h3>
              </div>
              <span className={`pill ${running && fresh ? "mint" : running ? "solar" : ""}`}>
                <span className={`np-dot ${running && fresh ? "on" : running ? "warn" : ""}`} style={{ width: 5, height: 5 }} />
                {running ? (fresh ? "Running" : "Starting…") : "Stopped"}
              </span>
            </div>
            <div className="kv">
              <span className="k">Process</span>
              <span className="v">{status ? `pid ${status.pid}` : running ? "starting" : "not running"}</span>
            </div>
            <div className="kv">
              <span className="k">GPU</span>
              <span className="v">{status?.gpu ?? "—"}</span>
            </div>
            <div className="kv">
              <span className="k">Profile</span>
              <span className="v">{status?.profile ?? settings.profile}</span>
            </div>
            <div className="kv">
              <span className="k">Audio</span>
              <span className="v">{status?.audio_summary ?? "—"}</span>
            </div>
            <div className="kv">
              <span className="k">Last status update</span>
              <span className="v">
                {status ? `${Math.max(0, Math.round((Date.now() - status.updated_at_ms) / 1000))} s ago` : "—"}
              </span>
            </div>
            {status?.error && (
              <div className="code-status err" style={{ marginTop: 10 }}>
                {status.error}
              </div>
            )}
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 12 }}>
              <button className="btn small primary" onClick={startWorker} disabled={busy !== null || running}>
                <Icon name="play" size={13} /> Start engine
              </button>
              <button className="btn small" onClick={stopWorker} disabled={busy !== null || !running}>
                <Icon name="pause" size={13} /> Stop engine
              </button>
              <button
                className={`btn small ${settings.paused ? "active" : ""}`}
                onClick={() => void update({ paused: !settings.paused }, settings.paused ? "Rendering resumed." : "Rendering paused.")}
              >
                <Icon name={settings.paused ? "play" : "pause"} size={13} /> {settings.paused ? "Resume rendering" : "Pause rendering"}
              </button>
            </div>
            {status && status.monitors.length > 0 && (
              <div style={{ marginTop: 14 }}>
                <div className="insp-title" style={{ marginBottom: 6 }}>
                  Monitors
                </div>
                {status.monitors.map((m) => (
                  <div className="kv" key={m.monitor}>
                    <span className="k">
                      {m.name} · {m.width}×{m.height}
                    </span>
                    <span className="v">
                      {m.wallpaper_name} · {m.paused ? `paused (${m.paused})` : `${m.fps.toFixed(0)} fps`}
                    </span>
                  </div>
                ))}
              </div>
            )}
            <div style={{ marginTop: 14 }}>
              <div className="insp-title" style={{ marginBottom: 6 }}>
                Worker log
              </div>
              <div className="log-box">{logText}</div>
            </div>
          </div>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
          <div className="card">
            <div className="card-head">
              <div>
                <div className="eyebrow" style={{ marginBottom: 3 }}>
                  About
                </div>
                <h3>Sonora {version}</h3>
              </div>
              <span className="pill">MIT licence</span>
            </div>
            <div className="kv">
              <span className="k">Version</span>
              <span className="v">{version}</span>
            </div>
            <div className="kv">
              <span className="k">Data folder</span>
              <span className="v">{dataDir}</span>
            </div>
            <div className="kv">
              <span className="k">Wallpapers</span>
              <span className="v">{wallpaperCount}</span>
            </div>
            <div className="kv">
              <span className="k">Monitors</span>
              <span className="v">{monitors.length}</span>
            </div>
            <div className="kv">
              <span className="k">Startup entry</span>
              <span className="v">{autostartEnabled ? "registered" : "not registered"}</span>
            </div>
            <div className="kv">
              <span className="k">Audio device</span>
              <span className="v">{audioStatus?.device_name ?? (audioStatus?.source === "demo" ? "demo signal" : "—")}</span>
            </div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 12 }}>
              <button className="btn small" onClick={() => run("data", async () => { await api.openDataDir(); })}>
                <Icon name="folder" size={13} /> Open data folder
              </button>
              <button
                className="btn small"
                onClick={() =>
                  run("log", async () => {
                    await api.revealPath(`${dataDir}\\logs\\worker.log`);
                  })
                }
              >
                <Icon name="external" size={13} /> Reveal worker log
              </button>
              <button
                className="btn small"
                onClick={() =>
                  run("exports", async () => {
                    await api.revealPath(`${dataDir}\\exports`);
                  })
                }
              >
                <Icon name="external" size={13} /> Reveal exports
              </button>
            </div>
          </div>

          <div className="card">
            <div className="card-head">
              <div>
                <div className="eyebrow" style={{ marginBottom: 3 }}>
                  Good to know
                </div>
                <h3>Tray, shortcuts and files</h3>
              </div>
            </div>
            <div className="kv">
              <span className="k">System tray</span>
              <span className="v">Open · Pause / resume · Next wallpaper · Quit</span>
            </div>
            <div className="kv">
              <span className="k">Closing the window</span>
              <span className="v">keeps the engine running in the tray</span>
            </div>
            <div className="kv">
              <span className="k">Studio save</span>
              <span className="v">Ctrl + S</span>
            </div>
            <div className="kv">
              <span className="k">Studio undo / redo</span>
              <span className="v">Ctrl + Z · Ctrl + Shift + Z</span>
            </div>
            <div className="kv">
              <span className="k">Graph delete</span>
              <span className="v">Del or Backspace</span>
            </div>
            <div className="kv">
              <span className="k">Packages</span>
              <span className="v">.sonora (zip: wallpaper.json + assets)</span>
            </div>
            <div className="empty-note" style={{ marginTop: 8 }}>
              Wallpapers live in <span style={{ fontFamily: "var(--font-mono)" }}>{dataDir}\\wallpapers</span>, thumbnails in <span style={{ fontFamily: "var(--font-mono)" }}>thumbnails</span>, exported packages in <span style={{ fontFamily: "var(--font-mono)" }}>exports</span>. Built-in wallpapers are read-only; use Remix to make an editable copy.
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

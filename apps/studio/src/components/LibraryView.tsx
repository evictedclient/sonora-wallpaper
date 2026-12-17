import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText, fileToBase64 } from "../api";
import type { MonitorInfo, Settings, WallpaperSummary, WorkerInfo } from "../types";
import { Icon } from "./Icons";

interface Props {
  wallpapers: WallpaperSummary[];
  settings: Settings;
  monitors: MonitorInfo[];
  worker: WorkerInfo;
  thumbTick: number;
  onRefresh: () => Promise<void>;
  onApply: (id: string) => Promise<void>;
  onAssign: (monitor: string, wallpaper: string) => Promise<void>;
  onOpenStudio: (id: string) => void;
  onToast: (kind: "ok" | "error" | "info", text: string) => void;
}

type Filter = "all" | "builtin" | "mine";

export function LibraryView({
  wallpapers,
  settings,
  monitors,
  worker,
  thumbTick,
  onRefresh,
  onApply,
  onAssign,
  onOpenStudio,
  onToast,
}: Props) {
  const [filter, setFilter] = useState<Filter>("all");
  const [thumbs, setThumbs] = useState<Record<string, string | null>>({});
  const [newOpen, setNewOpen] = useState(false);
  const [newName, setNewName] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<WallpaperSummary | null>(null);
  const importRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      for (const w of wallpapers) {
        try {
          const url = await api.thumbnail(w.id);
          if (!cancelled) setThumbs((prev) => ({ ...prev, [w.id]: url }));
        } catch {
          if (!cancelled) setThumbs((prev) => ({ ...prev, [w.id]: null }));
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [wallpapers, thumbTick]);

  const active = wallpapers.find((w) => w.id === settings.active_wallpaper) ?? wallpapers[0];
  const filtered = useMemo(
    () =>
      wallpapers.filter((w) => {
        if (filter === "builtin") return w.builtin;
        if (filter === "mine") return !w.builtin;
        return true;
      }),
    [wallpapers, filter],
  );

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

  const handleNew = () =>
    run("new", async () => {
      const doc = await api.newWallpaper(newName);
      setNewOpen(false);
      setNewName("");
      await onRefresh();
      onOpenStudio(doc.id);
      onToast("ok", `Created “${doc.name}”.`);
    });

  const handleRemix = (id: string) =>
    run(`remix-${id}`, async () => {
      const doc = await api.duplicateWallpaper(id);
      await onRefresh();
      onOpenStudio(doc.id);
      onToast("ok", `Created “${doc.name}”. It is yours to edit.`);
    });

  const handleExport = (id: string) =>
    run(`export-${id}`, async () => {
      const path = await api.exportPackage(id);
      onToast("ok", `Exported package to ${path}`);
    });

  const handleDelete = () =>
    run("delete", async () => {
      if (!deleteTarget) return;
      await api.deleteWallpaper(deleteTarget.id);
      setDeleteTarget(null);
      await onRefresh();
      onToast("ok", "Wallpaper deleted.");
    });

  const handleImport = async (file: File | undefined) => {
    if (!file) return;
    await run("import", async () => {
      const bytes = await fileToBase64(file);
      const doc = await api.importPackage(bytes);
      await onRefresh();
      onToast("ok", `Imported “${doc.name}” as ${doc.id}.`);
    });
    if (importRef.current) importRef.current.value = "";
  };

  return (
    <div className="view narrow">
      <div className="page-head">
        <div>
          <div className="eyebrow">Wallpaper library</div>
          <h1>Your desktop, in motion.</h1>
          <p className="sub">
            Every wallpaper here listens to your system audio and reacts in real time. Apply one to the desktop, or open it in the Studio to make it your own.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
          <input
            ref={importRef}
            type="file"
            accept=".sonora,application/zip"
            style={{ display: "none" }}
            onChange={(e) => handleImport(e.target.files?.[0])}
          />
          <button className="btn" onClick={() => importRef.current?.click()} disabled={busy === "import"}>
            <Icon name="upload" size={15} /> Import .sonora
          </button>
          <button className="btn primary" onClick={() => setNewOpen(true)}>
            <Icon name="plus" size={15} /> New wallpaper
          </button>
        </div>
      </div>

      {active && (
        <section className="hero" style={{ ["--hero-accent" as string]: `${active.accent}33` }}>
          <div className="hero-copy">
            <div className="hero-meta">
              <span className="pill solar">
                <span className="np-dot on" style={{ width: 5, height: 5 }} /> On desktop
              </span>
              {active.builtin ? <span className="pill">Built-in</span> : <span className="pill mint">Yours</span>}
              {active.tags.slice(0, 3).map((t) => (
                <span key={t} className="pill">
                  {t}
                </span>
              ))}
            </div>
            <div className="hero-title">{active.name}</div>
            <div className="hero-desc">{active.description}</div>
            <div className="hero-actions">
              <button className="btn primary" onClick={() => handleRemix(active.id)} disabled={busy !== null}>
                <Icon name="sparkles" size={15} /> Customize in Studio
              </button>
              <button className="btn" onClick={() => onOpenStudio(active.id)}>
                <Icon name="eye" size={15} /> Open preview
              </button>
              <button className="btn ghost" onClick={() => handleExport(active.id)} disabled={busy !== null}>
                <Icon name="download" size={15} /> Export
              </button>
            </div>
          </div>
          <div className="hero-art">
            {thumbs[active.id] ? (
              <img src={thumbs[active.id] ?? undefined} alt={active.name} />
            ) : (
              <div className="thumb-fallback" style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center", color: "rgba(255,255,255,0.2)", fontFamily: "var(--font-display)", fontSize: 40 }}>
                {active.name.slice(0, 1)}
              </div>
            )}
          </div>
        </section>
      )}

      <div className="section-head">
        <div style={{ display: "flex", alignItems: "center" }}>
          <h2>Collection</h2>
          <span className="count">{filtered.length} wallpapers</span>
        </div>
        <div className="filters">
          {(
            [
              ["all", "All"],
              ["builtin", "Built-in"],
              ["mine", "My wallpapers"],
            ] as [Filter, string][]
          ).map(([id, label]) => (
            <button key={id} className={`filter-chip ${filter === id ? "active" : ""}`} onClick={() => setFilter(id)}>
              {label}
            </button>
          ))}
        </div>
      </div>

      <div className="wall-grid">
        {filtered.map((w) => {
          const isActive = w.id === settings.active_wallpaper;
          return (
            <article key={w.id} className={`wall-card ${isActive ? "active" : ""}`}>
              <div className="wall-thumb" onClick={() => onOpenStudio(w.id)} style={{ cursor: "pointer" }}>
                {thumbs[w.id] ? (
                  <img src={thumbs[w.id] ?? undefined} alt={w.name} />
                ) : (
                  <div className="thumb-fallback">{w.name.slice(0, 1)}</div>
                )}
                <div className="wall-badges">
                  {isActive && <span className="pill solar">On desktop</span>}
                  {w.builtin ? <span className="pill">Built-in</span> : <span className="pill mint">Mine</span>}
                </div>
              </div>
              <div className="wall-body">
                <div className="wall-title-row">
                  <div className="wall-name">{w.name}</div>
                  <span className="pill" style={{ color: w.accent, borderColor: `${w.accent}55` }}>
                    {w.audio_reactive ? "Reactive" : "Static"}
                  </span>
                </div>
                <div className="wall-desc">{w.description}</div>
                <div className="wall-tags">
                  {w.tags.slice(0, 4).map((t) => (
                    <span key={t} className="wall-tag">
                      {t}
                    </span>
                  ))}
                </div>
                <div className="wall-actions">
                  {isActive ? (
                    <button className="btn small" disabled>
                      <Icon name="check" size={13} /> On desktop
                    </button>
                  ) : (
                    <button className="btn small primary" onClick={() => onApply(w.id)} disabled={busy !== null}>
                      <Icon name="monitor" size={13} /> Apply
                    </button>
                  )}
                  <button className="btn small" onClick={() => (w.builtin ? handleRemix(w.id) : onOpenStudio(w.id))} disabled={busy !== null}>
                    {w.builtin ? <Icon name="copy" size={13} /> : <Icon name="studio" size={13} />}
                    {w.builtin ? "Remix" : "Edit"}
                  </button>
                  <button className="btn small ghost icon" title="Export .sonora" onClick={() => handleExport(w.id)} disabled={busy !== null}>
                    <Icon name="download" size={14} />
                  </button>
                  {!w.builtin && (
                    <button className="btn small ghost icon" title="Delete wallpaper" onClick={() => setDeleteTarget(w)}>
                      <Icon name="trash" size={14} />
                    </button>
                  )}
                  <span className="wall-stats">
                    {w.layer_count}L · {w.node_count}N
                  </span>
                </div>
              </div>
            </article>
          );
        })}
        {filtered.length === 0 && (
          <div className="card" style={{ gridColumn: "1 / -1", textAlign: "center", padding: "36px 20px" }}>
            <div style={{ fontFamily: "var(--font-display)", fontSize: 20, fontWeight: 600 }}>Nothing here yet</div>
            <p className="sub" style={{ margin: "8px auto 16px" }}>
              Create a wallpaper from the reactive starter template, or import a .sonora package.
            </p>
            <button className="btn primary" onClick={() => setNewOpen(true)}>
              <Icon name="plus" size={15} /> New wallpaper
            </button>
          </div>
        )}
      </div>

      <section className="monitor-panel">
        <div className="section-head" style={{ marginBottom: 0 }}>
          <div>
            <div className="eyebrow" style={{ marginBottom: 5 }}>
              Displays
            </div>
            <h2>Per-monitor wallpapers</h2>
          </div>
          <span className="pill">
            <Icon name="monitor" size={12} /> {monitors.length} monitor{monitors.length === 1 ? "" : "s"}
          </span>
        </div>
        <p className="sub" style={{ marginTop: 6 }}>
          Each display renders independently at its own resolution, refresh rate and DPI scale. Leave a display on “Follow default” to use the active wallpaper.
        </p>
        <div className="monitor-grid">
          {monitors.map((m) => {
            const ms = worker.status?.monitors.find((x) => x.monitor === m.id);
            const assigned = settings.assignments[m.id] ?? "";
            return (
              <div className="monitor-card" key={m.id}>
                <div className="monitor-screen">
                  {m.width} × {m.height} · {m.refresh_hz} Hz
                </div>
                <div className="monitor-name">
                  {m.name}
                  {m.primary && <span className="pill solar">Primary</span>}
                  {ms?.paused ? (
                    <span className="pill danger">Paused · {ms.paused}</span>
                  ) : ms ? (
                    <span className="pill mint">{ms.fps.toFixed(0)} fps</span>
                  ) : null}
                </div>
                <div className="monitor-spec">
                  {m.id} · {Math.round(m.scale_factor * 100)}% scale · {m.x},{m.y}
                </div>
                <select
                  className="select"
                  value={assigned}
                  onChange={(e) => onAssign(m.id, e.target.value)}
                >
                  <option value="">Follow default · {active?.name ?? "—"}</option>
                  {wallpapers.map((w) => (
                    <option key={w.id} value={w.id}>
                      {w.name}
                    </option>
                  ))}
                </select>
              </div>
            );
          })}
        </div>
      </section>

      {newOpen && (
        <div className="modal-backdrop" onMouseDown={() => setNewOpen(false)}>
          <div className="modal" onMouseDown={(e) => e.stopPropagation()}>
            <div className="eyebrow">New wallpaper</div>
            <h2>Start from the reactive template</h2>
            <p className="sub" style={{ marginBottom: 16 }}>
              You get a working shader layer wired to bass, level and beat envelopes, plus palette, intensity, speed and glow settings.
            </p>
            <div className="field">
              <label>Wallpaper name</label>
              <input
                className="input"
                autoFocus
                placeholder="e.g. Midnight Pulse"
                value={newName}
                maxLength={60}
                onChange={(e) => setNewName(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && handleNew()}
              />
            </div>
            <div className="modal-actions">
              <button className="btn ghost" onClick={() => setNewOpen(false)}>
                Cancel
              </button>
              <button className="btn primary" onClick={handleNew} disabled={busy === "new"}>
                <Icon name="plus" size={15} /> Create & open Studio
              </button>
            </div>
          </div>
        </div>
      )}

      {deleteTarget && (
        <div className="modal-backdrop" onMouseDown={() => setDeleteTarget(null)}>
          <div className="modal" onMouseDown={(e) => e.stopPropagation()}>
            <div className="eyebrow" style={{ color: "var(--rose)" }}>
              Delete wallpaper
            </div>
            <h2>Delete “{deleteTarget.name}”?</h2>
            <p className="sub">This removes the wallpaper and its assets from your library. It cannot be undone.</p>
            <div className="modal-actions">
              <button className="btn ghost" onClick={() => setDeleteTarget(null)}>
                Keep it
              </button>
              <button className="btn danger" onClick={handleDelete} disabled={busy === "delete"}>
                <Icon name="trash" size={15} /> Delete
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, errorText, fileToBase64 } from "../api";
import type {
  Layer,
  ParamDef,
  ParamSpec,
  PreviewFrame,
  PreviewSignal,
  ValidationInfo,
  WallpaperDoc,
} from "../types";
import { CodeEditor } from "./CodeEditor";
import { Icon } from "./Icons";
import { Inspector } from "./Inspector";
import { NodeEditor } from "./NodeEditor";
import { PostPanel } from "./PostPanel";
import { TimelineEditor } from "./TimelineEditor";

const STARTER_SHADER = `// New reactive shader layer. Edit me in the Shader code tab.
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let p = (sonora_scene_uv(uv) - vec2<f32>(0.5, 0.5))
        * vec2<f32>(u.resolution.x / max(u.resolution.y, 1.0), 1.0);
    let r = length(p);
    let t = u.time.x * (0.4 + 0.6 * u.controls.y);
    let bass = u.audio_a.y;
    let pulse = clamp(u.controls.z, 0.0, 2.0);
    let intensity = clamp(u.controls.x, 0.0, 2.5);
    let glow = clamp(u.extra.y, 0.0, 2.0);

    let rings = pow(0.5 + 0.5 * sin(r * 34.0 - t * 2.0 - bass * 8.0), 3.5);
    let bands = 0.35 + 0.65 * sonora_band(i32(clamp(r * 9.0, 0.0, 31.0)));

    var col = u.palette0.rgb * (0.55 + 0.45 * (1.0 - smoothstep(0.0, 1.2, r)));
    col = col + u.palette1.rgb * rings * bands * (0.25 + 0.75 * bass + 0.35 * u.audio_b.x)
        * (0.45 + 0.55 * intensity) * (0.6 + 0.6 * glow);
    col = col + u.palette2.rgb * exp(-r * 4.0)
        * (0.18 + 0.45 * u.controls.w + 0.65 * pulse) * (0.5 + 0.5 * intensity);
    col = col + u.palette3.rgb * exp(-r * r * 26.0) * (0.25 + 1.30 * pulse + 0.45 * bass);
    return sonora_finish(col);
}
`;

type CenterTab = "graph" | "timeline" | "code" | "post";
type LeftTab = "layers" | "params";

interface Props {
  id: string;
  onClose: () => void;
  onSaved: () => Promise<void>;
  onToast: (kind: "ok" | "error" | "info", text: string) => void;
}

function nextId(used: string[], prefix: string): string {
  const set = new Set(used);
  let n = used.length + 1;
  while (set.has(`${prefix}${n}`)) n += 1;
  return `${prefix}${n}`;
}

function paletteFor(doc: WallpaperDoc): [string, string, string, string] {
  const keys = new Set(doc.parameters.filter((p) => p.spec.type === "color").map((p) => p.key));
  const ref = (k: string, fallback: string) => (keys.has(k) ? `param:${k}` : fallback);
  return [ref("bg", "#090b16"), ref("primary", "#ff7a59"), ref("secondary", "#7de3d4"), ref("accent", "#f6c453")];
}

function addLayerOutputs(doc: WallpaperDoc, layerId: string, props: [string, number][]) {
  const used = new Set(doc.graph.outputs.map((o) => o.id));
  let n = doc.graph.outputs.length + 1;
  for (const [prop, def] of props) {
    const slot = `layer:${layerId}:${prop}`;
    if (doc.graph.outputs.some((o) => o.slot === slot)) continue;
    while (used.has(`o${n}`)) n += 1;
    used.add(`o${n}`);
    doc.graph.outputs.push({ id: `o${n}`, slot, label: `${layerId} · ${prop}`, default: def, node: null });
  }
}

export function StudioView({ id, onClose, onSaved, onToast }: Props) {
  const [doc, setDoc] = useState<WallpaperDoc | null>(null);
  const docRef = useRef<WallpaperDoc | null>(null);
  docRef.current = doc;
  const [builtin, setBuiltin] = useState(false);
  const [assets, setAssets] = useState<Record<string, string>>({});
  const assetsRef = useRef(assets);
  assetsRef.current = assets;
  const [loading, setLoading] = useState(true);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [leftTab, setLeftTab] = useState<LeftTab>("layers");
  const [centerTab, setCenterTab] = useState<CenterTab>("graph");
  const [selectedLayerId, setSelectedLayerId] = useState<string | null>(null);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [selectedEdgeId, setSelectedEdgeId] = useState<string | null>(null);
  const [signal, setSignal] = useState<PreviewSignal>("demo");
  const signalRef = useRef<PreviewSignal>(signal);
  signalRef.current = signal;
  const [frame, setFrame] = useState<PreviewFrame | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [previewFps, setPreviewFps] = useState(0);
  const [validation, setValidation] = useState<ValidationInfo | null>(null);
  const [historyTick, setHistoryTick] = useState(0);
  const pastRef = useRef<WallpaperDoc[]>([]);
  const futureRef = useRef<WallpaperDoc[]>([]);
  const lastMut = useRef<{ key?: string; time: number }>({ time: 0 });
  const imageInputRef = useRef<HTMLInputElement>(null);
  const startRef = useRef(performance.now());

  // Load the document.
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setFrame(null);
    setPreviewError(null);
    setValidation(null);
    setDirty(false);
    pastRef.current = [];
    futureRef.current = [];
    lastMut.current = { time: 0 };
    (async () => {
      try {
        const loaded = await api.loadWallpaper(id);
        if (cancelled) return;
        setDoc(loaded.doc);
        setBuiltin(loaded.builtin);
        setAssets(loaded.assets ?? {});
        setSelectedLayerId(loaded.doc.layers[0]?.id ?? null);
        setSelectedNodeId(null);
        setSelectedEdgeId(null);
        setCenterTab("graph");
        setLeftTab("layers");
        startRef.current = performance.now();
      } catch (e) {
        onToast("error", errorText(e));
        onClose();
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  const mutate = useCallback((fn: (draft: WallpaperDoc) => void, coalesceKey?: string) => {
    setDoc((prev) => {
      if (!prev) return prev;
      const now = performance.now();
      const coalesce =
        !!coalesceKey && lastMut.current.key === coalesceKey && now - lastMut.current.time < 1200;
      if (!coalesce) {
        pastRef.current = [...pastRef.current.slice(-59), prev];
        futureRef.current = [];
      }
      lastMut.current = { key: coalesceKey, time: now };
      const draft = structuredClone(prev);
      fn(draft);
      return draft;
    });
    setDirty(true);
    setHistoryTick((t) => t + 1);
  }, []);

  const undo = useCallback(() => {
    const prev = pastRef.current.pop();
    const current = docRef.current;
    if (!prev || !current) return;
    futureRef.current.push(current);
    lastMut.current = { time: 0 };
    setDoc(prev);
    setDirty(true);
    setHistoryTick((t) => t + 1);
  }, []);

  const redo = useCallback(() => {
    const next = futureRef.current.pop();
    const current = docRef.current;
    if (!next || !current) return;
    pastRef.current.push(current);
    lastMut.current = { time: 0 };
    setDoc(next);
    setDirty(true);
    setHistoryTick((t) => t + 1);
  }, []);

  const save = useCallback(
    async (silent = false): Promise<boolean> => {
      const current = docRef.current;
      if (!current) return false;
      if (builtin) {
        onToast("info", "Built-in wallpapers are read-only. Use Remix to save your own copy.");
        return false;
      }
      setSaving(true);
      try {
        const info = await api.validateDoc(current);
        setValidation(info);
        if (info.issues.length > 0) {
          onToast("error", `Fix ${info.issues.length} issue${info.issues.length === 1 ? "" : "s"} before saving: ${info.issues[0]}`);
          return false;
        }
        await api.saveWallpaper(current, assetsRef.current);
        setDirty(false);
        await onSaved();
        api
          .refreshThumbnail(current.id)
          .then(() => onSaved())
          .catch(() => undefined);
        if (!silent) onToast("ok", `Saved “${current.name}”.`);
        return true;
      } catch (e) {
        onToast("error", errorText(e));
        return false;
      } finally {
        setSaving(false);
      }
    },
    [builtin, onSaved, onToast],
  );

  const remix = useCallback(async () => {
    try {
      const copy = await api.duplicateWallpaper(id);
      await onSaved();
      onToast("ok", `Created “${copy.name}”. You can now edit and save it.`);
      onClose();
      // Reopen the new copy in the Studio by navigating through the library.
      window.setTimeout(() => {
        window.dispatchEvent(new CustomEvent("sonora:open-studio", { detail: copy.id }));
      }, 30);
    } catch (e) {
      onToast("error", errorText(e));
    }
  }, [id, onClose, onSaved, onToast]);

  const handleExport = useCallback(async () => {
    const current = docRef.current;
    if (!current) return;
    if (!builtin && dirty) {
      const ok = await save(true);
      if (!ok) return;
    }
    try {
      const path = await api.exportPackage(current.id);
      onToast("ok", `Exported package to ${path}`);
    } catch (e) {
      onToast("error", errorText(e));
    }
  }, [builtin, dirty, save, onToast]);

  const handleClose = useCallback(async () => {
    if (dirty && !builtin) {
      const ok = await save(true);
      if (!ok) return;
    }
    onClose();
  }, [dirty, builtin, save, onClose]);

  // Validate + push the document to the preview engine (debounced).
  useEffect(() => {
    if (!doc) return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const info = await api.validateDoc(doc);
        if (cancelled) return;
        setValidation(info);
        if (info.issues.length === 0) {
          try {
            await api.previewSetDoc(doc, assets);
            if (!cancelled) setPreviewError(null);
          } catch (e) {
            if (!cancelled) setPreviewError(errorText(e));
          }
        }
      } catch (e) {
        if (!cancelled) setPreviewError(errorText(e));
      }
    }, 140);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [doc, assets]);

  // Preview frame loop (~15 fps).
  useEffect(() => {
    if (!doc) return;
    let cancelled = false;
    let inFlight = false;
    let frames = 0;
    let windowStart = performance.now();
    const timer = window.setInterval(async () => {
      if (inFlight || cancelled) return;
      inFlight = true;
      try {
        const t = (performance.now() - startRef.current) / 1000;
        const f = await api.previewFrame(t, signalRef.current, 960, 540);
        if (cancelled) return;
        setFrame(f);
        setPreviewError(null);
        frames += 1;
        const now = performance.now();
        if (now - windowStart >= 1000) {
          setPreviewFps(Math.round((frames * 1000) / (now - windowStart)));
          frames = 0;
          windowStart = now;
        }
      } catch (e) {
        if (!cancelled) setPreviewError(errorText(e));
      } finally {
        inFlight = false;
      }
    }, 66);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [doc !== null]);

  // Keyboard shortcuts.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const typing =
        !!target &&
        (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void save();
        return;
      }
      if (typing) return;
      if (mod && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) redo();
        else undo();
      } else if (mod && e.key.toLowerCase() === "y") {
        e.preventDefault();
        redo();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [save, undo, redo]);

  const addShaderLayer = () => {
    mutate((d) => {
      const lid = nextId(d.layers.map((l) => l.id), "layer");
      const layer: Layer = {
        id: lid,
        name: `Shader ${d.layers.length + 1}`,
        visible: true,
        blend: "alpha",
        transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
        palette: paletteFor(d),
        kind: { type: "shader", source: STARTER_SHADER },
      };
      d.layers.push(layer);
      addLayerOutputs(d, lid, [
        ["intensity", 0.6],
        ["speed", 0.5],
        ["pulse", 0],
        ["glow", 0.6],
      ]);
      setSelectedLayerId(lid);
      setSelectedNodeId(null);
    });
    setLeftTab("layers");
    onToast("ok", "Shader layer added. Bind its outputs in the Inspector to make it react to audio.");
  };

  const addParticlesLayer = () => {
    mutate((d) => {
      const lid = nextId(d.layers.map((l) => l.id), "particles");
      const keys = new Set(d.parameters.filter((p) => p.spec.type === "color").map((p) => p.key));
      const layer: Layer = {
        id: lid,
        name: `Particles ${d.layers.length + 1}`,
        visible: true,
        blend: "additive",
        transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
        palette: paletteFor(d),
        kind: {
          type: "particles",
          count: 500,
          color_a: keys.has("primary") ? "param:primary" : "#ff7a59",
          color_b: keys.has("accent") ? "param:accent" : "#f6c453",
          speed: 1,
          size: 1,
          drift: 0.35,
          turbulence: 1,
        },
      };
      d.layers.push(layer);
      addLayerOutputs(d, lid, [
        ["intensity", 0.6],
        ["speed", 0.6],
        ["pulse", 0],
        ["energy", 0.4],
        ["glow", 0.6],
        ["warp", 0.4],
      ]);
      setSelectedLayerId(lid);
      setSelectedNodeId(null);
    });
    setLeftTab("layers");
    onToast("ok", "Particle layer added. Bind its outputs in the Inspector.");
  };

  const addImageLayer = async (file: File | undefined) => {
    if (!file) return;
    try {
      const b64 = await fileToBase64(file);
      const ext = file.name.toLowerCase().endsWith(".png") ? "png" : "jpg";
      const asset = `image-${Date.now().toString(36)}.${ext}`;
      setAssets((prev) => ({ ...prev, [asset]: b64 }));
      mutate((d) => {
        const lid = nextId(d.layers.map((l) => l.id), "image");
        const layer: Layer = {
          id: lid,
          name: file.name.replace(/\.[^.]+$/, "").slice(0, 40) || "Image",
          visible: true,
          blend: "alpha",
          transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 1 },
          palette: paletteFor(d),
          kind: { type: "image", asset },
        };
        d.layers.push(layer);
        addLayerOutputs(d, lid, [
          ["intensity", 0.5],
          ["pulse", 0],
          ["glow", 0.5],
        ]);
        setSelectedLayerId(lid);
        setSelectedNodeId(null);
      });
      setLeftTab("layers");
      onToast("ok", "Image layer added. Remember to save the wallpaper.");
    } catch (e) {
      onToast("error", errorText(e));
    }
  };

  const replaceImage = async (layerId: string, file: File) => {
    try {
      const b64 = await fileToBase64(file);
      const ext = file.name.toLowerCase().endsWith(".png") ? "png" : "jpg";
      const asset = `image-${Date.now().toString(36)}.${ext}`;
      setAssets((prev) => ({ ...prev, [asset]: b64 }));
      mutate((d) => {
        const l = d.layers.find((x) => x.id === layerId);
        if (l && l.kind.type === "image") l.kind.asset = asset;
      });
      onToast("ok", "Image replaced.");
    } catch (e) {
      onToast("error", errorText(e));
    }
  };

  const addParam = (type: ParamSpec["type"]) => {
    mutate((d) => {
      const used = new Set(d.parameters.map((p) => p.key));
      let n = d.parameters.length + 1;
      while (used.has(`param_${n}`)) n += 1;
      const key = `param_${n}`;
      let spec: ParamSpec;
      if (type === "number") spec = { type: "number", default: 0.5, min: 0, max: 1, step: 0.01 };
      else if (type === "color") spec = { type: "color", default: "#7de3d4" };
      else if (type === "boolean") spec = { type: "boolean", default: true };
      else spec = { type: "select", default: "a", options: ["a", "b", "c"] };
      d.parameters.push({ key, label: `New ${type} parameter`, description: null, spec });
    });
  };

  const removeParam = (key: string) => {
    mutate((d) => {
      d.parameters = d.parameters.filter((p) => p.key !== key);
    });
  };

  const updateParam = (key: string, fn: (p: ParamDef) => void, coalesce?: string) => {
    mutate((d) => {
      const p = d.parameters.find((x) => x.key === key);
      if (p) fn(p);
    }, coalesce);
  };

  const shaderLayerForCode = useMemo(() => {
    if (!doc) return null;
    const sel = doc.layers.find((l) => l.id === selectedLayerId);
    if (sel && sel.kind.type === "shader") return sel.id;
    return doc.layers.find((l) => l.kind.type === "shader")?.id ?? null;
  }, [doc, selectedLayerId]);

  const canUndo = pastRef.current.length > 0;
  const canRedo = futureRef.current.length > 0;
  void historyTick;

  if (loading || !doc) {
    return (
      <div className="loading-screen">
        <div className="loading-inner">
          <Icon name="refresh" size={22} className="spin" />
          Opening wallpaper…
        </div>
      </div>
    );
  }

  const issues = validation?.issues ?? [];
  const reactive = validation?.reactive ?? true;
  const audio = frame?.audio;
  const meterBands = audio ? [0, 4, 8, 12, 16, 20, 24, 28].map((i) => audio.bands[i] ?? 0) : [];

  return (
    <div className="studio">
      <div className="studio-top">
        <button className="btn ghost icon" title="Back to library" onClick={handleClose}>
          <Icon name="chevronRight" size={17} style={{ transform: "rotate(180deg)" }} />
        </button>
        <div className="studio-title">
          <input
            className="st-name"
            value={doc.name}
            disabled={builtin}
            maxLength={80}
            onChange={(e) => mutate((d) => void (d.name = e.target.value), "studio-name")}
          />
          <span className="st-sub">
            {doc.id} · {builtin ? "built-in · read-only" : "your wallpaper"} · v{doc.version}
          </span>
        </div>
        {issues.length > 0 ? (
          <span className="pill danger" title={issues.join("\n")}>
            <Icon name="alert" size={12} /> {issues.length} issue{issues.length === 1 ? "" : "s"}
          </span>
        ) : !reactive ? (
          <span className="pill solar" title="Connect an audio node to a layer or post output before exporting.">
            <Icon name="alert" size={12} /> No audio link
          </span>
        ) : (
          <span className="pill mint">
            <Icon name="check" size={12} /> Valid · reactive
          </span>
        )}
        <div className="spacer" />
        <div className="seg" title="Preview audio signal">
          {(["live", "demo", "silent"] as PreviewSignal[]).map((s) => (
            <button key={s} className={signal === s ? "on solar" : ""} onClick={() => setSignal(s)}>
              {s === "live" ? "Live audio" : s === "demo" ? "Demo signal" : "Silent"}
            </button>
          ))}
        </div>
        <button className="btn ghost icon" title="Undo (Ctrl+Z)" onClick={undo} disabled={!canUndo}>
          <Icon name="undo" size={16} />
        </button>
        <button className="btn ghost icon" title="Redo (Ctrl+Shift+Z)" onClick={redo} disabled={!canRedo}>
          <Icon name="redo" size={16} />
        </button>
        {builtin ? (
          <button className="btn primary" onClick={remix}>
            <Icon name="copy" size={15} /> Remix to edit
          </button>
        ) : (
          <button className="btn primary" onClick={() => void save()} disabled={saving || !dirty}>
            <Icon name={saving ? "refresh" : "save"} size={15} className={saving ? "spin" : ""} />
            {saving ? "Saving…" : dirty ? "Save" : "Saved"}
          </button>
        )}
        <button className="btn" onClick={() => void handleExport()} title="Export as .sonora package">
          <Icon name="download" size={15} /> Export
        </button>
      </div>

      <div className="studio-body">
        {/* Left column */}
        <div className="studio-col left">
          <div className="panel-tabs">
            <button className={`panel-tab ${leftTab === "layers" ? "on" : ""}`} onClick={() => setLeftTab("layers")}>
              <Icon name="layers" size={14} /> Layers <span className="tab-count">{doc.layers.length}</span>
            </button>
            <button className={`panel-tab ${leftTab === "params" ? "on" : ""}`} onClick={() => setLeftTab("params")}>
              <Icon name="sliders" size={14} /> Params <span className="tab-count">{doc.parameters.length}</span>
            </button>
          </div>

          {leftTab === "layers" ? (
            <>
              <div className="panel-scroll">
                {doc.layers
                  .slice()
                  .reverse()
                  .map((layer) => {
                    const selected = selectedLayerId === layer.id && !selectedNodeId;
                    const icon = layer.kind.type === "shader" ? "shader" : layer.kind.type === "particles" ? "particles" : "image";
                    return (
                      <div
                        key={layer.id}
                        className={`layer-item ${selected ? "selected" : ""}`}
                        onClick={() => {
                          setSelectedLayerId(layer.id);
                          setSelectedNodeId(null);
                          setSelectedEdgeId(null);
                        }}
                      >
                        <div className="layer-icon">
                          <Icon name={icon} size={15} />
                        </div>
                        <div className="layer-text">
                          <div className="layer-name">{layer.name}</div>
                          <div className="layer-kind">
                            {layer.kind.type} · {layer.blend}
                          </div>
                        </div>
                        <button
                          className={`eye-btn ${layer.visible ? "" : "off"}`}
                          title={layer.visible ? "Hide layer" : "Show layer"}
                          onClick={(e) => {
                            e.stopPropagation();
                            mutate((d) => {
                              const l = d.layers.find((x) => x.id === layer.id);
                              if (l) l.visible = !l.visible;
                            });
                          }}
                        >
                          <Icon name={layer.visible ? "eye" : "eyeOff"} size={15} />
                        </button>
                      </div>
                    );
                  })}
              </div>
              <div className="panel-foot">
                <button className="btn small" onClick={addShaderLayer}>
                  <Icon name="plus" size={13} /> Shader
                </button>
                <button className="btn small" onClick={addParticlesLayer}>
                  <Icon name="plus" size={13} /> Particles
                </button>
                <button className="btn small" onClick={() => imageInputRef.current?.click()}>
                  <Icon name="plus" size={13} /> Image
                </button>
                <input
                  ref={imageInputRef}
                  type="file"
                  accept="image/png,image/jpeg"
                  style={{ display: "none" }}
                  onChange={(e) => {
                    void addImageLayer(e.target.files?.[0]);
                    e.target.value = "";
                  }}
                />
              </div>
            </>
          ) : (
            <>
              <div className="panel-scroll">
                {doc.parameters.length === 0 && (
                  <div className="empty-note">
                    No settings yet. Parameters appear in the wallpaper’s settings and can be referenced by nodes, palettes and particle colours.
                  </div>
                )}
                {doc.parameters.map((p) => (
                  <div className="output-row" key={p.key} style={{ marginBottom: 9 }}>
                    <div className="or-top">
                      <span className="or-slot" style={{ color: "var(--text)", fontFamily: "var(--font-ui)", fontSize: 12.5, fontWeight: 560 }}>
                        {p.label}
                      </span>
                      <span className="pill">{p.spec.type}</span>
                      <button className="icon-btn" title="Delete parameter" onClick={() => removeParam(p.key)}>
                        <Icon name="x" size={13} />
                      </button>
                    </div>
                    <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                      <input
                        className="input"
                        style={{ padding: "4px 7px", fontSize: 12 }}
                        value={p.label}
                        maxLength={48}
                        onChange={(e) => updateParam(p.key, (x) => void (x.label = e.target.value), `plabel-${p.key}`)}
                      />
                      <div className="monitor-spec">key: {p.key}</div>
                      {p.spec.type === "number" && (
                        <>
                          <div className="form-grid">
                            <div className="field">
                              <label>Default</label>
                              <input
                                className="input mono"
                                type="number"
                                step={p.spec.step}
                                value={p.spec.default}
                                onChange={(e) => {
                                  const v = parseFloat(e.target.value);
                                  if (Number.isFinite(v))
                                    updateParam(p.key, (x) => {
                                      if (x.spec.type === "number") x.spec.default = v;
                                    }, `pdef-${p.key}`);
                                }}
                              />
                            </div>
                            <div className="field">
                              <label>Step</label>
                              <input
                                className="input mono"
                                type="number"
                                step={0.001}
                                value={p.spec.step}
                                onChange={(e) => {
                                  const v = parseFloat(e.target.value);
                                  if (Number.isFinite(v) && v > 0)
                                    updateParam(p.key, (x) => {
                                      if (x.spec.type === "number") x.spec.step = v;
                                    }, `pstep-${p.key}`);
                                }}
                              />
                            </div>
                            <div className="field">
                              <label>Min</label>
                              <input
                                className="input mono"
                                type="number"
                                step={0.01}
                                value={p.spec.min}
                                onChange={(e) => {
                                  const v = parseFloat(e.target.value);
                                  if (Number.isFinite(v))
                                    updateParam(p.key, (x) => {
                                      if (x.spec.type === "number") x.spec.min = v;
                                    }, `pmin-${p.key}`);
                                }}
                              />
                            </div>
                            <div className="field">
                              <label>Max</label>
                              <input
                                className="input mono"
                                type="number"
                                step={0.01}
                                value={p.spec.max}
                                onChange={(e) => {
                                  const v = parseFloat(e.target.value);
                                  if (Number.isFinite(v))
                                    updateParam(p.key, (x) => {
                                      if (x.spec.type === "number") x.spec.max = v;
                                    }, `pmax-${p.key}`);
                                }}
                              />
                            </div>
                          </div>
                        </>
                      )}
                      {p.spec.type === "color" && (
                        <div className="color-spec-row">
                          <input
                            type="color"
                            value={/^#[0-9a-fA-F]{6}$/.test(p.spec.default) ? p.spec.default : "#7de3d4"}
                            onChange={(e) =>
                              updateParam(p.key, (x) => {
                                if (x.spec.type === "color") x.spec.default = e.target.value;
                              }, `pcol-${p.key}`)
                            }
                          />
                          <input
                            className="input mono"
                            value={p.spec.default}
                            onChange={(e) =>
                              updateParam(p.key, (x) => {
                                if (x.spec.type === "color") x.spec.default = e.target.value;
                              }, `pcolt-${p.key}`)
                            }
                          />
                        </div>
                      )}
                      {p.spec.type === "boolean" && (
                        <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12.5, color: "var(--muted)" }}>
                          <input
                            type="checkbox"
                            checked={p.spec.default}
                            onChange={(e) =>
                              updateParam(p.key, (x) => {
                                if (x.spec.type === "boolean") x.spec.default = e.target.checked;
                              })
                            }
                          />
                          Default on
                        </label>
                      )}
                      {p.spec.type === "select" && (
                        <div className="form-stack" style={{ gap: 6 }}>
                          <input
                            className="input mono"
                            value={p.spec.options.join(", ")}
                            title="Options (comma separated)"
                            onChange={(e) =>
                              updateParam(p.key, (x) => {
                                if (x.spec.type === "select") {
                                  const options = e.target.value.split(",").map((o) => o.trim()).filter(Boolean);
                                  x.spec.options = options;
                                  if (!options.includes(x.spec.default)) x.spec.default = options[0] ?? "";
                                }
                              }, `popt-${p.key}`)
                            }
                          />
                          <select
                            className="select"
                            value={p.spec.default}
                            onChange={(e) =>
                              updateParam(p.key, (x) => {
                                if (x.spec.type === "select") x.spec.default = e.target.value;
                              })
                            }
                          >
                            {p.spec.options.map((o) => (
                              <option key={o} value={o}>
                                {o}
                              </option>
                            ))}
                          </select>
                        </div>
                      )}
                    </div>
                  </div>
                ))}
              </div>
              <div className="panel-foot">
                <button className="btn small" onClick={() => addParam("number")}>
                  <Icon name="plus" size={13} /> Number
                </button>
                <button className="btn small" onClick={() => addParam("color")}>
                  <Icon name="plus" size={13} /> Colour
                </button>
                <button className="btn small" onClick={() => addParam("boolean")}>
                  <Icon name="plus" size={13} /> Toggle
                </button>
                <button className="btn small" onClick={() => addParam("select")}>
                  <Icon name="plus" size={13} /> Choice
                </button>
              </div>
            </>
          )}
        </div>

        {/* Center column */}
        <div className="studio-col center">
          <div className="preview-wrap">
            <div className="preview-bezel">
              {frame ? (
                <img src={frame.jpeg} alt="Live wallpaper preview" draggable={false} />
              ) : (
                <div className="preview-empty">
                  <Icon name="refresh" size={22} className="spin" />
                  Rendering preview…
                </div>
              )}
              {previewError && <div className="preview-error">{previewError}</div>}
              <div className="preview-hud">
                <span className="hud-chip">
                  {signal === "live" ? "LIVE AUDIO" : signal === "demo" ? "DEMO SIGNAL" : "SILENT"}
                </span>
                <span className="hud-chip">{previewFps} fps preview</span>
                {audio && (
                  <span className="hud-chip">
                    {audio.tempo > 0 ? `${Math.round(audio.tempo)} BPM` : "— BPM"} · beat {(audio.beat * 100).toFixed(0)}%
                  </span>
                )}
                <span className="hud-meter" title="Spectrum">
                  {meterBands.map((v, i) => (
                    <i key={i} style={{ height: `${Math.max(8, Math.min(100, v * 100))}%` }} />
                  ))}
                </span>
              </div>
            </div>
          </div>

          <div className="center-tabs">
            {(
              [
                ["graph", "Node graph", "graph"],
                ["timeline", "Timeline", "clock"],
                ["code", "Shader code", "code"],
                ["post", "Post FX", "sliders"],
              ] as [CenterTab, string, "studio" | "clock" | "code" | "sliders"][]
            ).map(([tab, label, icon]) => (
              <button key={tab} className={`center-tab ${centerTab === tab ? "on" : ""}`} onClick={() => setCenterTab(tab)}>
                <Icon name={icon} size={14} /> {label}
              </button>
            ))}
            <span style={{ marginLeft: "auto", display: "flex", gap: 6, alignItems: "center" }}>
              {doc.graph.nodes.length > 0 && (
                <span className="pill">
                  {doc.graph.nodes.length} nodes · {doc.graph.edges.length} wires
                </span>
              )}
            </span>
          </div>

          <div className="center-pane">
            {centerTab === "graph" && (
              <NodeEditor
                doc={doc}
                selectedNodeId={selectedNodeId}
                selectedEdgeId={selectedEdgeId}
                onSelectNode={(nid) => {
                  setSelectedNodeId(nid);
                  if (nid) setSelectedLayerId(null);
                }}
                onSelectEdge={(eid) => {
                  setSelectedEdgeId(eid);
                  if (eid) {
                    setSelectedNodeId(null);
                    setSelectedLayerId(null);
                  }
                }}
                mutate={mutate}
                frame={frame}
              />
            )}
            {centerTab === "timeline" && (
              <TimelineEditor doc={doc} selectedLayerId={selectedLayerId} mutate={mutate} onToast={onToast} />
            )}
            {centerTab === "code" && (
              <CodeEditor doc={doc} selectedLayerId={shaderLayerForCode} mutate={mutate} onToast={onToast} />
            )}
            {centerTab === "post" && <PostPanel doc={doc} mutate={mutate} />}
          </div>
        </div>

        {/* Right column */}
        <div className="studio-col right">
          <Inspector
            doc={doc}
            selectedLayerId={selectedLayerId}
            selectedNodeId={selectedNodeId}
            frame={frame}
            mutate={mutate}
            onSelectLayer={(lid) => {
              setSelectedLayerId(lid);
              setSelectedNodeId(null);
            }}
            onSelectNode={(nid) => {
              setSelectedNodeId(nid);
              if (nid) setSelectedLayerId(null);
            }}
            onEditShader={(lid) => {
              setSelectedLayerId(lid);
              setCenterTab("code");
            }}
            onReplaceImage={(lid, file) => void replaceImage(lid, file)}
            onToast={onToast}
          />
        </div>
      </div>
    </div>
  );
}

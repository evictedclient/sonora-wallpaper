import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText } from "../api";
import type { WallpaperDoc } from "../types";
import { Icon } from "./Icons";

interface Props {
  doc: WallpaperDoc;
  selectedLayerId: string | null;
  mutate: (fn: (draft: WallpaperDoc) => void, coalesceKey?: string) => void;
  onToast: (kind: "ok" | "error" | "info", text: string) => void;
}

type CheckState = { state: "idle" | "checking" | "ok" | "err"; message: string };

export function CodeEditor({ doc, selectedLayerId, mutate, onToast }: Props) {
  const shaderLayers = useMemo(() => doc.layers.filter((l) => l.kind.type === "shader"), [doc.layers]);
  const selectedIsShader = shaderLayers.some((l) => l.id === selectedLayerId);
  const [layerId, setLayerId] = useState<string>(
    selectedIsShader ? (selectedLayerId as string) : shaderLayers[0]?.id ?? "",
  );

  useEffect(() => {
    if (selectedIsShader && selectedLayerId) setLayerId(selectedLayerId);
    else if (!shaderLayers.some((l) => l.id === layerId)) setLayerId(shaderLayers[0]?.id ?? "");
  }, [selectedIsShader, selectedLayerId, shaderLayers, layerId]);

  const layer = shaderLayers.find((l) => l.id === layerId) ?? shaderLayers[0];
  const docSource = layer && layer.kind.type === "shader" ? layer.kind.source : "";
  const [source, setSource] = useState(docSource);
  const sourceRef = useRef(source);
  sourceRef.current = source;
  const lastSent = useRef<string | null>(null);
  const [check, setCheck] = useState<CheckState>({ state: "idle", message: "" });
  const gutterRef = useRef<HTMLDivElement>(null);
  const areaRef = useRef<HTMLTextAreaElement>(null);

  // Load the selected layer's source, and follow external edits (undo/redo).
  useEffect(() => {
    if (docSource !== sourceRef.current && docSource !== lastSent.current) {
      setSource(docSource);
      lastSent.current = null;
      setCheck({ state: "idle", message: "" });
    }
  }, [docSource, layer?.id]);

  // A validation result belongs to the layer it was run on.
  useEffect(() => {
    setCheck({ state: "idle", message: "" });
  }, [layer?.id]);

  // Debounced apply + validation while typing.
  useEffect(() => {
    if (!layer) return;
    if (source === docSource) {
      if (check.state === "idle") {
        setCheck({ state: "checking", message: "" });
        api
          .validateShader(source)
          .then(() => setCheck({ state: "ok", message: "Shader is valid." }))
          .catch((e) => setCheck({ state: "err", message: errorText(e) }));
      }
      return;
    }
    const applyTimer = window.setTimeout(() => {
      lastSent.current = source;
      mutate((d) => {
        const l = d.layers.find((x) => x.id === layer.id);
        if (l && l.kind.type === "shader") l.kind.source = source;
      }, `code-${layer.id}`);
    }, 180);
    const checkTimer = window.setTimeout(() => {
      setCheck({ state: "checking", message: "" });
      api
        .validateShader(source)
        .then(() => setCheck({ state: "ok", message: "Shader is valid." }))
        .catch((e) => setCheck({ state: "err", message: errorText(e) }));
    }, 320);
    return () => {
      window.clearTimeout(applyTimer);
      window.clearTimeout(checkTimer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [source, layer?.id]);

  if (!layer) {
    return (
      <div className="code-pane">
        <div className="card" style={{ textAlign: "center", padding: "30px 20px" }}>
          <div style={{ fontFamily: "var(--font-display)", fontSize: 18, fontWeight: 600 }}>No shader layer yet</div>
          <p className="sub" style={{ margin: "6px auto 0" }}>
            Add a shader layer from the Layers tab to write custom WGSL for this wallpaper.
          </p>
        </div>
      </div>
    );
  }

  const lineCount = source.split("\n").length;

  const validateNow = () => {
    setCheck({ state: "checking", message: "" });
    api
      .validateShader(source)
      .then(() => {
        setCheck({ state: "ok", message: "Shader is valid." });
        onToast("ok", "Shader compiled cleanly.");
      })
      .catch((e) => {
        setCheck({ state: "err", message: errorText(e) });
        onToast("error", "Shader has errors. See the message below the editor.");
      });
  };

  return (
    <div className="code-pane">
      <div className="code-bar">
        <span className="insp-title">WGSL shader</span>
        <select className="select" style={{ width: 170 }} value={layer.id} onChange={(e) => setLayerId(e.target.value)}>
          {shaderLayers.map((l) => (
            <option key={l.id} value={l.id}>
              {l.name} ({l.id})
            </option>
          ))}
        </select>
        <span className="pill">
          {lineCount} lines · {source.length} chars
        </span>
        <span className="spacer" />
        <span className={`pill ${check.state === "ok" ? "mint" : check.state === "err" ? "danger" : ""}`}>
          {check.state === "checking" ? "Checking…" : check.state === "ok" ? "Valid" : check.state === "err" ? "Error" : "Idle"}
        </span>
        <button className="btn small" onClick={validateNow}>
          <Icon name="check" size={13} /> Validate
        </button>
      </div>

      <div className="code-area">
        <div className="code-gutter" ref={gutterRef}>
          {Array.from({ length: lineCount }, (_, i) => i + 1).join("\n")}
        </div>
        <textarea
          ref={areaRef}
          spellCheck={false}
          value={source}
          onChange={(e) => setSource(e.target.value)}
          onScroll={(e) => {
            if (gutterRef.current) gutterRef.current.scrollTop = e.currentTarget.scrollTop;
          }}
          onKeyDown={(e) => {
            if (e.key === "Tab") {
              e.preventDefault();
              const el = e.currentTarget;
              const start = el.selectionStart;
              const end = el.selectionEnd;
              const next = source.slice(0, start) + "    " + source.slice(end);
              setSource(next);
              requestAnimationFrame(() => {
                el.selectionStart = el.selectionEnd = start + 4;
              });
            }
          }}
        />
      </div>

      {check.state === "err" && <div className="code-status err">{check.message}</div>}
      {check.state === "ok" && <div className="code-status ok">Shader is valid. Changes apply to the preview automatically.</div>}

      <div className="code-ref">
        <strong style={{ color: "var(--muted)" }}>Entry point:</strong> @fragment fn fs_main(@location(0) uv: vec2&lt;f32&gt;) -&gt; @location(0) vec4&lt;f32&gt; ·{" "}
        <strong style={{ color: "var(--muted)" }}>Uniforms:</strong> u.time.x · u.audio_a (level, bass, mid, treble) · u.audio_b (beat, beat_phase, bass_pulse, energy) · u.controls (intensity, speed, pulse, energy) · u.extra (hue, glow, warp, reveal) · u.palette0..3 ·{" "}
        <strong style={{ color: "var(--muted)" }}>Helpers:</strong> sonora_band(i) · sonora_scene_uv(uv) · sonora_fbm(p) · sonora_noise(p) · sonora_hash(p) · sonora_hsv(h,s,v) · sonora_finish(col)
      </div>
    </div>
  );
}

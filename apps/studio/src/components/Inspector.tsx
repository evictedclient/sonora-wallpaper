import { useEffect, useRef, useState } from "react";
import {
  LAYER_SLOTS,
  NODE_BY_KIND,
  POST_SLOTS,
  slotLabel,
} from "../nodeCatalog";
import type { Layer, ParamValue, PreviewFrame, WallpaperDoc } from "../types";
import { Icon } from "./Icons";

function formatNum(v: number) {
  if (!Number.isFinite(v)) return "0";
  return String(Math.round(v * 1000) / 1000);
}

function NumberInput({
  value,
  onChange,
  step = 0.01,
  min,
  max,
  className = "input mono",
}: {
  value: number;
  onChange: (v: number) => void;
  step?: number;
  min?: number;
  max?: number;
  className?: string;
}) {
  const [text, setText] = useState(formatNum(value));
  const [focused, setFocused] = useState(false);
  useEffect(() => {
    if (!focused) setText(formatNum(value));
  }, [value, focused]);
  const clamp = (v: number) => {
    let out = v;
    if (min !== undefined) out = Math.max(min, out);
    if (max !== undefined) out = Math.min(max, out);
    return out;
  };
  return (
    <input
      className={className}
      type="number"
      step={step}
      value={text}
      onFocus={() => setFocused(true)}
      onBlur={() => {
        setFocused(false);
        const v = parseFloat(text);
        if (Number.isFinite(v)) onChange(clamp(v));
        else setText(formatNum(value));
      }}
      onChange={(e) => {
        setText(e.target.value);
        const v = parseFloat(e.target.value);
        if (Number.isFinite(v)) onChange(clamp(v));
      }}
    />
  );
}

function ColorSpecField({
  value,
  onChange,
  placeholder,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
}) {
  const isHex = /^#[0-9a-fA-F]{6}$/.test(value);
  return (
    <div className="color-spec-row">
      <input
        type="color"
        value={isHex ? value : "#7de3d4"}
        onChange={(e) => onChange(e.target.value)}
        title="Pick a colour"
      />
      <input
        className="input mono"
        value={value}
        placeholder={placeholder ?? "#rrggbb or param:key"}
        onChange={(e) => onChange(e.target.value)}
      />
    </div>
  );
}

function Slider({
  label,
  value,
  min,
  max,
  step,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (v: number) => void;
}) {
  const pct = Math.max(0, Math.min(100, ((value - min) / (max - min)) * 100));
  return (
    <div className="slider-row">
      <span className="slider-label">{label}</span>
      <span className="slider-value">{formatNum(value)}</span>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        style={{ ["--fill" as string]: `${pct}%` }}
        onChange={(e) => onChange(parseFloat(e.target.value))}
      />
    </div>
  );
}

interface Props {
  doc: WallpaperDoc;
  selectedLayerId: string | null;
  selectedNodeId: string | null;
  frame: PreviewFrame | null;
  mutate: (fn: (draft: WallpaperDoc) => void, coalesceKey?: string) => void;
  onSelectLayer: (id: string | null) => void;
  onSelectNode: (id: string | null) => void;
  onEditShader: (layerId: string) => void;
  onReplaceImage: (layerId: string, file: File) => void;
  onToast: (kind: "ok" | "error" | "info", text: string) => void;
}

const DEFAULT_SLOT_VALUES: Record<string, number> = {
  intensity: 0.6,
  speed: 0.5,
  pulse: 0,
  energy: 0.5,
  hue: 0,
  glow: 0.6,
  warp: 0.35,
  reveal: 1,
  bloom: 0.7,
  vignette: 0.3,
  exposure: 1,
  grain: 0.03,
  chromatic: 0.06,
  saturation: 1.05,
};

export function Inspector({
  doc,
  selectedLayerId,
  selectedNodeId,
  frame,
  mutate,
  onSelectLayer,
  onSelectNode,
  onEditShader,
  onReplaceImage,
  onToast,
}: Props) {
  const node = selectedNodeId ? doc.graph.nodes.find((n) => n.id === selectedNodeId) ?? null : null;
  const layer = !node && selectedLayerId ? doc.layers.find((l) => l.id === selectedLayerId) ?? null : null;
  const [newKind, setNewKind] = useState<"layer" | "post">("layer");
  const [newLayer, setNewLayer] = useState(doc.layers[0]?.id ?? "");
  const [newProp, setNewProp] = useState<string>("intensity");
  const imageInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!doc.layers.some((l) => l.id === newLayer)) {
      setNewLayer(doc.layers[0]?.id ?? "");
    }
  }, [doc.layers, newLayer]);

  const updateNodeParam = (nodeId: string, key: string, value: ParamValue) => {
    mutate((d) => {
      const n = d.graph.nodes.find((x) => x.id === nodeId);
      if (n) n.params[key] = value;
    }, `node-${nodeId}-${key}`);
  };

  const updateLayer = (layerId: string, fn: (l: Layer) => void, key?: string) => {
    mutate((d) => {
      const l = d.layers.find((x) => x.id === layerId);
      if (l) fn(l);
    }, key);
  };

  const addOutput = () => {
    const slot = newKind === "layer" ? `layer:${newLayer}:${newProp}` : `post:${newProp}`;
    if (doc.graph.outputs.some((o) => o.slot === slot)) {
      onToast("error", `An output for ${slotLabel(slot)} already exists.`);
      return;
    }
    mutate((d) => {
      const used = new Set(d.graph.outputs.map((o) => o.id));
      let n = d.graph.outputs.length + 1;
      while (used.has(`o${n}`)) n += 1;
      d.graph.outputs.push({
        id: `o${n}`,
        slot,
        label: newKind === "layer" ? `${newLayer} · ${newProp}` : `Post · ${newProp}`,
        default: DEFAULT_SLOT_VALUES[newProp] ?? 0.5,
        node: null,
      });
    });
    onToast("ok", `Added output ${slotLabel(slot)}. Bind a node to drive it.`);
  };

  return (
    <div className="panel-scroll" style={{ padding: 0 }}>
      {node ? (
        <NodeSection
          doc={doc}
          node={node}
          value={frame?.node_values[node.id]}
          onChange={(key, value) => updateNodeParam(node.id, key, value)}
          onLabel={(label) =>
            mutate((d) => {
              const n = d.graph.nodes.find((x) => x.id === node.id);
              if (n) n.label = label;
            }, `node-label-${node.id}`)
          }
          onDelete={() => {
            mutate((d) => {
              d.graph.nodes = d.graph.nodes.filter((n) => n.id !== node.id);
              d.graph.edges = d.graph.edges.filter((e) => e.from !== node.id && e.to !== node.id);
              for (const o of d.graph.outputs) if (o.node === node.id) o.node = null;
            });
            onSelectNode(null);
          }}
        />
      ) : layer ? (
        <LayerSection
          doc={doc}
          layer={layer}
          imageInput={imageInput}
          onUpdate={(fn, key) => updateLayer(layer.id, fn, key)}
          onEditShader={() => onEditShader(layer.id)}
          onReplaceImage={(file) => onReplaceImage(layer.id, file)}
          onDelete={() => {
            if (doc.layers.length <= 1) {
              onToast("error", "A wallpaper needs at least one layer.");
              return;
            }
            mutate((d) => {
              d.layers = d.layers.filter((l) => l.id !== layer.id);
              d.graph.edges = d.graph.edges.filter((e) => {
                const from = d.graph.nodes.find((n) => n.id === e.from);
                return !!from;
              });
              d.graph.outputs = d.graph.outputs.filter((o) => !o.slot.startsWith(`layer:${layer.id}:`));
              d.timeline.tracks = d.timeline.tracks.filter((t) => !t.target.startsWith(`layer:${layer.id}:`));
            });
            onSelectLayer(null);
          }}
        />
      ) : (
        <div className="inspector-section">
          <div className="insp-head">
            <span className="insp-title">Wallpaper</span>
            <span className="pill">{doc.id}</span>
          </div>
          <div className="form-stack">
            <div className="field">
              <label>Name</label>
              <input
                className="input"
                value={doc.name}
                maxLength={80}
                onChange={(e) => mutate((d) => void (d.name = e.target.value), "meta-name")}
              />
            </div>
            <div className="form-grid">
              <div className="field">
                <label>Author</label>
                <input
                  className="input"
                  value={doc.author}
                  maxLength={60}
                  onChange={(e) => mutate((d) => void (d.author = e.target.value), "meta-author")}
                />
              </div>
              <div className="field">
                <label>Version</label>
                <input
                  className="input mono"
                  value={doc.version}
                  onChange={(e) => mutate((d) => void (d.version = e.target.value), "meta-version")}
                />
              </div>
            </div>
            <div className="field">
              <label>Description</label>
              <textarea
                className="textarea"
                rows={4}
                value={doc.description}
                maxLength={600}
                onChange={(e) => mutate((d) => void (d.description = e.target.value), "meta-desc")}
              />
            </div>
            <div className="field">
              <label>Accent colour</label>
              <ColorSpecField
                value={doc.accent}
                onChange={(v) => mutate((d) => void (d.accent = v), "meta-accent")}
              />
            </div>
            <div className="field">
              <label>Tags (comma separated)</label>
              <input
                className="input"
                value={doc.tags.join(", ")}
                onChange={(e) =>
                  mutate(
                    (d) =>
                      void (d.tags = e.target.value
                        .split(",")
                        .map((t) => t.trim())
                        .filter(Boolean)),
                    "meta-tags",
                  )
                }
              />
            </div>
            <div className="empty-note">
              Select a layer or a node to edit it. Drag from an output socket to an input socket in the graph to connect audio to visuals.
            </div>
          </div>
        </div>
      )}

      <div className="inspector-section">
        <div className="insp-head">
          <span className="insp-title">Graph outputs</span>
          <span className="pill">{doc.graph.outputs.length}</span>
        </div>
        {doc.graph.outputs.length === 0 && (
          <div className="empty-note">
            No outputs yet. Add one below and bind a node so audio can drive a layer or post effect.
          </div>
        )}
        {doc.graph.outputs.map((out) => {
          const live = frame?.slots[out.slot];
          return (
            <div className="output-row" key={out.id}>
              <div className="or-top">
                <span className="or-slot" title={out.slot}>
                  {slotLabel(out.slot)}
                </span>
                <span className="pill mint" title="Live value">
                  {live === undefined ? "—" : live.toFixed(2)}
                </span>
                <button
                  className="icon-btn"
                  title="Remove output"
                  onClick={() => {
                    mutate((d) => {
                      d.graph.outputs = d.graph.outputs.filter((o) => o.id !== out.id);
                    });
                  }}
                >
                  <Icon name="x" size={13} />
                </button>
              </div>
              <div className="or-grid">
                <select
                  className="select"
                  value={out.node ?? ""}
                  onChange={(e) => {
                    const v = e.target.value || null;
                    mutate((d) => {
                      const o = d.graph.outputs.find((x) => x.id === out.id);
                      if (o) o.node = v;
                    });
                  }}
                >
                  <option value="">— default value —</option>
                  {doc.graph.nodes.map((n) => (
                    <option key={n.id} value={n.id}>
                      {n.label || NODE_BY_KIND[n.kind]?.title || n.kind} ({n.id})
                    </option>
                  ))}
                </select>
                <NumberInput
                  value={out.default}
                  step={0.01}
                  className="input mono"
                  onChange={(v) =>
                    mutate((d) => {
                      const o = d.graph.outputs.find((x) => x.id === out.id);
                      if (o) o.default = v;
                    }, `out-default-${out.id}`)
                  }
                />
                <span />
              </div>
            </div>
          );
        })}

        <div className="form-stack" style={{ marginTop: 10 }}>
          <div className="form-grid">
            <div className="field">
              <label>Target</label>
              <select
                className="select"
                value={newKind}
                onChange={(e) => {
                  const k = e.target.value as "layer" | "post";
                  setNewKind(k);
                  setNewProp(k === "layer" ? "intensity" : "bloom");
                }}
              >
                <option value="layer">Layer slot</option>
                <option value="post">Post effect</option>
              </select>
            </div>
            {newKind === "layer" ? (
              <div className="field">
                <label>Layer</label>
                <select className="select" value={newLayer} onChange={(e) => setNewLayer(e.target.value)}>
                  {doc.layers.map((l) => (
                    <option key={l.id} value={l.id}>
                      {l.name}
                    </option>
                  ))}
                </select>
              </div>
            ) : (
              <div className="field">
                <label>&nbsp;</label>
                <div className="empty-note" style={{ padding: "7px 2px" }}>
                  Global post-processing
                </div>
              </div>
            )}
          </div>
          <div style={{ display: "flex", gap: 7 }}>
            <select className="select" value={newProp} onChange={(e) => setNewProp(e.target.value)}>
              {(newKind === "layer" ? LAYER_SLOTS : POST_SLOTS).map((s) => (
                <option key={s} value={s}>
                  {s}
                </option>
              ))}
            </select>
            <button className="btn small primary" onClick={addOutput} style={{ flex: "none" }}>
              <Icon name="plus" size={13} /> Add
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function NodeSection({
  doc,
  node,
  value,
  onChange,
  onLabel,
  onDelete,
}: {
  doc: WallpaperDoc;
  node: WallpaperDoc["graph"]["nodes"][number];
  value: number | undefined;
  onChange: (key: string, value: ParamValue) => void;
  onLabel: (label: string) => void;
  onDelete: () => void;
}) {
  const spec = NODE_BY_KIND[node.kind];
  const numericParams = doc.parameters.filter((p) => p.spec.type === "number");
  return (
    <div className="inspector-section">
      <div className="insp-head">
        <span className="insp-title">Node · {spec?.category ?? "Unknown"}</span>
        <button className="icon-btn" title="Delete node" onClick={onDelete}>
          <Icon name="trash" size={14} />
        </button>
      </div>
      <div className="form-stack">
        <div className="field">
          <label>Label</label>
          <input
            className="input"
            value={node.label}
            placeholder={spec?.title ?? node.kind}
            maxLength={48}
            onChange={(e) => onLabel(e.target.value)}
          />
        </div>
        <div style={{ display: "flex", gap: 6, alignItems: "center", flexWrap: "wrap" }}>
          <span className="pill lilac">{node.kind}</span>
          <span className="pill mint">live {value === undefined ? "—" : value.toFixed(3)}</span>
          <span className="pill">id {node.id}</span>
        </div>
        {spec && <div className="empty-note" style={{ paddingTop: 0 }}>{spec.summary}</div>}
        {spec?.params.map((field) => {
          const current = node.params[field.key];
          if (field.kind === "select") {
            return (
              <div className="field" key={field.key}>
                <label>{field.label}</label>
                <select
                  className="select"
                  value={typeof current === "string" ? current : String(field.default ?? "")}
                  onChange={(e) => onChange(field.key, e.target.value)}
                >
                  {(field.options ?? []).map((o) => (
                    <option key={o} value={o}>
                      {o}
                    </option>
                  ))}
                </select>
              </div>
            );
          }
          if (field.kind === "param_key") {
            return (
              <div className="field" key={field.key}>
                <label>{field.label}</label>
                <select
                  className="select"
                  value={typeof current === "string" ? current : ""}
                  onChange={(e) => onChange(field.key, e.target.value)}
                >
                  <option value="">— choose a number parameter —</option>
                  {numericParams.map((p) => (
                    <option key={p.key} value={p.key}>
                      {p.label} ({p.key})
                    </option>
                  ))}
                </select>
                {numericParams.length === 0 && (
                  <div className="empty-note">Add a number parameter in the Params tab first.</div>
                )}
              </div>
            );
          }
          if (field.kind === "text") {
            return (
              <div className="field" key={field.key}>
                <label>{field.label}</label>
                <input
                  className="input"
                  value={typeof current === "string" ? current : ""}
                  onChange={(e) => onChange(field.key, e.target.value)}
                />
              </div>
            );
          }
          const num = typeof current === "number" ? current : Number(field.default ?? 0);
          return (
            <div className="field" key={field.key}>
              <label>{field.label}</label>
              <NumberInput
                value={num}
                step={field.step ?? 0.01}
                min={field.min}
                max={field.max}
                onChange={(v) => onChange(field.key, v)}
              />
            </div>
          );
        })}
        {spec && spec.params.length === 0 && (
          <div className="empty-note">This node has no settings. Wire its output to a math node or graph output.</div>
        )}
      </div>
    </div>
  );
}

function LayerSection({
  doc,
  layer,
  imageInput,
  onUpdate,
  onEditShader,
  onReplaceImage,
  onDelete,
}: {
  doc: WallpaperDoc;
  layer: Layer;
  imageInput: React.RefObject<HTMLInputElement | null>;
  onUpdate: (fn: (l: Layer) => void, key?: string) => void;
  onEditShader: () => void;
  onReplaceImage: (file: File) => void;
  onDelete: () => void;
}) {
  const kindLabel = layer.kind.type === "shader" ? "WGSL shader" : layer.kind.type === "particles" ? "Particle system" : "Image";
  const colorParams = doc.parameters.filter((p) => p.spec.type === "color");
  return (
    <>
      <div className="inspector-section">
        <div className="insp-head">
          <span className="insp-title">Layer · {kindLabel}</span>
          <button className="icon-btn" title="Delete layer" onClick={onDelete}>
            <Icon name="trash" size={14} />
          </button>
        </div>
        <div className="form-stack">
          <div className="field">
            <label>Name</label>
            <input
              className="input"
              value={layer.name}
              maxLength={48}
              onChange={(e) => onUpdate((l) => void (l.name = e.target.value), `layer-name-${layer.id}`)}
            />
          </div>
          <div className="form-grid">
            <div className="field">
              <label>Blend mode</label>
              <select
                className="select"
                value={layer.blend}
                onChange={(e) => onUpdate((l) => void (l.blend = e.target.value as Layer["blend"]))}
              >
                <option value="alpha">Alpha</option>
                <option value="additive">Additive</option>
                <option value="screen">Screen</option>
              </select>
            </div>
            <div className="field">
              <label>Layer id</label>
              <input className="input mono" value={layer.id} disabled />
            </div>
          </div>
        </div>
      </div>

      <div className="inspector-section">
        <div className="insp-head">
          <span className="insp-title">Transform</span>
        </div>
        <div className="form-grid">
          <div className="field">
            <label>X offset</label>
            <NumberInput value={layer.transform.x} step={0.01} onChange={(v) => onUpdate((l) => void (l.transform.x = v), `tr-x-${layer.id}`)} />
          </div>
          <div className="field">
            <label>Y offset</label>
            <NumberInput value={layer.transform.y} step={0.01} onChange={(v) => onUpdate((l) => void (l.transform.y = v), `tr-y-${layer.id}`)} />
          </div>
          <div className="field">
            <label>Scale</label>
            <NumberInput value={layer.transform.scale} step={0.01} min={0.05} max={8} onChange={(v) => onUpdate((l) => void (l.transform.scale = v), `tr-s-${layer.id}`)} />
          </div>
          <div className="field">
            <label>Rotation (rad)</label>
            <NumberInput value={layer.transform.rotation} step={0.01} onChange={(v) => onUpdate((l) => void (l.transform.rotation = v), `tr-r-${layer.id}`)} />
          </div>
          <div className="field">
            <label>Opacity</label>
            <NumberInput value={layer.transform.opacity} step={0.01} min={0} max={1} onChange={(v) => onUpdate((l) => void (l.transform.opacity = v), `tr-o-${layer.id}`)} />
          </div>
        </div>
      </div>

      <div className="inspector-section">
        <div className="insp-head">
          <span className="insp-title">Palette</span>
          <span className="pill">4 slots</span>
        </div>
        <div className="form-stack">
          {layer.palette.map((spec, i) => (
            <div className="field" key={i}>
              <label>
                {["Background", "Primary", "Secondary", "Accent"][i]} · slot {i}
              </label>
              <ColorSpecField
                value={spec}
                onChange={(v) => onUpdate((l) => void (l.palette[i] = v), `pal-${layer.id}-${i}`)}
              />
            </div>
          ))}
          {colorParams.length > 0 && (
            <div className="empty-note" style={{ paddingTop: 0 }}>
              Tip: use <span style={{ fontFamily: "var(--font-mono)" }}>param:{colorParams[0].key}</span> to link a slot to a colour setting.
            </div>
          )}
        </div>
      </div>

      <div className="inspector-section">
        <div className="insp-head">
          <span className="insp-title">{kindLabel} settings</span>
        </div>
        {layer.kind.type === "shader" && (
          <div className="form-stack">
            <div className="empty-note" style={{ paddingTop: 0 }}>
              {layer.kind.source.split("\n").length} lines · {layer.kind.source.length} characters. The fragment entry point is{" "}
              <span style={{ fontFamily: "var(--font-mono)" }}>fs_main</span>.
            </div>
            <button className="btn small" onClick={onEditShader}>
              <Icon name="code" size={14} /> Open shader editor
            </button>
          </div>
        )}
        {layer.kind.type === "particles" && (
          <div className="form-stack">
            <div className="form-grid">
              <div className="field">
                <label>Particles</label>
                <NumberInput
                  value={layer.kind.count}
                  step={1}
                  min={8}
                  max={4096}
                  onChange={(v) => onUpdate((l) => { if (l.kind.type === "particles") l.kind.count = Math.round(v); }, `pt-count-${layer.id}`)}
                />
              </div>
              <div className="field">
                <label>Size</label>
                <NumberInput
                  value={layer.kind.size}
                  step={0.05}
                  min={0.05}
                  max={8}
                  onChange={(v) => onUpdate((l) => { if (l.kind.type === "particles") l.kind.size = v; }, `pt-size-${layer.id}`)}
                />
              </div>
              <div className="field">
                <label>Speed</label>
                <NumberInput
                  value={layer.kind.speed}
                  step={0.05}
                  min={0}
                  max={8}
                  onChange={(v) => onUpdate((l) => { if (l.kind.type === "particles") l.kind.speed = v; }, `pt-speed-${layer.id}`)}
                />
              </div>
              <div className="field">
                <label>Drift</label>
                <NumberInput
                  value={layer.kind.drift}
                  step={0.05}
                  min={-4}
                  max={4}
                  onChange={(v) => onUpdate((l) => { if (l.kind.type === "particles") l.kind.drift = v; }, `pt-drift-${layer.id}`)}
                />
              </div>
              <div className="field">
                <label>Turbulence</label>
                <NumberInput
                  value={layer.kind.turbulence}
                  step={0.05}
                  min={0}
                  max={8}
                  onChange={(v) => onUpdate((l) => { if (l.kind.type === "particles") l.kind.turbulence = v; }, `pt-turb-${layer.id}`)}
                />
              </div>
            </div>
            <div className="field">
              <label>Colour A</label>
              <ColorSpecField
                value={layer.kind.color_a}
                onChange={(v) => onUpdate((l) => { if (l.kind.type === "particles") l.kind.color_a = v; }, `pt-ca-${layer.id}`)}
              />
            </div>
            <div className="field">
              <label>Colour B</label>
              <ColorSpecField
                value={layer.kind.color_b}
                onChange={(v) => onUpdate((l) => { if (l.kind.type === "particles") l.kind.color_b = v; }, `pt-cb-${layer.id}`)}
              />
            </div>
          </div>
        )}
        {layer.kind.type === "image" && (
          <div className="form-stack">
            <div className="field">
              <label>Asset</label>
              <input className="input mono" value={layer.kind.asset} disabled />
            </div>
            <input
              ref={imageInput}
              type="file"
              accept="image/png,image/jpeg"
              style={{ display: "none" }}
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) onReplaceImage(file);
                e.target.value = "";
              }}
            />
            <button className="btn small" onClick={() => imageInput.current?.click()}>
              <Icon name="image" size={14} /> Replace image…
            </button>
            <div className="empty-note" style={{ paddingTop: 0 }}>
              PNG or JPEG up to 16 MB. Images are cover-fitted and can be transformed, tinted by the graph and blended like any other layer.
            </div>
          </div>
        )}
      </div>
    </>
  );
}

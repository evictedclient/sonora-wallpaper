import { useState } from "react";
import { POST_SLOTS, TIMELINE_LAYER_PROPS } from "../nodeCatalog";
import type { WallpaperDoc } from "../types";
import { Icon } from "./Icons";

interface Props {
  doc: WallpaperDoc;
  selectedLayerId: string | null;
  mutate: (fn: (draft: WallpaperDoc) => void, coalesceKey?: string) => void;
  onToast: (kind: "ok" | "error" | "info", text: string) => void;
}

function defaultTrackValue(doc: WallpaperDoc, kind: "layer" | "post", prop: string): number {
  if (kind === "layer") {
    if (prop === "scale") return 1;
    if (prop === "opacity") return 1;
    return 0;
  }
  const post = doc.post as unknown as Record<string, number>;
  return post[prop] ?? 0;
}

export function TimelineEditor({ doc, selectedLayerId, mutate, onToast }: Props) {
  const [kind, setKind] = useState<"layer" | "post">("layer");
  const [layerId, setLayerId] = useState(selectedLayerId ?? doc.layers[0]?.id ?? "");
  const [prop, setProp] = useState<string>("scale");

  const effectiveLayer = doc.layers.some((l) => l.id === layerId) ? layerId : doc.layers[0]?.id ?? "";

  const addTrack = () => {
    const target = kind === "layer" ? `layer:${effectiveLayer}:${prop}` : `post:${prop}`;
    if (doc.timeline.tracks.some((t) => t.target === target)) {
      onToast("error", `A track for ${target} already exists.`);
      return;
    }
    const value = defaultTrackValue(doc, kind, prop);
    mutate((d) => {
      const used = new Set(d.timeline.tracks.map((t) => t.id));
      let n = d.timeline.tracks.length + 1;
      while (used.has(`t${n}`)) n += 1;
      d.timeline.tracks.push({
        id: `t${n}`,
        target,
        label: kind === "layer" ? `${effectiveLayer} · ${prop}` : `Post · ${prop}`,
        keys: [
          { t: 0, value },
          { t: d.timeline.duration, value },
        ],
      });
    });
    onToast("ok", `Added timeline track for ${target}.`);
  };

  return (
    <div className="timeline-editor">
      <div className="tl-toolbar">
        <span className="insp-title">Timeline</span>
        <span className="pill">loops automatically</span>
        <div style={{ display: "flex", alignItems: "center", gap: 8, marginLeft: "auto" }}>
          <span className="field-label">Duration (s)</span>
          <input
            className="input mono"
            style={{ width: 86 }}
            type="number"
            min={1}
            max={600}
            step={1}
            value={doc.timeline.duration}
            onChange={(e) => {
              const v = parseFloat(e.target.value);
              if (!Number.isFinite(v)) return;
              const duration = Math.min(600, Math.max(1, v));
              mutate((d) => {
                d.timeline.duration = duration;
                for (const track of d.timeline.tracks) {
                  for (const key of track.keys) key.t = Math.min(duration, Math.max(0, key.t));
                }
              }, "tl-duration");
            }}
          />
        </div>
      </div>

      {doc.timeline.tracks.length === 0 && (
        <div className="card" style={{ textAlign: "center", padding: "26px 20px", marginBottom: 14 }}>
          <div style={{ fontFamily: "var(--font-display)", fontSize: 18, fontWeight: 600 }}>No timeline tracks yet</div>
          <p className="sub" style={{ margin: "6px auto 0" }}>
            Keyframes add slow motion on top of the audio-reactive graph — breathing scale, drifting rotation, fades or post-effect swells.
          </p>
        </div>
      )}

      {doc.timeline.tracks.map((track) => {
        const duration = Math.max(0.001, doc.timeline.duration);
        const values = track.keys.map((k) => k.value);
        const minV = Math.min(...values);
        const maxV = Math.max(...values);
        const span = Math.abs(maxV - minV) < 1e-4 ? 1 : maxV - minV;
        const points = track.keys
          .slice()
          .sort((a, b) => a.t - b.t)
          .map((k) => {
            const x = Math.max(0, Math.min(100, (k.t / duration) * 100));
            const y = 28 - ((k.value - minV) / span) * 22;
            return `${x},${y}`;
          })
          .join(" ");
        return (
          <div className="tl-track" key={track.id}>
            <div className="tl-track-head">
              <span className="tl-target">{track.target}</span>
              <input
                className="input"
                style={{ width: 170, padding: "4px 8px", fontSize: 12 }}
                value={track.label}
                placeholder="Track label"
                onChange={(e) =>
                  mutate((d) => {
                    const t = d.timeline.tracks.find((x) => x.id === track.id);
                    if (t) t.label = e.target.value;
                  }, `tl-label-${track.id}`)
                }
              />
              <button
                className="icon-btn"
                title="Delete track"
                onClick={() =>
                  mutate((d) => {
                    d.timeline.tracks = d.timeline.tracks.filter((t) => t.id !== track.id);
                  })
                }
              >
                <Icon name="trash" size={14} />
              </button>
            </div>
            <div className="tl-strip">
              <svg viewBox="0 0 100 34" preserveAspectRatio="none">
                <line x1="0" y1="28" x2="100" y2="28" stroke="rgba(255,255,255,0.08)" strokeWidth="1" vectorEffect="non-scaling-stroke" />
                {track.keys.length > 1 && (
                  <polyline
                    points={points}
                    fill="none"
                    stroke="var(--solar)"
                    strokeWidth="2"
                    vectorEffect="non-scaling-stroke"
                    strokeLinejoin="round"
                  />
                )}
                {track.keys.map((k, i) => {
                  const x = Math.max(0, Math.min(100, (k.t / duration) * 100));
                  const y = 28 - ((k.value - minV) / span) * 22;
                  return <circle key={i} cx={x} cy={y} r={1.4} fill="#fff3dd" stroke="var(--solar)" strokeWidth="1" vectorEffect="non-scaling-stroke" />;
                })}
              </svg>
            </div>
            {track.keys.map((key, i) => (
              <div className="tl-key" key={i}>
                <input
                  className="input mono"
                  type="number"
                  step={0.1}
                  min={0}
                  max={duration}
                  value={key.t}
                  title="Time (seconds)"
                  onChange={(e) => {
                    const v = parseFloat(e.target.value);
                    if (!Number.isFinite(v)) return;
                    mutate((d) => {
                      const t = d.timeline.tracks.find((x) => x.id === track.id);
                      if (t && t.keys[i]) t.keys[i].t = Math.min(d.timeline.duration, Math.max(0, v));
                    }, `tl-key-t-${track.id}-${i}`);
                  }}
                />
                <input
                  className="input mono"
                  type="number"
                  step={0.01}
                  value={key.value}
                  title="Value"
                  onChange={(e) => {
                    const v = parseFloat(e.target.value);
                    if (!Number.isFinite(v)) return;
                    mutate((d) => {
                      const t = d.timeline.tracks.find((x) => x.id === track.id);
                      if (t && t.keys[i]) t.keys[i].value = v;
                    }, `tl-key-v-${track.id}-${i}`);
                  }}
                />
                <button
                  className="icon-btn"
                  title="Delete keyframe"
                  disabled={track.keys.length <= 1}
                  onClick={() =>
                    mutate((d) => {
                      const t = d.timeline.tracks.find((x) => x.id === track.id);
                      if (t) t.keys.splice(i, 1);
                    })
                  }
                >
                  <Icon name="x" size={13} />
                </button>
              </div>
            ))}
            <button
              className="btn small ghost"
              style={{ marginTop: 7 }}
              onClick={() =>
                mutate((d) => {
                  const t = d.timeline.tracks.find((x) => x.id === track.id);
                  if (!t) return;
                  const last = t.keys[t.keys.length - 1];
                  const nextT = last ? Math.min(d.timeline.duration, last.t + 1) : 0;
                  t.keys.push({ t: nextT, value: last ? last.value : 0 });
                })
              }
            >
              <Icon name="plus" size={13} /> Add keyframe
            </button>
          </div>
        );
      })}

      <div className="tl-add-track">
        <span className="insp-title">New track</span>
        <select
          className="select"
          style={{ width: 110 }}
          value={kind}
          onChange={(e) => {
            const k = e.target.value as "layer" | "post";
            setKind(k);
            setProp(k === "layer" ? "scale" : "bloom");
          }}
        >
          <option value="layer">Layer</option>
          <option value="post">Post effect</option>
        </select>
        {kind === "layer" && (
          <select className="select" style={{ width: 150 }} value={effectiveLayer} onChange={(e) => setLayerId(e.target.value)}>
            {doc.layers.map((l) => (
              <option key={l.id} value={l.id}>
                {l.name}
              </option>
            ))}
          </select>
        )}
        <select className="select" style={{ width: 130 }} value={prop} onChange={(e) => setProp(e.target.value)}>
          {(kind === "layer" ? TIMELINE_LAYER_PROPS : POST_SLOTS).map((p) => (
            <option key={p} value={p}>
              {p}
            </option>
          ))}
        </select>
        <button className="btn small primary" onClick={addTrack}>
          <Icon name="plus" size={13} /> Add track
        </button>
      </div>
    </div>
  );
}

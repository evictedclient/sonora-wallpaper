// Node palette metadata. Mirrors `NODE_SPECS` and the evaluator in
// `crates/sonora-core/src/graph.rs`.

export type NodeCategory = "Audio" | "Sources" | "Math";

export interface NodeInput {
  name: string;
  label: string;
}

export type NodeParamKind = "number" | "text" | "select" | "param_key";

export interface NodeParamField {
  key: string;
  label: string;
  kind: NodeParamKind;
  default?: number | string;
  min?: number;
  max?: number;
  step?: number;
  options?: string[];
}

export interface NodeSpec {
  kind: string;
  title: string;
  category: NodeCategory;
  summary: string;
  inputs: NodeInput[];
  params: NodeParamField[];
}

const IN_A: NodeInput[] = [{ name: "a", label: "A" }];
const IN_AB: NodeInput[] = [
  { name: "a", label: "A" },
  { name: "b", label: "B" },
];
const IN_ABT: NodeInput[] = [
  { name: "a", label: "A" },
  { name: "b", label: "B" },
  { name: "t", label: "Mix" },
];

const num = (key: string, label: string, def: number, min?: number, max?: number, step = 0.01): NodeParamField => ({
  key,
  label,
  kind: "number",
  default: def,
  min,
  max,
  step,
});

export const NODE_CATALOG: NodeSpec[] = [
  // Audio
  { kind: "audio.level", title: "Level", category: "Audio", summary: "Smoothed RMS loudness.", inputs: [], params: [] },
  { kind: "audio.bass", title: "Bass", category: "Audio", summary: "30–140 Hz energy.", inputs: [], params: [] },
  { kind: "audio.low_mid", title: "Low-mid", category: "Audio", summary: "140–400 Hz energy.", inputs: [], params: [] },
  { kind: "audio.mid", title: "Mid", category: "Audio", summary: "400–1200 Hz energy.", inputs: [], params: [] },
  { kind: "audio.high_mid", title: "High-mid", category: "Audio", summary: "1.2–3.5 kHz energy.", inputs: [], params: [] },
  { kind: "audio.treble", title: "Treble", category: "Audio", summary: "3.5–16 kHz energy.", inputs: [], params: [] },
  { kind: "audio.beat", title: "Beat", category: "Audio", summary: "Decaying beat envelope.", inputs: [], params: [] },
  { kind: "audio.bass_pulse", title: "Bass pulse", category: "Audio", summary: "Decaying kick / bass onset envelope.", inputs: [], params: [] },
  { kind: "audio.beat_phase", title: "Beat phase", category: "Audio", summary: "0–1 position inside the beat.", inputs: [], params: [] },
  { kind: "audio.tempo", title: "Tempo", category: "Audio", summary: "Estimated BPM divided by 180.", inputs: [], params: [] },
  { kind: "audio.band", title: "Spectrum band", category: "Audio", summary: "One of 32 log-spaced bands.", inputs: [], params: [num("index", "Band index (0–31)", 0, 0, 31, 1)] },
  { kind: "audio.wave", title: "Waveform sample", category: "Audio", summary: "One of 64 waveform samples.", inputs: [], params: [num("index", "Sample index (0–63)", 0, 0, 63, 1)] },
  // Sources
  { kind: "const", title: "Constant", category: "Sources", summary: "A fixed number.", inputs: [], params: [num("value", "Value", 1, -1000, 1000, 0.01)] },
  { kind: "param", title: "Parameter", category: "Sources", summary: "A numeric wallpaper setting.", inputs: [], params: [{ key: "key", label: "Parameter", kind: "param_key" }] },
  { kind: "time", title: "Time", category: "Sources", summary: "Scene time × scale + offset.", inputs: [], params: [num("scale", "Scale", 1, -10, 10, 0.01), num("offset", "Offset", 0, -1000, 1000, 0.01)] },
  {
    kind: "oscillator",
    title: "Oscillator",
    category: "Sources",
    summary: "Free-running LFO.",
    inputs: [],
    params: [
      num("freq", "Frequency (Hz)", 0.5, 0, 20, 0.01),
      num("phase", "Phase offset", 0, -10, 10, 0.01),
      num("min", "Minimum", 0, -100, 100, 0.01),
      num("max", "Maximum", 1, -100, 100, 0.01),
      { key: "shape", label: "Shape", kind: "select", default: "sine", options: ["sine", "triangle", "saw", "square"] },
    ],
  },
  // Math
  { kind: "math.add", title: "Add", category: "Math", summary: "A + B.", inputs: IN_AB, params: [] },
  { kind: "math.sub", title: "Subtract", category: "Math", summary: "A − B.", inputs: IN_AB, params: [] },
  { kind: "math.mul", title: "Multiply", category: "Math", summary: "A × B.", inputs: IN_AB, params: [] },
  { kind: "math.div", title: "Divide", category: "Math", summary: "A ÷ B (B is never zero).", inputs: IN_AB, params: [] },
  { kind: "math.min", title: "Minimum", category: "Math", summary: "Smaller of A and B.", inputs: IN_AB, params: [] },
  { kind: "math.max", title: "Maximum", category: "Math", summary: "Larger of A and B.", inputs: IN_AB, params: [] },
  { kind: "math.pow", title: "Power", category: "Math", summary: "A raised to B.", inputs: IN_AB, params: [] },
  { kind: "math.abs", title: "Absolute", category: "Math", summary: "|A|.", inputs: IN_A, params: [] },
  { kind: "math.clamp", title: "Clamp", category: "Math", summary: "Limit A between min and max.", inputs: IN_A, params: [num("min", "Minimum", 0, -100, 100, 0.01), num("max", "Maximum", 1, -100, 100, 0.01)] },
  { kind: "math.map_range", title: "Map range", category: "Math", summary: "Remap A from one range to another.", inputs: IN_A, params: [num("in_min", "Input min", 0), num("in_max", "Input max", 1), num("out_min", "Output min", 0), num("out_max", "Output max", 1), num("clamp", "Clamp (1 = on)", 1, 0, 1, 1)] },
  { kind: "math.mix", title: "Mix", category: "Math", summary: "Blend A and B by T.", inputs: IN_ABT, params: [] },
  { kind: "math.smoothstep", title: "Smoothstep", category: "Math", summary: "Eased 0–1 ramp.", inputs: IN_A, params: [num("edge0", "Edge 0", 0), num("edge1", "Edge 1", 1)] },
  { kind: "math.step", title: "Step", category: "Math", summary: "0 below edge, 1 at or above.", inputs: IN_A, params: [num("edge", "Edge", 0.5)] },
  { kind: "math.sine", title: "Sine", category: "Math", summary: "sin(A), range −1..1.", inputs: IN_A, params: [] },
  { kind: "math.smooth", title: "Smooth", category: "Math", summary: "Attack / release envelope follower.", inputs: IN_A, params: [num("attack", "Attack (s)", 0.05, 0.001, 2, 0.005), num("release", "Release (s)", 0.25, 0.001, 4, 0.005)] },
  { kind: "math.wrap01", title: "Wrap 0–1", category: "Math", summary: "Fractional part of A.", inputs: IN_A, params: [] },
];

export const NODE_BY_KIND: Record<string, NodeSpec> = Object.fromEntries(NODE_CATALOG.map((n) => [n.kind, n]));

export const CATEGORY_COLOR: Record<NodeCategory, string> = {
  Audio: "var(--mint)",
  Sources: "var(--solar)",
  Math: "var(--lilac)",
};

export const LAYER_SLOTS = ["intensity", "speed", "pulse", "energy", "hue", "glow", "warp", "reveal"] as const;
export const POST_SLOTS = ["bloom", "vignette", "exposure", "grain", "chromatic", "saturation"] as const;
export const TIMELINE_LAYER_PROPS = ["x", "y", "scale", "rotation", "opacity"] as const;

export function slotLabel(slot: string): string {
  const parts = slot.split(":");
  if (parts[0] === "layer" && parts.length === 3) return `${parts[1]} · ${parts[2]}`;
  if (parts[0] === "post" && parts.length === 2) return `post · ${parts[1]}`;
  return slot;
}

export function defaultNodeParams(kind: string): Record<string, number | string> {
  const spec = NODE_BY_KIND[kind];
  const out: Record<string, number | string> = {};
  if (!spec) return out;
  for (const field of spec.params) {
    if (field.default !== undefined) out[field.key] = field.default;
  }
  return out;
}

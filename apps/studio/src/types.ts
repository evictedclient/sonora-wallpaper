// Types mirroring the Rust contracts in sonora-core, sonora-audio,
// sonora-desktop, sonora-runtime and the Studio backend.

export type ParamValue = number | boolean | string;

export type ParamSpec =
  | { type: "number"; default: number; min: number; max: number; step: number; unit?: string | null }
  | { type: "color"; default: string }
  | { type: "boolean"; default: boolean }
  | { type: "select"; default: string; options: string[] };

export interface ParamDef {
  key: string;
  label: string;
  description?: string | null;
  spec: ParamSpec;
}

export interface Transform {
  x: number;
  y: number;
  scale: number;
  rotation: number;
  opacity: number;
}

export type BlendMode = "alpha" | "additive" | "screen";

export type LayerKind =
  | { type: "shader"; source: string }
  | {
      type: "particles";
      count: number;
      color_a: string;
      color_b: string;
      speed: number;
      size: number;
      drift: number;
      turbulence: number;
    }
  | { type: "image"; asset: string };

export interface Layer {
  id: string;
  name: string;
  visible: boolean;
  blend: BlendMode;
  transform: Transform;
  palette: [string, string, string, string];
  kind: LayerKind;
}

export interface PostFx {
  bloom: number;
  bloom_threshold: number;
  exposure: number;
  vignette: number;
  grain: number;
  chromatic: number;
  saturation: number;
  contrast: number;
}

export interface GraphNode {
  id: string;
  kind: string;
  label: string;
  x: number;
  y: number;
  params: Record<string, ParamValue>;
}

export interface GraphEdge {
  id: string;
  from: string;
  to: string;
  input: string;
}

export interface GraphOutput {
  id: string;
  slot: string;
  label: string;
  default: number;
  node: string | null;
}

export interface Graph {
  nodes: GraphNode[];
  edges: GraphEdge[];
  outputs: GraphOutput[];
}

export interface Keyframe {
  t: number;
  value: number;
}

export interface TimelineTrack {
  id: string;
  target: string;
  label: string;
  keys: Keyframe[];
}

export interface Timeline {
  duration: number;
  tracks: TimelineTrack[];
}

export interface WallpaperDoc {
  format: string;
  format_version: number;
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  tags: string[];
  accent: string;
  parameters: ParamDef[];
  graph: Graph;
  layers: Layer[];
  post: PostFx;
  timeline: Timeline;
}

export interface WallpaperSummary {
  id: string;
  name: string;
  description: string;
  author: string;
  version: string;
  tags: string[];
  accent: string;
  builtin: boolean;
  modified: boolean;
  layer_count: number;
  node_count: number;
  has_timeline: boolean;
  audio_reactive: boolean;
}

export interface AudioFrame {
  level: number;
  bass: number;
  low_mid: number;
  mid: number;
  high_mid: number;
  treble: number;
  beat: number;
  beat_phase: number;
  bass_pulse: number;
  tempo: number;
  energy: number;
  bands: number[];
  waveform: number[];
}

export type AudioSource = "system" | "demo";

export interface AudioSettings {
  sensitivity: number;
  smoothing: number;
  source: AudioSource;
}

export interface AudioStatus {
  source: AudioSource;
  active: boolean;
  device_name: string | null;
  sample_rate: number;
  channels: number;
  latency_ms: number;
  error: string | null;
  bpm: number;
}

export type PerformanceProfile = "quality" | "balanced" | "efficiency";

export interface Settings {
  active_wallpaper: string;
  assignments: Record<string, string>;
  overrides: Record<string, Record<string, ParamValue>>;
  profile: PerformanceProfile;
  adaptive_quality: boolean;
  pause_on_fullscreen: boolean;
  pause_when_hidden: boolean;
  pause_on_battery: boolean;
  paused: boolean;
  audio: AudioSettings;
  launch_at_startup: boolean;
}

export interface MonitorInfo {
  id: string;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scale_factor: number;
  refresh_hz: number;
  primary: boolean;
}

export interface MonitorStatus {
  monitor: string;
  name: string;
  wallpaper: string;
  wallpaper_name: string;
  fps: number;
  width: number;
  height: number;
  paused: string;
}

export interface WorkerStatus {
  pid: number;
  updated_at_ms: number;
  running: boolean;
  gpu: string;
  profile: string;
  audio_summary: string;
  error: string | null;
  monitors: MonitorStatus[];
}

export interface WorkerInfo {
  running: boolean;
  fresh: boolean;
  status: WorkerStatus | null;
  log_tail: string[];
}

export interface Bootstrap {
  version: string;
  data_dir: string;
  wallpapers: WallpaperSummary[];
  settings: Settings;
  monitors: MonitorInfo[];
  audio_status: AudioStatus;
  autostart_enabled: boolean;
  worker: WorkerInfo;
}

export interface LoadedDoc {
  doc: WallpaperDoc;
  builtin: boolean;
  thumbnail: string | null;
  assets: Record<string, string>;
}

export interface PreviewFrame {
  jpeg: string;
  slots: Record<string, number>;
  node_values: Record<string, number>;
  audio: AudioFrame;
  width: number;
  height: number;
}

export interface ValidationInfo {
  issues: string[];
  reactive: boolean;
  outputs: GraphOutput[];
}

export type PreviewSignal = "live" | "demo" | "silent";

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

use crate::audio::AudioFrame;
use crate::model::{Graph, GraphNode, ParamMap, ParamValue};

#[derive(Debug, Error, Clone, PartialEq)]
pub enum GraphError {
    #[error("unknown node kind `{0}`")]
    UnknownKind(String),
    #[error("unknown input `{input}` for node `{node}`")]
    UnknownInput { node: String, input: String },
    #[error("graph cycle at node `{0}`")]
    Cycle(String),
    #[error("edge references missing node `{0}`")]
    MissingNode(String),
    #[error("node `{node}` needs parameter `{key}`")]
    MissingParam { node: String, key: String },
    #[error("node `{node}` parameter `{key}` must be a number")]
    BadParamType { node: String, key: String },
}

#[derive(Clone, Debug, Default)]
pub struct GraphState {
    /// Persistent per-node state, used by `math.smooth` envelope followers.
    pub values: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphEval {
    /// Value of every node this frame (shown on sockets in the editor).
    pub node_values: BTreeMap<String, f32>,
    /// Value of every graph output slot, including defaults for unbound slots.
    pub slots: BTreeMap<String, f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct InputSpec {
    pub name: &'static str,
    pub label: &'static str,
    pub default: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct NodeSpec {
    pub kind: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub inputs: &'static [InputSpec],
}

const NONE: &[InputSpec] = &[];
const IN_A: &[InputSpec] = &[InputSpec { name: "a", label: "A", default: 0.0 }];
const IN_AB: &[InputSpec] = &[
    InputSpec { name: "a", label: "A", default: 0.0 },
    InputSpec { name: "b", label: "B", default: 0.0 },
];
const IN_ABT: &[InputSpec] = &[
    InputSpec { name: "a", label: "A", default: 0.0 },
    InputSpec { name: "b", label: "B", default: 1.0 },
    InputSpec { name: "t", label: "Mix", default: 0.5 },
];

/// Every node kind the runtime understands. The editor palette mirrors this table.
pub static NODE_SPECS: &[NodeSpec] = &[
    // Audio
    NodeSpec { kind: "audio.level", title: "Level", category: "Audio", summary: "Smoothed RMS loudness.", inputs: NONE },
    NodeSpec { kind: "audio.bass", title: "Bass", category: "Audio", summary: "30–140 Hz energy.", inputs: NONE },
    NodeSpec { kind: "audio.low_mid", title: "Low-mid", category: "Audio", summary: "140–400 Hz energy.", inputs: NONE },
    NodeSpec { kind: "audio.mid", title: "Mid", category: "Audio", summary: "400–1200 Hz energy.", inputs: NONE },
    NodeSpec { kind: "audio.high_mid", title: "High-mid", category: "Audio", summary: "1.2–3.5 kHz energy.", inputs: NONE },
    NodeSpec { kind: "audio.treble", title: "Treble", category: "Audio", summary: "3.5–16 kHz energy.", inputs: NONE },
    NodeSpec { kind: "audio.beat", title: "Beat", category: "Audio", summary: "Decaying beat envelope.", inputs: NONE },
    NodeSpec { kind: "audio.bass_pulse", title: "Bass pulse", category: "Audio", summary: "Decaying kick/bass onset envelope.", inputs: NONE },
    NodeSpec { kind: "audio.beat_phase", title: "Beat phase", category: "Audio", summary: "0–1 position inside the beat.", inputs: NONE },
    NodeSpec { kind: "audio.tempo", title: "Tempo", category: "Audio", summary: "Estimated BPM divided by 180.", inputs: NONE },
    NodeSpec { kind: "audio.band", title: "Spectrum band", category: "Audio", summary: "One of 32 bands (index 0–31).", inputs: NONE },
    NodeSpec { kind: "audio.wave", title: "Waveform sample", category: "Audio", summary: "One of 64 waveform samples (index 0–63).", inputs: NONE },
    // Sources
    NodeSpec { kind: "const", title: "Constant", category: "Sources", summary: "A fixed number.", inputs: NONE },
    NodeSpec { kind: "param", title: "Parameter", category: "Sources", summary: "A numeric wallpaper setting.", inputs: NONE },
    NodeSpec { kind: "time", title: "Time", category: "Sources", summary: "Scene time × scale + offset.", inputs: NONE },
    NodeSpec { kind: "oscillator", title: "Oscillator", category: "Sources", summary: "Free-running LFO (sine, triangle, saw, square).", inputs: NONE },
    // Math
    NodeSpec { kind: "math.add", title: "Add", category: "Math", summary: "A + B.", inputs: IN_AB },
    NodeSpec { kind: "math.sub", title: "Subtract", category: "Math", summary: "A − B.", inputs: IN_AB },
    NodeSpec { kind: "math.mul", title: "Multiply", category: "Math", summary: "A × B.", inputs: IN_AB },
    NodeSpec { kind: "math.div", title: "Divide", category: "Math", summary: "A ÷ B (B is never zero).", inputs: IN_AB },
    NodeSpec { kind: "math.min", title: "Minimum", category: "Math", summary: "Smaller of A and B.", inputs: IN_AB },
    NodeSpec { kind: "math.max", title: "Maximum", category: "Math", summary: "Larger of A and B.", inputs: IN_AB },
    NodeSpec { kind: "math.pow", title: "Power", category: "Math", summary: "A raised to B.", inputs: IN_AB },
    NodeSpec { kind: "math.abs", title: "Absolute", category: "Math", summary: "|A|.", inputs: IN_A },
    NodeSpec { kind: "math.clamp", title: "Clamp", category: "Math", summary: "Limit A between min and max.", inputs: IN_A },
    NodeSpec { kind: "math.map_range", title: "Map range", category: "Math", summary: "Remap A from one range to another.", inputs: IN_A },
    NodeSpec { kind: "math.mix", title: "Mix", category: "Math", summary: "Blend A and B by T.", inputs: IN_ABT },
    NodeSpec { kind: "math.smoothstep", title: "Smoothstep", category: "Math", summary: "Eased 0–1 ramp.", inputs: IN_A },
    NodeSpec { kind: "math.step", title: "Step", category: "Math", summary: "0 below edge, 1 at or above.", inputs: IN_A },
    NodeSpec { kind: "math.sine", title: "Sine", category: "Math", summary: "sin(A), range −1..1.", inputs: IN_A },
    NodeSpec { kind: "math.smooth", title: "Smooth", category: "Math", summary: "Attack/release envelope follower.", inputs: IN_A },
    NodeSpec { kind: "math.wrap01", title: "Wrap 0–1", category: "Math", summary: "Fractional part of A.", inputs: IN_A },
];

pub fn node_spec(kind: &str) -> Option<&'static NodeSpec> {
    NODE_SPECS.iter().find(|s| s.kind == kind)
}

pub fn node_input_names(kind: &str) -> Option<Vec<&'static str>> {
    node_spec(kind).map(|s| s.inputs.iter().map(|i| i.name).collect())
}

fn param_number(node: &GraphNode, key: &str, default: f32) -> Result<f32, GraphError> {
    match node.params.get(key) {
        None => Ok(default),
        Some(ParamValue::Number(v)) if v.is_finite() => Ok(*v),
        Some(_) => Err(GraphError::BadParamType { node: node.id.clone(), key: key.to_string() }),
    }
}

fn param_text<'a>(node: &'a GraphNode, key: &str, default: &'a str) -> &'a str {
    node.params.get(key).and_then(|v| v.as_str()).unwrap_or(default)
}

fn smooth(input: f32, state: &mut GraphState, node_id: &str, attack: f32, release: f32, dt: f32) -> f32 {
    let prev = state.values.get(node_id).copied().unwrap_or(0.0);
    let new = if dt <= 0.0 || !dt.is_finite() {
        input
    } else {
        let tau = if input > prev { attack.max(0.0005) } else { release.max(0.0005) };
        let alpha = 1.0 - (-dt / tau).exp();
        prev + (input - prev) * alpha.clamp(0.0, 1.0)
    };
    state.values.insert(node_id.to_string(), new);
    new
}

struct Evaluator<'a> {
    nodes: BTreeMap<&'a str, &'a GraphNode>,
    /// (to_node, input_name) -> from_node
    edges: BTreeMap<(&'a str, &'a str), &'a str>,
    params: &'a ParamMap,
    audio: &'a AudioFrame,
    time: f32,
    dt: f32,
    state: &'a mut GraphState,
    memo: BTreeMap<String, f32>,
    visiting: Vec<String>,
}

impl<'a> Evaluator<'a> {
    fn incoming(&self, node_id: &str, input: &str) -> Option<&'a str> {
        self.edges.get(&(node_id, input)).copied()
    }

    fn input(&mut self, node: &GraphNode, name: &str, default: f32) -> Result<f32, GraphError> {
        match self.incoming(&node.id, name) {
            Some(from) => self.eval_node(from),
            None => Ok(default),
        }
    }

    fn eval_node(&mut self, id: &str) -> Result<f32, GraphError> {
        if let Some(v) = self.memo.get(id) {
            return Ok(*v);
        }
        if self.visiting.iter().any(|v| v == id) {
            return Err(GraphError::Cycle(id.to_string()));
        }
        let node = *self.nodes.get(id).ok_or_else(|| GraphError::MissingNode(id.to_string()))?;
        self.visiting.push(id.to_string());
        let result = self.compute(node);
        self.visiting.pop();
        let value = result?;
        let value = if value.is_finite() { value } else { 0.0 };
        self.memo.insert(id.to_string(), value);
        Ok(value)
    }

    fn compute(&mut self, node: &GraphNode) -> Result<f32, GraphError> {
        let a = self.input(node, "a", 0.0)?;
        let b = self.input(node, "b", 0.0)?;
        let t = self.input(node, "t", 0.5)?;

        let value = match node.kind.as_str() {
            "audio.level" => self.audio.level,
            "audio.bass" => self.audio.bass,
            "audio.low_mid" => self.audio.low_mid,
            "audio.mid" => self.audio.mid,
            "audio.high_mid" => self.audio.high_mid,
            "audio.treble" => self.audio.treble,
            "audio.beat" => self.audio.beat,
            "audio.bass_pulse" => self.audio.bass_pulse,
            "audio.beat_phase" => self.audio.beat_phase,
            "audio.tempo" => (self.audio.tempo / 180.0).clamp(0.0, 2.0),
            "audio.band" => {
                let idx = param_number(node, "index", 0.0)?.round().clamp(0.0, 31.0) as usize;
                self.audio.bands[idx]
            }
            "audio.wave" => {
                let idx = param_number(node, "index", 0.0)?.round().clamp(0.0, 63.0) as usize;
                self.audio.waveform[idx]
            }
            "const" => param_number(node, "value", 0.0)?,
            "param" => {
                let key = param_text(node, "key", "");
                if key.is_empty() {
                    return Err(GraphError::MissingParam { node: node.id.clone(), key: "key".into() });
                }
                match self.params.get(key) {
                    Some(ParamValue::Number(v)) if v.is_finite() => *v,
                    Some(_) => return Err(GraphError::BadParamType { node: node.id.clone(), key: key.to_string() }),
                    None => return Err(GraphError::MissingParam { node: node.id.clone(), key: key.to_string() }),
                }
            }
            "time" => {
                let scale = param_number(node, "scale", 1.0)?;
                let offset = param_number(node, "offset", 0.0)?;
                self.time * scale + offset
            }
            "oscillator" => {
                let freq = param_number(node, "freq", 0.5)?;
                let phase_offset = param_number(node, "phase", 0.0)?;
                let min = param_number(node, "min", 0.0)?;
                let max = param_number(node, "max", 1.0)?;
                let shape = param_text(node, "shape", "sine");
                let phase = (self.time * freq + phase_offset).rem_euclid(1.0);
                let wave = match shape {
                    "triangle" => 1.0 - 4.0 * (phase - 0.5).abs(),
                    "saw" => 2.0 * phase - 1.0,
                    "square" => if phase < 0.5 { 1.0 } else { -1.0 },
                    _ => (phase * std::f32::consts::TAU).sin(),
                };
                min + (wave * 0.5 + 0.5) * (max - min)
            }
            "math.add" => a + b,
            "math.sub" => a - b,
            "math.mul" => a * b,
            "math.div" => a / if b.abs() < 1e-6 { 1e-6_f32.copysign(b) } else { b },
            "math.min" => a.min(b),
            "math.max" => a.max(b),
            "math.pow" => a.max(0.0).powf(b),
            "math.abs" => a.abs(),
            "math.clamp" => {
                let min = param_number(node, "min", 0.0)?;
                let max = param_number(node, "max", 1.0)?;
                a.clamp(min.min(max), max.max(min))
            }
            "math.map_range" => {
                let in_min = param_number(node, "in_min", 0.0)?;
                let in_max = param_number(node, "in_max", 1.0)?;
                let out_min = param_number(node, "out_min", 0.0)?;
                let out_max = param_number(node, "out_max", 1.0)?;
                let clamp_range = param_number(node, "clamp", 1.0)? > 0.5;
                let span = in_max - in_min;
                let raw = if span.abs() < 1e-6 { 0.0 } else { (a - in_min) / span };
                let k = if clamp_range { raw.clamp(0.0, 1.0) } else { raw };
                out_min + k * (out_max - out_min)
            }
            "math.mix" => a + (b - a) * t,
            "math.smoothstep" => {
                let e0 = param_number(node, "edge0", 0.0)?;
                let e1 = param_number(node, "edge1", 1.0)?;
                let span = e1 - e0;
                let k = if span.abs() < 1e-6 { if a >= e1 { 1.0 } else { 0.0 } } else { ((a - e0) / span).clamp(0.0, 1.0) };
                k * k * (3.0 - 2.0 * k)
            }
            "math.step" => {
                let edge = param_number(node, "edge", 0.5)?;
                if a >= edge { 1.0 } else { 0.0 }
            }
            "math.sine" => a.sin(),
            "math.smooth" => {
                let attack = param_number(node, "attack", 0.05)?;
                let release = param_number(node, "release", 0.25)?;
                smooth(a, self.state, &node.id, attack, release, self.dt)
            }
            "math.wrap01" => a.rem_euclid(1.0),
            other => return Err(GraphError::UnknownKind(other.to_string())),
        };
        Ok(value)
    }
}

/// Evaluate a wallpaper graph for one frame. `dt` is the time since the last
/// frame in seconds (used only by `math.smooth`); pass 0.0 for a one-off sample.
pub fn eval_graph(
    graph: &Graph,
    params: &ParamMap,
    audio: &AudioFrame,
    time: f32,
    dt: f32,
    state: &mut GraphState,
) -> Result<GraphEval, GraphError> {
    let mut nodes: BTreeMap<&str, &GraphNode> = BTreeMap::new();
    for node in &graph.nodes {
        nodes.insert(node.id.as_str(), node);
    }
    let mut edges: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for edge in &graph.edges {
        edges.insert((edge.to.as_str(), edge.input.as_str()), edge.from.as_str());
    }
    let mut ev = Evaluator {
        nodes,
        edges,
        params,
        audio,
        time,
        dt,
        state,
        memo: BTreeMap::new(),
        visiting: Vec::new(),
    };

    // Evaluate every node so the editor can show live socket values.
    let ids: Vec<String> = graph.nodes.iter().map(|n| n.id.clone()).collect();
    let mut node_values = BTreeMap::new();
    for id in &ids {
        let v = ev.eval_node(id)?;
        node_values.insert(id.clone(), v);
    }

    let mut slots = BTreeMap::new();
    for out in &graph.outputs {
        let value = match &out.node {
            Some(node_id) => ev.eval_node(node_id)?,
            None => out.default,
        };
        slots.insert(out.slot.clone(), value);
    }
    Ok(GraphEval { node_values, slots })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GraphEdge, GraphOutput};

    fn node(id: &str, kind: &str, params: Vec<(&str, ParamValue)>) -> GraphNode {
        GraphNode {
            id: id.into(),
            kind: kind.into(),
            label: String::new(),
            x: 0.0,
            y: 0.0,
            params: params.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
        }
    }

    fn params(v: &[(&str, ParamValue)]) -> ParamMap {
        v.iter().map(|(k, val)| (k.to_string(), val.clone())).collect()
    }

    #[test]
    fn maps_bass_into_range() {
        let mut audio = AudioFrame::silent();
        audio.bass = 0.5;
        let graph = Graph {
            nodes: vec![
                node("bass", "audio.bass", vec![]),
                node("map", "math.map_range", vec![("in_min", ParamValue::Number(0.0)), ("in_max", ParamValue::Number(1.0)), ("out_min", ParamValue::Number(0.2)), ("out_max", ParamValue::Number(1.2))]),
            ],
            edges: vec![GraphEdge { id: "e1".into(), from: "bass".into(), to: "map".into(), input: "a".into() }],
            outputs: vec![GraphOutput { id: "o1".into(), slot: "layer:bg:intensity".into(), label: "Intensity".into(), default: 0.3, node: Some("map".into()) }],
        };
        let mut state = GraphState::default();
        let out = eval_graph(&graph, &ParamMap::new(), &audio, 0.0, 0.016, &mut state).unwrap();
        assert!((out.node_values["map"] - 0.7).abs() < 1e-5);
        assert!((out.slots["layer:bg:intensity"] - 0.7).abs() < 1e-5);
    }

    #[test]
    fn smooth_follows_attack_and_release() {
        let graph = Graph {
            nodes: vec![node("c", "const", vec![("value", ParamValue::Number(1.0))]), node("s", "math.smooth", vec![("attack", ParamValue::Number(0.1)), ("release", ParamValue::Number(1.0))])],
            edges: vec![GraphEdge { id: "e".into(), from: "c".into(), to: "s".into(), input: "a".into() }],
            outputs: vec![GraphOutput { id: "o".into(), slot: "post:bloom".into(), label: String::new(), default: 0.0, node: Some("s".into()) }],
        };
        let mut state = GraphState::default();
        let mut out = eval_graph(&graph, &ParamMap::new(), &AudioFrame::silent(), 0.0, 0.1, &mut state).unwrap();
        let first = out.slots["post:bloom"];
        assert!(first > 0.5 && first < 1.0);
        out = eval_graph(&graph, &ParamMap::new(), &AudioFrame::silent(), 0.1, 0.1, &mut state).unwrap();
        assert!(out.slots["post:bloom"] > first);
    }

    #[test]
    fn cycle_is_reported() {
        let graph = Graph {
            nodes: vec![node("a", "math.add", vec![]), node("b", "math.mul", vec![])],
            edges: vec![
                GraphEdge { id: "e1".into(), from: "a".into(), to: "b".into(), input: "a".into() },
                GraphEdge { id: "e2".into(), from: "b".into(), to: "a".into(), input: "a".into() },
            ],
            outputs: vec![],
        };
        let mut state = GraphState::default();
        let err = eval_graph(&graph, &ParamMap::new(), &AudioFrame::silent(), 0.0, 0.016, &mut state).unwrap_err();
        assert!(matches!(err, GraphError::Cycle(_)));
    }

    #[test]
    fn divisor_zero_is_safe() {
        let graph = Graph {
            nodes: vec![node("a", "const", vec![("value", ParamValue::Number(4.0))]), node("b", "const", vec![("value", ParamValue::Number(0.0))]), node("d", "math.div", vec![])],
            edges: vec![
                GraphEdge { id: "e1".into(), from: "a".into(), to: "d".into(), input: "a".into() },
                GraphEdge { id: "e2".into(), from: "b".into(), to: "d".into(), input: "b".into() },
            ],
            outputs: vec![GraphOutput { id: "o".into(), slot: "post:bloom".into(), label: String::new(), default: 0.0, node: Some("d".into()) }],
        };
        let mut state = GraphState::default();
        let out = eval_graph(&graph, &ParamMap::new(), &AudioFrame::silent(), 0.0, 0.016, &mut state).unwrap();
        assert!(out.slots["post:bloom"].is_finite());
    }

    #[test]
    fn oscillator_shapes_and_param_node_work() {
        let p = params(&[("amp", ParamValue::Number(0.75))]);
        let graph = Graph {
            nodes: vec![
                node("amp", "param", vec![("key", ParamValue::Text("amp".into()))]),
                node("osc", "oscillator", vec![("freq", ParamValue::Number(1.0)), ("shape", ParamValue::Text("square".into()))]),
                node("mul", "math.mul", vec![]),
            ],
            edges: vec![
                GraphEdge { id: "e1".into(), from: "osc".into(), to: "mul".into(), input: "a".into() },
                GraphEdge { id: "e2".into(), from: "amp".into(), to: "mul".into(), input: "b".into() },
            ],
            outputs: vec![GraphOutput { id: "o".into(), slot: "post:bloom".into(), label: String::new(), default: 0.0, node: Some("mul".into()) }],
        };
        let mut state = GraphState::default();
        let out = eval_graph(&graph, &p, &AudioFrame::silent(), 0.1, 0.016, &mut state).unwrap();
        assert!((out.slots["post:bloom"] - 0.75).abs() < 1e-5);
    }
}

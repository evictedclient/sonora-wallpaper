use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

use crate::graph::{node_input_names, node_spec};
use crate::model::{
    parse_slot, GraphNode, Layer, LayerKind, ParamSpec, ParamValue, SlotRef, WallpaperDoc, FORMAT_VERSION,
    LAYER_SLOTS, MAX_LAYERS, MAX_LAYER_COUNT_PARTICLES, MAX_NODES, MAX_PARAMS, MIN_LAYER_COUNT_PARTICLES,
    PACKAGE_FORMAT, POST_SLOTS,
};
use crate::shader::{normalize_hex_color, parse_hex_color, validate_shader};
use crate::timeline::parse_timeline_target;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("{0}")]
pub struct ValidationError(pub String);

impl ValidationError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

pub fn is_valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    id.len() >= 2 && id.len() <= 64 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn is_valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    key.len() <= 32 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn finite(v: f32, what: &str, issues: &mut Vec<String>) -> bool {
    if v.is_finite() {
        true
    } else {
        issues.push(format!("{what} must be a finite number."));
        false
    }
}

fn in_range(v: f32, min: f32, max: f32, what: &str, issues: &mut Vec<String>) {
    if !finite(v, what, issues) {
        return;
    }
    if v < min || v > max {
        issues.push(format!("{what} must be between {min} and {max} (got {v:.3})."));
    }
}

fn valid_asset_path(asset: &str) -> bool {
    if asset.is_empty() || asset.len() > 128 || asset.starts_with('/') || asset.contains('\\') {
        return false;
    }
    let lower = asset.to_ascii_lowercase();
    let ok_ext = lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg");
    ok_ext && asset.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn valid_color_spec(spec: &str, color_params: &BTreeSet<String>) -> bool {
    if let Some(key) = spec.strip_prefix("param:") {
        return color_params.contains(key.trim());
    }
    parse_hex_color(spec).is_some()
}

fn validate_node_params(node: &GraphNode, doc: &WallpaperDoc, issues: &mut Vec<String>) {
    for (key, value) in &node.params {
        if let ParamValue::Number(v) = value {
            if !v.is_finite() {
                issues.push(format!("Node `{}` parameter `{key}` is not finite.", node.id));
            }
        }
    }
    let text_param = |key: &str, issues: &mut Vec<String>| -> Option<String> {
        match node.params.get(key) {
            Some(ParamValue::Text(v)) => Some(v.clone()),
            Some(_) => {
                issues.push(format!("Node `{}` parameter `{key}` must be text.", node.id));
                None
            }
            None => None,
        }
    };
    match node.kind.as_str() {
        "param" => match text_param("key", issues) {
            Some(key) => match doc.parameters.iter().find(|p| p.key == key) {
                None => issues.push(format!("Node `{}` refers to missing parameter `{key}`.", node.id)),
                Some(def) if !matches!(def.spec, ParamSpec::Number { .. }) => {
                    issues.push(format!("Node `{}` parameter `{key}` is not a number parameter.", node.id));
                }
                _ => {}
            },
            None => issues.push(format!("Node `{}` of kind `param` needs a `key` parameter.", node.id)),
        },
        "oscillator" => {
            if let Some(shape) = text_param("shape", issues) {
                if !["sine", "triangle", "saw", "square"].contains(&shape.as_str()) {
                    issues.push(format!("Node `{}` has unknown oscillator shape `{shape}`.", node.id));
                }
            }
        }
        _ => {}
    }
}

fn find_cycle(nodes: &BTreeMap<&str, &GraphNode>, outgoing: &BTreeMap<&str, Vec<&str>>) -> Option<String> {
    fn visit<'a>(
        id: &'a str,
        outgoing: &BTreeMap<&'a str, Vec<&'a str>>,
        nodes: &BTreeMap<&'a str, &'a GraphNode>,
        state: &mut BTreeMap<&'a str, u8>,
        stack: &mut Vec<&'a str>,
    ) -> Option<String> {
        state.insert(id, 1);
        stack.push(id);
        if let Some(nexts) = outgoing.get(id) {
            for next in nexts {
                if !nodes.contains_key(next) {
                    continue;
                }
                match state.get(next).copied().unwrap_or(0) {
                    1 => {
                        let pos = stack.iter().position(|s| s == next).unwrap_or(0);
                        let mut names: Vec<&str> = stack[pos..].to_vec();
                        names.push(next);
                        return Some(names.join(" → "));
                    }
                    0 => {
                        if let Some(cycle) = visit(next, outgoing, nodes, state, stack) {
                            return Some(cycle);
                        }
                    }
                    _ => {}
                }
            }
        }
        stack.pop();
        state.insert(id, 2);
        None
    }
    let mut state: BTreeMap<&str, u8> = BTreeMap::new();
    let mut ids: Vec<&str> = nodes.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        if state.get(id).copied().unwrap_or(0) == 0 {
            let mut stack = Vec::new();
            if let Some(cycle) = visit(id, outgoing, nodes, &mut state, &mut stack) {
                return Some(cycle);
            }
        }
    }
    None
}

/// Collect every structural, range, graph and shader issue in a document.
pub fn validate_issues(doc: &WallpaperDoc) -> Vec<String> {
    let mut issues = Vec::new();

    if doc.format != PACKAGE_FORMAT {
        issues.push(format!("Unknown package format `{}` (expected `{PACKAGE_FORMAT}`).", doc.format));
    }
    if doc.format_version != FORMAT_VERSION {
        issues.push(format!("Unsupported format version {} (expected {FORMAT_VERSION}).", doc.format_version));
    }
    if !is_valid_id(&doc.id) {
        issues.push("Wallpaper id must be 2–64 lowercase letters, digits, hyphen or underscore, starting with a letter or digit.".into());
    }
    if doc.name.trim().is_empty() || doc.name.len() > 80 {
        issues.push("Wallpaper name must be 1–80 characters.".into());
    }
    if doc.description.len() > 600 {
        issues.push("Description must be 600 characters or fewer.".into());
    }
    if doc.author.len() > 60 {
        issues.push("Author must be 60 characters or fewer.".into());
    }
    if normalize_hex_color(&doc.accent).is_none() {
        issues.push("Accent must be a hex colour like #ff7a59.".into());
    }
    if doc.tags.len() > 8 || doc.tags.iter().any(|t| t.len() > 24) {
        issues.push("Use at most 8 tags of up to 24 characters each.".into());
    }

    // Parameters
    let mut param_keys = BTreeSet::new();
    let mut color_params = BTreeSet::new();
    if doc.parameters.len() > MAX_PARAMS {
        issues.push(format!("At most {MAX_PARAMS} parameters are allowed."));
    }
    for def in &doc.parameters {
        if !is_valid_key(&def.key) {
            issues.push(format!("Parameter key `{}` is invalid (use lowercase letters, digits and underscores).", def.key));
        }
        if !param_keys.insert(def.key.clone()) {
            issues.push(format!("Duplicate parameter key `{}`.", def.key));
        }
        if def.label.trim().is_empty() || def.label.len() > 48 {
            issues.push(format!("Parameter `{}` needs a label of 1–48 characters.", def.key));
        }
        match &def.spec {
            ParamSpec::Number { default, min, max, step, .. } => {
                let what = format!("Parameter `{}`", def.key);
                finite(*default, &format!("{what} default"), &mut issues);
                finite(*min, &format!("{what} min"), &mut issues);
                finite(*max, &format!("{what} max"), &mut issues);
                finite(*step, &format!("{what} step"), &mut issues);
                if *min > *max {
                    issues.push(format!("Parameter `{}` has min greater than max.", def.key));
                } else if *default < *min || *default > *max {
                    issues.push(format!("Parameter `{}` default must be inside min..max.", def.key));
                }
                if *step <= 0.0 {
                    issues.push(format!("Parameter `{}` step must be greater than zero.", def.key));
                }
            }
            ParamSpec::Color { default } => {
                if normalize_hex_color(default).is_none() {
                    issues.push(format!("Parameter `{}` color default must be a hex colour.", def.key));
                }
                color_params.insert(def.key.clone());
            }
            ParamSpec::Boolean { .. } => {}
            ParamSpec::Select { default, options } => {
                if options.is_empty() || options.len() > 10 || options.iter().any(|o| o.trim().is_empty()) {
                    issues.push(format!("Parameter `{}` needs 1–10 non-empty options.", def.key));
                }
                if !options.iter().any(|o| o == default) {
                    issues.push(format!("Parameter `{}` default must be one of its options.", def.key));
                }
            }
        }
    }

    // Layers
    let mut layer_ids = BTreeSet::new();
    if doc.layers.is_empty() {
        issues.push("Add at least one layer.".into());
    }
    if doc.layers.len() > MAX_LAYERS {
        issues.push(format!("At most {MAX_LAYERS} layers are allowed."));
    }
    for layer in &doc.layers {
        let name = if layer.id.is_empty() { "<unnamed>".to_string() } else { format!("`{}`", layer.id) };
        if !is_valid_id(&layer.id) {
            issues.push(format!("Layer id {name} is invalid."));
        }
        if !layer_ids.insert(layer.id.clone()) {
            issues.push(format!("Duplicate layer id {name}."));
        }
        if layer.name.trim().is_empty() || layer.name.len() > 48 {
            issues.push(format!("Layer {name} needs a name of 1–48 characters."));
        }
        let tr = &layer.transform;
        finite(tr.x, &format!("Layer {name} transform x"), &mut issues);
        finite(tr.y, &format!("Layer {name} transform y"), &mut issues);
        finite(tr.rotation, &format!("Layer {name} transform rotation"), &mut issues);
        in_range(tr.scale, 0.05, 8.0, &format!("Layer {name} scale"), &mut issues);
        in_range(tr.opacity, 0.0, 1.0, &format!("Layer {name} opacity"), &mut issues);
        for (i, spec) in layer.palette.iter().enumerate() {
            if !valid_color_spec(spec, &color_params) {
                issues.push(format!("Layer {name} palette slot {i} (`{spec}`) is not a hex colour or existing colour parameter."));
            }
        }
        match &layer.kind {
            LayerKind::Shader { source } => {
                if let Err(err) = validate_shader(source) {
                    issues.push(format!("Layer {name} shader: {err}"));
                }
            }
            LayerKind::Particles { count, color_a, color_b, speed, size, drift, turbulence } => {
                if !(MIN_LAYER_COUNT_PARTICLES..=MAX_LAYER_COUNT_PARTICLES).contains(count) {
                    issues.push(format!("Layer {name} particle count must be {MIN_LAYER_COUNT_PARTICLES}–{MAX_LAYER_COUNT_PARTICLES}."));
                }
                if !valid_color_spec(color_a, &color_params) {
                    issues.push(format!("Layer {name} particle color A (`{color_a}`) is invalid."));
                }
                if !valid_color_spec(color_b, &color_params) {
                    issues.push(format!("Layer {name} particle color B (`{color_b}`) is invalid."));
                }
                in_range(*speed, 0.0, 8.0, &format!("Layer {name} particle speed"), &mut issues);
                in_range(*size, 0.05, 8.0, &format!("Layer {name} particle size"), &mut issues);
                in_range(*drift, -4.0, 4.0, &format!("Layer {name} particle drift"), &mut issues);
                in_range(*turbulence, 0.0, 8.0, &format!("Layer {name} particle turbulence"), &mut issues);
            }
            LayerKind::Image { asset } => {
                if !valid_asset_path(asset) {
                    issues.push(format!("Layer {name} image asset path `{asset}` is invalid (use a relative .png/.jpg path under assets/)."));
                }
            }
        }
    }

    // Post
    let post = &doc.post;
    in_range(post.bloom, 0.0, 3.0, "Post bloom", &mut issues);
    in_range(post.bloom_threshold, 0.0, 2.0, "Post bloom threshold", &mut issues);
    in_range(post.exposure, 0.05, 6.0, "Post exposure", &mut issues);
    in_range(post.vignette, 0.0, 1.0, "Post vignette", &mut issues);
    in_range(post.grain, 0.0, 0.5, "Post grain", &mut issues);
    in_range(post.chromatic, 0.0, 1.0, "Post chromatic aberration", &mut issues);
    in_range(post.saturation, 0.0, 2.5, "Post saturation", &mut issues);
    in_range(post.contrast, 0.2, 3.0, "Post contrast", &mut issues);

    // Graph
    let graph = &doc.graph;
    if graph.nodes.len() > MAX_NODES {
        issues.push(format!("At most {MAX_NODES} graph nodes are allowed."));
    }
    let mut nodes: BTreeMap<&str, &GraphNode> = BTreeMap::new();
    for node in &graph.nodes {
        if !is_valid_id(&node.id) {
            issues.push(format!("Graph node id `{}` is invalid.", node.id));
        }
        if !node.x.is_finite() || !node.y.is_finite() {
            issues.push(format!("Graph node `{}` has a non-finite position.", node.id));
        }
        if nodes.insert(node.id.as_str(), node).is_some() {
            issues.push(format!("Duplicate graph node id `{}`.", node.id));
        }
        if !node.label.is_empty() && node.label.len() > 48 {
            issues.push(format!("Graph node `{}` label must be 48 characters or fewer.", node.id));
        }
        if node_spec(&node.kind).is_none() {
            issues.push(format!("Graph node `{}` has unknown kind `{}`.", node.id, node.kind));
        }
        validate_node_params(node, doc, &mut issues);
    }
    if graph.edges.len() > graph.nodes.len().saturating_mul(4).max(16) {
        issues.push("Too many graph edges.".into());
    }
    let mut edge_ids = BTreeSet::new();
    let mut edge_targets = BTreeSet::new();
    let mut outgoing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for edge in &graph.edges {
        if !is_valid_id(&edge.id) {
            issues.push(format!("Graph edge id `{}` is invalid.", edge.id));
        }
        if !edge_ids.insert(edge.id.as_str()) {
            issues.push(format!("Duplicate graph edge id `{}`.", edge.id));
        }
        let Some(from) = nodes.get(edge.from.as_str()) else {
            issues.push(format!("Graph edge `{}` starts at missing node `{}`.", edge.id, edge.from));
            continue;
        };
        let Some(to) = nodes.get(edge.to.as_str()) else {
            issues.push(format!("Graph edge `{}` ends at missing node `{}`.", edge.id, edge.to));
            continue;
        };
        if edge.from == edge.to {
            issues.push(format!("Graph edge `{}` connects node `{}` to itself.", edge.id, edge.to));
        }
        match node_input_names(&to.kind) {
            None => {}
            Some(inputs) if !inputs.contains(&edge.input.as_str()) => {
                issues.push(format!("Graph edge `{}` targets unknown input `{}` on `{}`.", edge.id, edge.input, to.id));
            }
            Some(_) => {}
        }
        if !edge_targets.insert((edge.to.as_str(), edge.input.as_str())) {
            issues.push(format!("Graph input `{}.{}` has more than one incoming wire.", edge.to, edge.input));
        }
        outgoing.entry(from.id.as_str()).or_default().push(to.id.as_str());
    }
    if let Some(cycle) = find_cycle(&nodes, &outgoing) {
        issues.push(format!("Graph contains a cycle: {cycle}."));
    }
    let mut output_ids = BTreeSet::new();
    let mut output_slots = BTreeSet::new();
    for out in &graph.outputs {
        if !is_valid_id(&out.id) {
            issues.push(format!("Graph output id `{}` is invalid.", out.id));
        }
        if !output_ids.insert(out.id.as_str()) {
            issues.push(format!("Duplicate graph output id `{}`.", out.id));
        }
        if !output_slots.insert(out.slot.as_str()) {
            issues.push(format!("Duplicate graph output for slot `{}`.", out.slot));
        }
        if !finite(out.default, &format!("Graph output `{}` default", out.slot), &mut issues) {
            // reported above
        }
        match parse_slot(&out.slot) {
            None => issues.push(format!("Graph output slot `{}` is not a valid layer/post slot.", out.slot)),
            Some(SlotRef::Layer { layer, .. }) if !layer_ids.contains(layer) => {
                issues.push(format!("Graph output `{}` refers to missing layer `{layer}`.", out.slot));
            }
            _ => {}
        }
        if let Some(node_id) = &out.node {
            if !nodes.contains_key(node_id.as_str()) {
                issues.push(format!("Graph output `{}` refers to missing node `{node_id}`.", out.slot));
            }
        }
    }

    // Timeline
    let tl = &doc.timeline;
    in_range(tl.duration, 1.0, 600.0, "Timeline duration", &mut issues);
    if tl.tracks.len() > 32 {
        issues.push("At most 32 timeline tracks are allowed.".into());
    }
    let mut track_ids = BTreeSet::new();
    let mut track_targets = BTreeSet::new();
    for track in &tl.tracks {
        if track.id.trim().is_empty() || !track_ids.insert(track.id.as_str()) {
            issues.push("Timeline track ids must be non-empty and unique.".into());
        }
        if !track_targets.insert(track.target.as_str()) {
            issues.push(format!("Duplicate timeline track for `{}`.", track.target));
        }
        match parse_timeline_target(&track.target) {
            None => issues.push(format!("Timeline target `{}` is invalid.", track.target)),
            Some(("layer", layer, prop)) => {
                if !layer_ids.contains(layer) {
                    issues.push(format!("Timeline track `{}` refers to missing layer `{layer}`.", track.id));
                }
                if !["x", "y", "scale", "rotation", "opacity"].contains(&prop) {
                    issues.push(format!("Timeline layer property `{prop}` is not animatable."));
                }
            }
            Some(("post", _, prop)) => {
                if !POST_SLOTS.contains(&prop) {
                    issues.push(format!("Timeline post property `{prop}` is not animatable."));
                }
            }
            _ => {}
        }
        if track.keys.is_empty() {
            issues.push(format!("Timeline track `{}` has no keyframes.", track.label));
        }
        if track.keys.len() > 256 {
            issues.push(format!("Timeline track `{}` has more than 256 keyframes.", track.label));
        }
        for key in &track.keys {
            if !finite(key.t, &format!("Timeline track `{}` key time", track.id), &mut issues) {
                continue;
            }
            if !finite(key.value, &format!("Timeline track `{}` key value", track.id), &mut issues) {
                continue;
            }
            if key.t < -0.0001 || key.t > tl.duration + 0.0001 {
                issues.push(format!("Timeline track `{}` has a key outside 0..{}.", track.id, tl.duration));
            }
        }
    }

    issues
}

pub fn validate_document(doc: &WallpaperDoc) -> Result<(), ValidationError> {
    let issues = validate_issues(doc);
    if issues.is_empty() {
        Ok(())
    } else {
        let shown: Vec<String> = issues.iter().take(6).cloned().collect();
        let mut msg = shown.join(" ");
        if issues.len() > shown.len() {
            msg.push_str(&format!(" (+{} more)", issues.len() - shown.len()));
        }
        Err(ValidationError(msg))
    }
}

fn node_reaches_audio(node_id: &str, nodes: &BTreeMap<&str, &GraphNode>, incoming: &BTreeMap<&str, Vec<&str>>) -> bool {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut stack = vec![node_id];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(node) = nodes.get(id) else { continue };
        if node.kind.starts_with("audio.") {
            return true;
        }
        if let Some(parents) = incoming.get(id) {
            for p in parents {
                stack.push(*p);
            }
        }
    }
    false
}

/// True when at least one bound output slot is driven, directly or through
/// math nodes, by an audio node. Exporting/importing packages requires this.
pub fn doc_has_audio_reactivity(doc: &WallpaperDoc) -> bool {
    let nodes: BTreeMap<&str, &GraphNode> = doc.graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut incoming: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for edge in &doc.graph.edges {
        incoming.entry(edge.to.as_str()).or_default().push(edge.from.as_str());
    }
    doc.graph.outputs.iter().any(|out| {
        out.node
            .as_deref()
            .map(|id| node_reaches_audio(id, &nodes, &incoming))
            .unwrap_or(false)
    })
}

/// True when a shader-capable slot exists among the document's effective outputs.
pub fn bound_layer_slots(doc: &WallpaperDoc) -> Vec<(String, String)> {
    doc.graph
        .outputs
        .iter()
        .filter_map(|o| match parse_slot(&o.slot) {
            Some(SlotRef::Layer { layer, prop }) if LAYER_SLOTS.contains(&prop) => {
                Some((layer.to_string(), prop.to_string()))
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{Graph, GraphEdge, GraphNode, GraphOutput, Layer, LayerKind, Transform};
    use std::collections::BTreeMap;

    pub fn minimal_doc() -> WallpaperDoc {
        WallpaperDoc {
            format: PACKAGE_FORMAT.into(),
            format_version: FORMAT_VERSION,
            id: "test-wall".into(),
            name: "Test".into(),
            version: "1.0.0".into(),
            author: "Tests".into(),
            description: String::new(),
            tags: vec![],
            accent: "#ff7a59".into(),
            parameters: vec![],
            graph: Graph {
                nodes: vec![
                    GraphNode { id: "bass".into(), kind: "audio.bass".into(), label: String::new(), x: 0.0, y: 0.0, params: BTreeMap::new() },
                ],
                edges: vec![],
                outputs: vec![GraphOutput { id: "out1".into(), slot: "layer:bg:intensity".into(), label: "Intensity".into(), default: 0.4, node: Some("bass".into()) }],
            },
            layers: vec![Layer {
                id: "bg".into(),
                name: "Background".into(),
                visible: true,
                blend: crate::model::BlendMode::Alpha,
                transform: Transform::default(),
                palette: ["#101020".into(), "#ff7a59".into(), "#7de3d4".into(), "#f6c453".into()],
                kind: LayerKind::Shader {
                    source: "@fragment fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> { return vec4<f32>(u.palette1.rgb * u.controls.x, 1.0); }".into(),
                },
            }],
            post: Default::default(),
            timeline: Default::default(),
        }
    }

    #[test]
    fn minimal_document_is_valid_and_reactive() {
        let doc = minimal_doc();
        validate_document(&doc).expect("minimal doc validates");
        assert!(doc_has_audio_reactivity(&doc));
    }

    #[test]
    fn dangling_targets_and_bad_shaders_are_caught() {
        let mut doc = minimal_doc();
        doc.graph.outputs[0].slot = "layer:nope:intensity".into();
        doc.layers[0].kind = LayerKind::Shader { source: "fn broken() {}".into() };
        let issues = validate_issues(&doc);
        assert!(issues.iter().any(|i| i.contains("missing layer")));
        assert!(issues.iter().any(|i| i.contains("fs_main")));
    }

    #[test]
    fn cycle_and_duplicate_wires_are_caught() {
        let mut doc = minimal_doc();
        doc.graph.nodes.push(GraphNode { id: "a".into(), kind: "math.add".into(), label: String::new(), x: 0.0, y: 0.0, params: BTreeMap::new() });
        doc.graph.nodes.push(GraphNode { id: "b".into(), kind: "math.mul".into(), label: String::new(), x: 0.0, y: 0.0, params: BTreeMap::new() });
        doc.graph.edges.push(GraphEdge { id: "e1".into(), from: "a".into(), to: "b".into(), input: "a".into() });
        doc.graph.edges.push(GraphEdge { id: "e2".into(), from: "b".into(), to: "a".into(), input: "a".into() });
        let issues = validate_issues(&doc);
        assert!(issues.iter().any(|i| i.contains("cycle")), "{issues:?}");
    }

    #[test]
    fn disconnected_audio_is_not_reactivity() {
        let mut doc = minimal_doc();
        doc.graph.outputs[0].node = None;
        assert!(!doc_has_audio_reactivity(&doc));
    }
}

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::{shader::normalize_hex_color, timeline::Timeline};

pub const PACKAGE_FORMAT: &str = "sonora.wallpaper";
pub const FORMAT_VERSION: u32 = 1;
pub const MAX_LAYERS: usize = 16;
pub const MAX_NODES: usize = 256;
pub const MAX_PARAMS: usize = 32;
pub const MAX_SHADER_BYTES: usize = 49_152;
pub const MAX_PACKAGE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_ASSET_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_LAYER_COUNT_PARTICLES: u32 = 4096;
pub const MIN_LAYER_COUNT_PARTICLES: u32 = 8;

/// Shader/particle slots a node graph can drive on a layer.
pub const LAYER_SLOTS: [&str; 8] = ["intensity", "speed", "pulse", "energy", "hue", "glow", "warp", "reveal"];
/// Post-processing values a node graph can drive.
pub const POST_SLOTS: [&str; 6] = ["bloom", "vignette", "exposure", "grain", "chromatic", "saturation"];

pub type ParamMap = BTreeMap<String, ParamValue>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ParamValue {
    Number(f32),
    Bool(bool),
    Text(String),
}

impl ParamValue {
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            ParamValue::Number(v) if v.is_finite() => Some(*v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            ParamValue::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            ParamValue::Text(v) => Some(v.as_str()),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamSpec {
    Number {
        default: f32,
        min: f32,
        max: f32,
        step: f32,
        #[serde(default)]
        unit: Option<String>,
    },
    Color {
        default: String,
    },
    Boolean {
        default: bool,
    },
    Select {
        default: String,
        options: Vec<String>,
    },
}

impl ParamSpec {
    pub fn default_value(&self) -> ParamValue {
        match self {
            ParamSpec::Number { default, .. } => ParamValue::Number(*default),
            ParamSpec::Color { default } => ParamValue::Text(default.clone()),
            ParamSpec::Boolean { default } => ParamValue::Bool(*default),
            ParamSpec::Select { default, .. } => ParamValue::Text(default.clone()),
        }
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            ParamSpec::Number { .. } => "number",
            ParamSpec::Color { .. } => "color",
            ParamSpec::Boolean { .. } => "boolean",
            ParamSpec::Select { .. } => "select",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ParamDef {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
    pub spec: ParamSpec,
}

impl ParamDef {
    pub fn default_value(&self) -> ParamValue {
        self.spec.default_value()
    }

    /// Coerce and range-check a value against this definition. Invalid input
    /// falls back to the default so wallpapers never see out-of-range values.
    pub fn clamp_value(&self, value: &ParamValue) -> ParamValue {
        match &self.spec {
            ParamSpec::Number { default, min, max, .. } => match value.as_f32() {
                Some(v) => ParamValue::Number(v.clamp(*min, *max)),
                None => ParamValue::Number(*default),
            },
            ParamSpec::Color { default } => match value.as_str().and_then(normalize_hex_color) {
                Some(v) => ParamValue::Text(v),
                None => ParamValue::Text(default.clone()),
            },
            ParamSpec::Boolean { default } => match value.as_bool() {
                Some(v) => ParamValue::Bool(v),
                None => ParamValue::Bool(*default),
            },
            ParamSpec::Select { default, options } => match value.as_str() {
                Some(v) if options.iter().any(|o| o == v) => ParamValue::Text(v.to_string()),
                _ => ParamValue::Text(default.clone()),
            },
        }
    }
}

fn default_true() -> bool {
    true
}
fn one() -> f32 {
    1.0
}
fn default_scale() -> f32 {
    1.0
}
fn default_palette() -> [String; 4] {
    [
        "#090b16".to_string(),
        "#ff7a59".to_string(),
        "#7de3d4".to_string(),
        "#f6c453".to_string(),
    ]
}
fn default_particle_count() -> u32 {
    600
}
fn default_particle_size() -> f32 {
    1.0
}
fn default_particle_speed() -> f32 {
    1.0
}
fn default_particle_drift() -> f32 {
    0.4
}
fn default_particle_turbulence() -> f32 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Transform {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default = "default_scale")]
    pub scale: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "one")]
    pub opacity: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Alpha,
    Additive,
    Screen,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LayerKind {
    Shader {
        source: String,
    },
    Particles {
        #[serde(default = "default_particle_count")]
        count: u32,
        #[serde(default = "default_color_a")]
        color_a: String,
        #[serde(default = "default_color_b")]
        color_b: String,
        #[serde(default = "default_particle_speed")]
        speed: f32,
        #[serde(default = "default_particle_size")]
        size: f32,
        #[serde(default = "default_particle_drift")]
        drift: f32,
        #[serde(default = "default_particle_turbulence")]
        turbulence: f32,
    },
    Image {
        asset: String,
    },
}

// The helper defaults for particle colors must be plain strings.
fn default_color_a() -> String {
    "#ff7a59".to_string()
}
fn default_color_b() -> String {
    "#f6c453".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Layer {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub blend: BlendMode,
    #[serde(default)]
    pub transform: Transform,
    /// Four colour slots passed to the layer as palette0..palette3.
    /// Each entry is a hex colour or `param:<key>` pointing at a colour param.
    #[serde(default = "default_palette")]
    pub palette: [String; 4],
    pub kind: LayerKind,
}

fn default_bloom() -> f32 {
    0.65
}
fn default_bloom_threshold() -> f32 {
    0.55
}
fn default_exposure() -> f32 {
    1.0
}
fn default_vignette() -> f32 {
    0.32
}
fn default_grain() -> f32 {
    0.035
}
fn default_chromatic() -> f32 {
    0.08
}
fn default_saturation() -> f32 {
    1.0
}
fn default_contrast() -> f32 {
    1.05
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PostFx {
    #[serde(default = "default_bloom")]
    pub bloom: f32,
    #[serde(default = "default_bloom_threshold")]
    pub bloom_threshold: f32,
    #[serde(default = "default_exposure")]
    pub exposure: f32,
    #[serde(default = "default_vignette")]
    pub vignette: f32,
    #[serde(default = "default_grain")]
    pub grain: f32,
    #[serde(default = "default_chromatic")]
    pub chromatic: f32,
    #[serde(default = "default_saturation")]
    pub saturation: f32,
    #[serde(default = "default_contrast")]
    pub contrast: f32,
}

impl Default for PostFx {
    fn default() -> Self {
        Self {
            bloom: default_bloom(),
            bloom_threshold: default_bloom_threshold(),
            exposure: default_exposure(),
            vignette: default_vignette(),
            grain: default_grain(),
            chromatic: default_chromatic(),
            saturation: default_saturation(),
            contrast: default_contrast(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GraphNode {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GraphEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default = "default_edge_input")]
    pub input: String,
}

fn default_edge_input() -> String {
    "a".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GraphOutput {
    pub id: String,
    /// `layer:<layer_id>:<slot>` or `post:<slot>`.
    pub slot: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub default: f32,
    /// Source node; when absent the default is used.
    #[serde(default)]
    pub node: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Graph {
    #[serde(default)]
    pub nodes: Vec<GraphNode>,
    #[serde(default)]
    pub edges: Vec<GraphEdge>,
    #[serde(default)]
    pub outputs: Vec<GraphOutput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotRef<'a> {
    Layer { layer: &'a str, prop: &'a str },
    Post { prop: &'a str },
}

/// Parse a graph output slot string.
pub fn parse_slot(slot: &str) -> Option<SlotRef<'_>> {
    let parts: Vec<&str> = slot.split(':').collect();
    match parts.as_slice() {
        ["layer", layer, prop] if !layer.is_empty() && LAYER_SLOTS.contains(prop) => {
            Some(SlotRef::Layer { layer, prop })
        }
        ["post", prop] if POST_SLOTS.contains(prop) => Some(SlotRef::Post { prop }),
        _ => None,
    }
}

pub fn layer_slot(layer: &str, prop: &str) -> String {
    format!("layer:{layer}:{prop}")
}

pub fn post_slot(prop: &str) -> String {
    format!("post:{prop}")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WallpaperDoc {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default)]
    pub parameters: Vec<ParamDef>,
    #[serde(default)]
    pub graph: Graph,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub post: PostFx,
    #[serde(default)]
    pub timeline: Timeline,
}

fn default_format() -> String {
    PACKAGE_FORMAT.to_string()
}
fn default_format_version() -> u32 {
    FORMAT_VERSION
}
fn default_version() -> String {
    "1.0.0".to_string()
}
fn default_accent() -> String {
    "#ff7a59".to_string()
}

impl WallpaperDoc {
    pub fn default_params(&self) -> ParamMap {
        self.parameters
            .iter()
            .map(|p| (p.key.clone(), p.default_value()))
            .collect()
    }

    /// Defaults merged with overrides, with every value clamped to its spec.
    pub fn resolve_params(&self, overrides: &ParamMap) -> ParamMap {
        let mut out = ParamMap::new();
        for def in &self.parameters {
            let value = overrides
                .get(&def.key)
                .map(|v| def.clamp_value(v))
                .unwrap_or_else(|| def.default_value());
            out.insert(def.key.clone(), value);
        }
        out
    }

    pub fn summary(&self) -> WallpaperSummary {
        WallpaperSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            author: self.author.clone(),
            version: self.version.clone(),
            tags: self.tags.clone(),
            accent: self.accent.clone(),
            builtin: false,
            modified: false,
            layer_count: self.layers.len(),
            node_count: self.graph.nodes.len(),
            has_timeline: self.timeline.tracks.iter().any(|t| !t.keys.is_empty()),
            audio_reactive: crate::validate::doc_has_audio_reactivity(self),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WallpaperSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub tags: Vec<String>,
    pub accent: String,
    pub builtin: bool,
    pub modified: bool,
    pub layer_count: usize,
    pub node_count: usize,
    pub has_timeline: bool,
    pub audio_reactive: bool,
}

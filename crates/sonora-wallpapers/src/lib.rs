//! Built-in Sonora wallpapers plus the starter template used by the Studio.
//!
//! Every wallpaper is a normal `WallpaperDoc`: its shaders live in
//! `shaders/*.wgsl` and its audio reactivity is expressed through the same
//! node graph a user would build in the node editor. Nothing here has special
//! privileges inside the engine, so every built-in doubles as a reference
//! package.

use std::collections::BTreeMap;

use sonora_core::{
    layer_slot, post_slot, BlendMode, Graph, GraphEdge, GraphNode, GraphOutput, Keyframe, Layer,
    LayerKind, ParamDef, ParamSpec, ParamValue, PostFx, Timeline, TimelineTrack, Transform,
    WallpaperDoc, FORMAT_VERSION, PACKAGE_FORMAT,
};

pub const BASS_BLOOM_SHADER: &str = include_str!("../shaders/bass_bloom.wgsl");
pub const SPECTRUM_TIDE_SHADER: &str = include_str!("../shaders/spectrum_tide.wgsl");
pub const AETHER_DUST_SHADER: &str = include_str!("../shaders/aether_dust.wgsl");
pub const NEON_LATTICE_SHADER: &str = include_str!("../shaders/neon_lattice.wgsl");
pub const LUMEN_RIPPLE_SHADER: &str = include_str!("../shaders/lumen_ripple.wgsl");
pub const STARTER_SHADER: &str = include_str!("../shaders/starter_reactive.wgsl");

pub const BUILTIN_IDS: [&str; 5] = [
    "bass-bloom",
    "spectrum-tide",
    "aether-dust",
    "neon-lattice",
    "lumen-ripple",
];
pub const DEFAULT_WALLPAPER_ID: &str = "bass-bloom";
pub const STARTER_TEMPLATE_ID: &str = "reactive-starter";

/// All built-in wallpapers, in library display order.
pub fn builtins() -> Vec<WallpaperDoc> {
    vec![
        bass_bloom(),
        spectrum_tide(),
        aether_dust(),
        neon_lattice(),
        lumen_ripple(),
    ]
}

pub fn builtin_by_id(id: &str) -> Option<WallpaperDoc> {
    builtins().into_iter().find(|doc| doc.id == id)
}

pub fn is_builtin_id(id: &str) -> bool {
    BUILTIN_IDS.contains(&id) || id == STARTER_TEMPLATE_ID
}

/// The blank-ish starting point the Studio duplicates when a user creates a
/// new wallpaper.
pub fn starter_template() -> WallpaperDoc {
    let mut g = GraphBuilder::new();
    add_common_sources(&mut g);
    let layer = "fx";
    add_layer_controls(&mut g, layer, "Waves", -300.0);
    add_post_controls(&mut g);
    WallpaperDoc {
        format: PACKAGE_FORMAT.into(),
        format_version: FORMAT_VERSION,
        id: STARTER_TEMPLATE_ID.into(),
        name: "Reactive Starter".into(),
        version: "1.0.0".into(),
        author: "Sonora".into(),
        description: "A clean starting point: one WGSL layer wired to bass, level and beat envelopes with full palette and post-processing controls.".into(),
        tags: vec!["template".into(), "starter".into()],
        accent: "#ff7a59".into(),
        parameters: standard_params(PaletteDefaults {
                bg: "#090b16",
                primary: "#ff7a59",
                secondary: "#7de3d4",
                accent: "#f6c453",
            }, 1.0, 0.55, 0.4),
        graph: g.build(),
        layers: vec![shader_layer("fx", "Reactive layer", STARTER_SHADER, BlendMode::Alpha, Transform::default())],
        post: PostFx {
            bloom: 0.65,
            bloom_threshold: 0.5,
            exposure: 1.0,
            vignette: 0.3,
            grain: 0.03,
            chromatic: 0.06,
            saturation: 1.05,
            contrast: 1.04,
        },
        timeline: Timeline {
            duration: 16.0,
            tracks: vec![scale_track("fx", 16.0, 1.0, 1.025, 1.0)],
        },
    }
}

// ---------------------------------------------------------------------------
// Built-in wallpapers
// ---------------------------------------------------------------------------

pub fn bass_bloom() -> WallpaperDoc {
    let mut g = GraphBuilder::new();
    add_common_sources(&mut g);
    add_layer_controls(&mut g, "core", "Bloom", -300.0);
    add_post_controls(&mut g);

    WallpaperDoc {
        format: PACKAGE_FORMAT.into(),
        format_version: FORMAT_VERSION,
        id: "bass-bloom".into(),
        name: "Bass Bloom".into(),
        version: "1.0.0".into(),
        author: "Sonora".into(),
        description: "A radial bloom of light that swells with every kick. Bass drives the reach of the petals, hi-hats scatter sparks and the beat fires a shock ring.".into(),
        tags: vec!["reactive".into(), "bloom".into(), "minimal".into()],
        accent: "#ff5f6d".into(),
        parameters: standard_params(PaletteDefaults {
                bg: "#0a0714",
                primary: "#ff5f6d",
                secondary: "#7b5cff",
                accent: "#ffd166",
            }, 1.0, 0.7, 0.45),
        graph: g.build(),
        layers: vec![shader_layer("core", "Bloom field", BASS_BLOOM_SHADER, BlendMode::Alpha, Transform::default())],
        post: PostFx {
            bloom: 0.8,
            bloom_threshold: 0.42,
            exposure: 1.05,
            vignette: 0.33,
            grain: 0.03,
            chromatic: 0.06,
            saturation: 1.1,
            contrast: 1.06,
        },
        timeline: Timeline {
            duration: 20.0,
            tracks: vec![scale_track("core", 20.0, 1.0, 1.03, 1.0)],
        },
    }
}

pub fn spectrum_tide() -> WallpaperDoc {
    let mut g = GraphBuilder::new();
    add_common_sources(&mut g);
    add_layer_controls(&mut g, "tide", "Tide", -300.0);
    add_post_controls(&mut g);

    WallpaperDoc {
        format: PACKAGE_FORMAT.into(),
        format_version: FORMAT_VERSION,
        id: "spectrum-tide".into(),
        name: "Spectrum Tide".into(),
        version: "1.0.0".into(),
        author: "Sonora".into(),
        description: "Layered ocean swells sculpted by all 32 spectrum bands. Lows roll across the horizon, highs sparkle on the crests and beats lift the foam line.".into(),
        tags: vec!["spectrum".into(), "ocean".into(), "wide".into()],
        accent: "#35e0c2".into(),
        parameters: standard_params(PaletteDefaults {
                bg: "#04151c",
                primary: "#35e0c2",
                secondary: "#4f8cff",
                accent: "#ffd166",
            }, 1.0, 0.6, 0.35),
        graph: g.build(),
        layers: vec![shader_layer("tide", "Spectrum waves", SPECTRUM_TIDE_SHADER, BlendMode::Alpha, Transform::default())],
        post: PostFx {
            bloom: 0.6,
            bloom_threshold: 0.48,
            exposure: 1.0,
            vignette: 0.3,
            grain: 0.025,
            chromatic: 0.05,
            saturation: 1.12,
            contrast: 1.05,
        },
        timeline: Timeline {
            duration: 18.0,
            tracks: vec![
                scale_track("tide", 18.0, 1.0, 1.022, 1.0),
                rotation_track("tide", 18.0, -0.012, 0.012, -0.012),
            ],
        },
    }
}

pub fn aether_dust() -> WallpaperDoc {
    let mut g = GraphBuilder::new();
    add_common_sources(&mut g);
    add_layer_controls(&mut g, "nebula", "Nebula", -300.0);
    // The particle layer shares speed/pulse/energy/glow/warp with the nebula,
    // but gets its own intensity from the smoothed level so quiet passages
    // leave the stars sharp against a dim sky.
    g.node("dust_level", "math.map_range", "Level → dust", 260.0, 760.0, &[
        ("in_min", pnum(0.0)),
        ("in_max", pnum(1.0)),
        ("out_min", pnum(0.35)),
        ("out_max", pnum(1.25)),
    ]);
    g.wire("lvl_s", "dust_level", "a");
    g.node("dust_int", "math.mul", "Dust intensity", 470.0, 760.0, &[]);
    g.wire("dust_level", "dust_int", "a");
    g.wire("p_int", "dust_int", "b");
    g.out("o_dust_int", &layer_slot("dust", "intensity"), "Dust brightness", 0.5, Some("dust_int"));
    g.out("o_dust_speed", &layer_slot("dust", "speed"), "Dust speed", 0.6, Some("speed_out"));
    g.out("o_dust_pulse", &layer_slot("dust", "pulse"), "Dust pulse", 0.0, Some("pulse_out"));
    g.out("o_dust_energy", &layer_slot("dust", "energy"), "Dust energy", 0.4, Some("energy_out"));
    g.out("o_dust_glow", &layer_slot("dust", "glow"), "Dust glow", 0.7, Some("glow_out"));
    g.out("o_dust_warp", &layer_slot("dust", "warp"), "Dust turbulence", 0.5, Some("p_warp"));
    add_post_controls(&mut g);

    let p = PaletteDefaults {
        bg: "#060914",
        primary: "#8b5cf6",
        secondary: "#ff6ad5",
        accent: "#ffd58a",
    };
    let palette = palette_refs();
    WallpaperDoc {
        format: PACKAGE_FORMAT.into(),
        format_version: FORMAT_VERSION,
        id: "aether-dust".into(),
        name: "Aether Dust".into(),
        version: "1.0.0".into(),
        author: "Sonora".into(),
        description: "A living nebula wrapped in drifting stardust. Bass swells the gas, mids twist the spiral arms and beats send a shock ring through 900 glowing particles.".into(),
        tags: vec!["particles".into(), "space".into(), "atmospheric".into()],
        accent: "#b48cff".into(),
        parameters: standard_params(p, 1.0, 0.85, 0.55),
        graph: g.build(),
        layers: vec![
            shader_layer("nebula", "Nebula", AETHER_DUST_SHADER, BlendMode::Alpha, Transform::default()),
            Layer {
                id: "dust".into(),
                name: "Stardust".into(),
                visible: true,
                blend: BlendMode::Additive,
                transform: Transform::default(),
                palette,
                kind: LayerKind::Particles {
                    count: 900,
                    color_a: "param:primary".into(),
                    color_b: "param:accent".into(),
                    speed: 0.9,
                    size: 1.0,
                    drift: 0.35,
                    turbulence: 1.0,
                },
            },
        ],
        post: PostFx {
            bloom: 0.9,
            bloom_threshold: 0.40,
            exposure: 1.05,
            vignette: 0.38,
            grain: 0.035,
            chromatic: 0.07,
            saturation: 1.15,
            contrast: 1.06,
        },
        timeline: Timeline {
            duration: 30.0,
            tracks: vec![
                scale_track("nebula", 30.0, 1.0, 1.04, 1.0),
                rotation_track("dust", 30.0, 0.0, 0.12, 0.0),
            ],
        },
    }
}

pub fn neon_lattice() -> WallpaperDoc {
    let mut g = GraphBuilder::new();
    add_common_sources(&mut g);
    add_layer_controls(&mut g, "corridor", "Corridor", -300.0);
    add_post_controls(&mut g);

    WallpaperDoc {
        format: PACKAGE_FORMAT.into(),
        format_version: FORMAT_VERSION,
        id: "neon-lattice".into(),
        name: "Neon Lattice".into(),
        version: "1.0.0".into(),
        author: "Sonora".into(),
        description: "A raymarched neon corridor flying through a lobed tunnel. Every gate ring listens to its own spectrum band, bass widens the walls and the beat flashes the core.".into(),
        tags: vec!["3d".into(), "neon".into(), "raymarch".into()],
        accent: "#ff2bd6".into(),
        parameters: standard_params(PaletteDefaults {
                bg: "#0b0418",
                primary: "#ff2bd6",
                secondary: "#00e5ff",
                accent: "#ffe45c",
            }, 1.0, 0.95, 0.4),
        graph: g.build(),
        layers: vec![shader_layer("corridor", "Neon tunnel", NEON_LATTICE_SHADER, BlendMode::Alpha, Transform::default())],
        post: PostFx {
            bloom: 0.95,
            bloom_threshold: 0.36,
            exposure: 1.0,
            vignette: 0.36,
            grain: 0.04,
            chromatic: 0.13,
            saturation: 1.15,
            contrast: 1.08,
        },
        timeline: Timeline {
            duration: 24.0,
            tracks: vec![scale_track("corridor", 24.0, 1.0, 1.025, 1.0)],
        },
    }
}

pub fn lumen_ripple() -> WallpaperDoc {
    let mut g = GraphBuilder::new();
    add_common_sources(&mut g);
    add_layer_controls(&mut g, "pool", "Pool", -300.0);
    add_post_controls(&mut g);

    WallpaperDoc {
        format: PACKAGE_FORMAT.into(),
        format_version: FORMAT_VERSION,
        id: "lumen-ripple".into(),
        name: "Lumen Ripple".into(),
        version: "1.0.0".into(),
        author: "Sonora".into(),
        description: "Silk-like caustic light drifting across a dark pool. Broad bands follow the bass, treble ignites fine filaments and each beat releases a concentric ripple.".into(),
        tags: vec!["caustics".into(), "organic".into(), "smooth".into()],
        accent: "#3fe0a8".into(),
        parameters: standard_params(PaletteDefaults {
                bg: "#071312",
                primary: "#3fe0a8",
                secondary: "#58b8ff",
                accent: "#ffe9a8",
            }, 1.0, 0.65, 0.55),
        graph: g.build(),
        layers: vec![shader_layer("pool", "Caustic pool", LUMEN_RIPPLE_SHADER, BlendMode::Alpha, Transform::default())],
        post: PostFx {
            bloom: 0.62,
            bloom_threshold: 0.5,
            exposure: 1.05,
            vignette: 0.3,
            grain: 0.03,
            chromatic: 0.04,
            saturation: 1.12,
            contrast: 1.05,
        },
        timeline: Timeline {
            duration: 22.0,
            tracks: vec![scale_track("pool", 22.0, 1.0, 1.035, 1.0)],
        },
    }
}

// ---------------------------------------------------------------------------
// Builder helpers
// ---------------------------------------------------------------------------

fn pnum(v: f32) -> ParamValue {
    ParamValue::Number(v)
}

fn ptext(s: &str) -> ParamValue {
    ParamValue::Text(s.to_string())
}

struct PaletteDefaults {
    bg: &'static str,
    primary: &'static str,
    secondary: &'static str,
    accent: &'static str,
}

fn palette_refs() -> [String; 4] {
    [
        "param:bg".into(),
        "param:primary".into(),
        "param:secondary".into(),
        "param:accent".into(),
    ]
}

fn num_param(key: &str, label: &str, desc: &str, default: f32, min: f32, max: f32, step: f32) -> ParamDef {
    ParamDef {
        key: key.into(),
        label: label.into(),
        description: Some(desc.into()),
        spec: ParamSpec::Number {
            default,
            min,
            max,
            step,
            unit: None,
        },
    }
}

fn color_param(key: &str, label: &str, desc: &str, default: &str) -> ParamDef {
    ParamDef {
        key: key.into(),
        label: label.into(),
        description: Some(desc.into()),
        spec: ParamSpec::Color { default: default.into() },
    }
}

/// The settings every built-in exposes: four palette colours plus intensity,
/// speed, audio sensitivity, glow and warp.
fn standard_params(p: PaletteDefaults, speed_default: f32, glow_default: f32, warp_default: f32) -> Vec<ParamDef> {
    vec![
        color_param("bg", "Background", "Deep base colour behind the layer.", p.bg),
        color_param("primary", "Primary", "Main light colour of the wallpaper.", p.primary),
        color_param("secondary", "Secondary", "Second accent used in blends and highlights.", p.secondary),
        color_param("accent", "Accent", "Brightest highlight colour, used for sparks and crests.", p.accent),
        num_param("intensity", "Intensity", "Overall brightness and strength of the visual response.", 1.0, 0.3, 2.0, 0.01),
        num_param("speed", "Speed", "Animation speed multiplier.", speed_default, 0.0, 2.0, 0.01),
        num_param("reactivity", "Audio sensitivity", "How strongly audio drives the wallpaper.", 1.0, 0.2, 2.5, 0.01),
        num_param("glow", "Glow", "Strength of bloom, halos and light bleed.", glow_default, 0.0, 2.0, 0.01),
        num_param("warp", "Warp", "Amount of organic distortion and turbulence.", warp_default, 0.0, 1.5, 0.01),
    ]
}

fn shader_layer(id: &str, name: &str, source: &str, blend: BlendMode, transform: Transform) -> Layer {
    Layer {
        id: id.into(),
        name: name.into(),
        visible: true,
        blend,
        transform,
        palette: palette_refs(),
        kind: LayerKind::Shader { source: source.into() },
    }
}

fn palette_map(pairs: &[(&str, ParamValue)]) -> BTreeMap<String, ParamValue> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
}

struct GraphBuilder {
    nodes: Vec<GraphNode>,
    edges: Vec<GraphEdge>,
    outputs: Vec<GraphOutput>,
    edge_seq: usize,
    out_seq: usize,
}

impl GraphBuilder {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            outputs: Vec::new(),
            edge_seq: 0,
            out_seq: 0,
        }
    }

    fn node(&mut self, id: &str, kind: &str, label: &str, x: f32, y: f32, params: &[(&str, ParamValue)]) -> &mut Self {
        self.nodes.push(GraphNode {
            id: id.into(),
            kind: kind.into(),
            label: label.into(),
            x,
            y,
            params: palette_map(params),
        });
        self
    }

    fn wire(&mut self, from: &str, to: &str, input: &str) -> &mut Self {
        self.edge_seq += 1;
        self.edges.push(GraphEdge {
            id: format!("e{}", self.edge_seq),
            from: from.into(),
            to: to.into(),
            input: input.into(),
        });
        self
    }

    fn out(&mut self, id: &str, slot: &str, label: &str, default: f32, node: Option<&str>) -> &mut Self {
        self.out_seq += 1;
        self.outputs.push(GraphOutput {
            id: id.into(),
            slot: slot.into(),
            label: label.into(),
            default,
            node: node.map(|n| n.into()),
        });
        self
    }

    fn out_layer(&mut self, layer: &str, prop: &str, label: &str, default: f32, node: &str) -> &mut Self {
        let id = format!("o{}", self.out_seq + 1);
        self.out(&id, &layer_slot(layer, prop), label, default, Some(node))
    }

    fn out_post(&mut self, prop: &str, label: &str, default: f32, node: &str) -> &mut Self {
        let id = format!("o{}", self.out_seq + 1);
        self.out(&id, &post_slot(prop), label, default, Some(node))
    }

    fn build(self) -> Graph {
        Graph {
            nodes: self.nodes,
            edges: self.edges,
            outputs: self.outputs,
        }
    }
}

/// Audio sensors, smoothing envelopes and parameter sources shared by every
/// built-in graph.
fn add_common_sources(g: &mut GraphBuilder) {
    g.node("bass", "audio.bass", "Bass", -640.0, -300.0, &[]);
    g.node("level", "audio.level", "Level", -640.0, -190.0, &[]);
    g.node("mid", "audio.mid", "Mid", -640.0, -80.0, &[]);
    g.node("treble", "audio.treble", "Treble", -640.0, 30.0, &[]);
    g.node("beat", "audio.beat", "Beat", -640.0, 140.0, &[]);

    g.node("lvl_s", "math.smooth", "Level envelope", -400.0, -190.0, &[
        ("attack", pnum(0.05)),
        ("release", pnum(0.28)),
    ]);
    g.wire("level", "lvl_s", "a");
    g.node("beat_s", "math.smooth", "Beat envelope", -400.0, 140.0, &[
        ("attack", pnum(0.012)),
        ("release", pnum(0.16)),
    ]);
    g.wire("beat", "beat_s", "a");

    g.node("p_react", "param", "Audio sensitivity", -640.0, 300.0, &[("key", ptext("reactivity"))]);
    g.node("p_int", "param", "Intensity", -640.0, 390.0, &[("key", ptext("intensity"))]);
    g.node("p_speed", "param", "Speed", -640.0, 480.0, &[("key", ptext("speed"))]);
    g.node("p_glow", "param", "Glow", -640.0, 570.0, &[("key", ptext("glow"))]);
    g.node("p_warp", "param", "Warp", -640.0, 660.0, &[("key", ptext("warp"))]);
}

/// Wire the shared reactive controls into one layer:
/// intensity (bass × sensitivity, scaled by the Intensity setting), speed
/// (level-modulated), pulse (beat envelope × sensitivity), energy (level),
/// glow (setting boosted by pulses) and warp (setting).
fn add_layer_controls(g: &mut GraphBuilder, layer: &str, title: &str, y: f32) {
    // Intensity chain.
    g.node("drive_bass", "math.mul", &format!("{title}: sensitivity × bass"), -160.0, y - 0.0, &[]);
    g.wire("bass", "drive_bass", "a");
    g.wire("p_react", "drive_bass", "b");
    g.node("drive_c", "math.clamp", "Clamp drive", 50.0, y, &[("min", pnum(0.0)), ("max", pnum(1.25))]);
    g.wire("drive_bass", "drive_c", "a");
    g.node("int_raw", "math.map_range", "Drive → intensity", 260.0, y, &[
        ("in_min", pnum(0.0)),
        ("in_max", pnum(1.25)),
        ("out_min", pnum(0.30)),
        ("out_max", pnum(1.35)),
    ]);
    g.wire("drive_c", "int_raw", "a");
    g.node("int_out", "math.mul", "Intensity out", 470.0, y, &[]);
    g.wire("int_raw", "int_out", "a");
    g.wire("p_int", "int_out", "b");
    g.out_layer(layer, "intensity", "Layer intensity", 0.5, "int_out");

    // Speed chain.
    g.node("speed_range", "math.map_range", "Level → speed", 260.0, y + 110.0, &[
        ("in_min", pnum(0.0)),
        ("in_max", pnum(1.0)),
        ("out_min", pnum(0.55)),
        ("out_max", pnum(1.15)),
    ]);
    g.wire("lvl_s", "speed_range", "a");
    g.node("speed_out", "math.mul", "Speed out", 470.0, y + 110.0, &[]);
    g.wire("speed_range", "speed_out", "a");
    g.wire("p_speed", "speed_out", "b");
    g.out_layer(layer, "speed", "Layer speed", 0.5, "speed_out");

    // Pulse chain.
    g.node("pulse_raw", "math.mul", "Sensitivity × beat", -160.0, y + 220.0, &[]);
    g.wire("beat_s", "pulse_raw", "a");
    g.wire("p_react", "pulse_raw", "b");
    g.node("pulse_out", "math.clamp", "Pulse out", 50.0, y + 220.0, &[("min", pnum(0.0)), ("max", pnum(1.8))]);
    g.wire("pulse_raw", "pulse_out", "a");
    g.out_layer(layer, "pulse", "Beat pulse", 0.0, "pulse_out");

    // Energy chain.
    g.node("energy_out", "math.map_range", "Level → energy", 260.0, y + 330.0, &[
        ("in_min", pnum(0.0)),
        ("in_max", pnum(1.0)),
        ("out_min", pnum(0.18)),
        ("out_max", pnum(1.20)),
    ]);
    g.wire("lvl_s", "energy_out", "a");
    g.out_layer(layer, "energy", "Sustained energy", 0.3, "energy_out");

    // Glow chain: mix the Glow setting towards a peak value as the beat hits.
    g.node("glow_peak", "const", "Glow peak", -160.0, y + 440.0, &[("value", pnum(1.6))]);
    g.node("glow_out", "math.mix", "Glow out", 260.0, y + 440.0, &[]);
    g.wire("p_glow", "glow_out", "a");
    g.wire("glow_peak", "glow_out", "b");
    g.wire("pulse_out", "glow_out", "t");
    g.out_layer(layer, "glow", "Layer glow", 0.7, "glow_out");

    // Warp passes straight through from the setting.
    g.out_layer(layer, "warp", "Layer warp", 0.4, "p_warp");
}

/// Bloom and chromatic aberration breathe with the beat envelope.
fn add_post_controls(g: &mut GraphBuilder) {
    g.node("bloom_out", "math.map_range", "Beat → bloom", 260.0, 560.0, &[
        ("in_min", pnum(0.0)),
        ("in_max", pnum(1.0)),
        ("out_min", pnum(0.45)),
        ("out_max", pnum(1.30)),
    ]);
    g.wire("beat_s", "bloom_out", "a");
    g.out_post("bloom", "Bloom", 0.7, "bloom_out");

    g.node("chroma_out", "math.map_range", "Beat → chromatic", 260.0, 670.0, &[
        ("in_min", pnum(0.0)),
        ("in_max", pnum(1.0)),
        ("out_min", pnum(0.04)),
        ("out_max", pnum(0.18)),
    ]);
    g.wire("beat_s", "chroma_out", "a");
    g.out_post("chromatic", "Chromatic aberration", 0.06, "chroma_out");
}

fn scale_track(layer: &str, duration: f32, a: f32, b: f32, c: f32) -> TimelineTrack {
    TimelineTrack {
        id: "scale".into(),
        target: format!("layer:{layer}:scale"),
        label: "Breathing scale".into(),
        keys: vec![
            Keyframe { t: 0.0, value: a },
            Keyframe { t: duration * 0.5, value: b },
            Keyframe { t: duration, value: c },
        ],
    }
}

fn rotation_track(layer: &str, duration: f32, a: f32, b: f32, c: f32) -> TimelineTrack {
    TimelineTrack {
        id: "rotation".into(),
        target: format!("layer:{layer}:rotation"),
        label: "Slow rotation".into(),
        keys: vec![
            Keyframe { t: 0.0, value: a },
            Keyframe { t: duration * 0.5, value: b },
            Keyframe { t: duration, value: c },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonora_core::{doc_has_audio_reactivity, eval_graph, validate_document, AudioFrame, GraphState, ParamMap};

    #[test]
    fn all_builtins_are_valid_and_audio_reactive() {
        let docs = builtins();
        assert_eq!(docs.len(), 5);
        let mut ids = Vec::new();
        for doc in &docs {
            validate_document(doc).unwrap_or_else(|e| panic!("{} is invalid: {e}", doc.id));
            assert!(doc_has_audio_reactivity(doc), "{} must be audio reactive", doc.id);
            assert!(!doc.layers.is_empty());
            assert!(doc.parameters.len() >= 4);
            assert!(doc.timeline.tracks.iter().all(|t| !t.keys.is_empty()));
            ids.push(doc.id.clone());
        }
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 5, "built-in ids must be unique");
        assert!(builtin_by_id(DEFAULT_WALLPAPER_ID).is_some());
        assert!(is_builtin_id("aether-dust"));
        assert!(is_builtin_id("reactive-starter"));
    }

    #[test]
    fn starter_template_is_valid_and_reactive() {
        let doc = starter_template();
        validate_document(&doc).expect("starter template validates");
        assert!(doc_has_audio_reactivity(&doc));
        assert_eq!(doc.id, STARTER_TEMPLATE_ID);
    }

    #[test]
    fn aether_dust_has_shader_and_particle_layers() {
        let doc = aether_dust();
        assert_eq!(doc.layers.len(), 2);
        assert!(matches!(doc.layers[0].kind, LayerKind::Shader { .. }));
        assert!(matches!(doc.layers[1].kind, LayerKind::Particles { count: 900, .. }));
    }

    #[test]
    fn audio_changes_slot_values_for_every_builtin() {
        for doc in builtins().into_iter().chain(std::iter::once(starter_template())) {
            let params = doc.default_params();
            let mut silent_state = GraphState::default();
            let silent = eval_graph(&doc.graph, &params, &AudioFrame::silent(), 1.0, 0.016, &mut silent_state).unwrap();
            let mut demo_state = GraphState::default();
            // Two frames so the envelope followers have caught up.
            let _ = eval_graph(&doc.graph, &params, &AudioFrame::demo_at(0.0), 1.0, 0.016, &mut demo_state).unwrap();
            let demo = eval_graph(&doc.graph, &params, &AudioFrame::demo_at(0.03), 1.016, 0.016, &mut demo_state).unwrap();

            let mut changed = 0usize;
            for (slot, &demo_value) in &demo.slots {
                let silent_value = silent.slots.get(slot).copied().unwrap_or(f32::NAN);
                if (demo_value - silent_value).abs() > 0.05 {
                    changed += 1;
                }
            }
            assert!(changed >= 4, "{}: only {changed} slots react to audio ({:?})", doc.id, demo.slots);

            let pulse_layer = doc
                .layers
                .iter()
                .find(|l| matches!(l.kind, LayerKind::Shader { .. }))
                .map(|l| l.id.clone())
                .unwrap();
            let pulse_silent = silent.slots.get(&layer_slot(&pulse_layer, "pulse")).copied().unwrap_or(0.0);
            let pulse_demo = demo.slots.get(&layer_slot(&pulse_layer, "pulse")).copied().unwrap_or(0.0);
            assert!(pulse_demo > pulse_silent + 0.1, "{}: beat pulse must rise on the beat", doc.id);
        }
    }

    #[test]
    fn params_reach_the_graph_and_clamp() {
        let doc = bass_bloom();
        let mut overrides = ParamMap::new();
        overrides.insert("intensity".into(), ParamValue::Number(5.0)); // clamps to 2.0
        overrides.insert("reactivity".into(), ParamValue::Number(0.0)); // clamps to 0.2
        let resolved = doc.resolve_params(&overrides);
        assert_eq!(resolved.get("intensity").and_then(|v| v.as_f32()), Some(2.0));
        assert_eq!(resolved.get("reactivity").and_then(|v| v.as_f32()), Some(0.2));
        let mut state = GraphState::default();
        let eval = eval_graph(&doc.graph, &resolved, &AudioFrame::silent(), 0.0, 0.016, &mut state).unwrap();
        // Silent intensity output = 0.30 * 2.0 = 0.60.
        let v = eval.slots.get(&layer_slot("core", "intensity")).copied().unwrap();
        assert!((v - 0.60).abs() < 0.02, "got {v}");
    }
}

//! Shared contracts for Sonora: audio frame, wallpaper document model,
//! node-graph evaluation, shader validation, package format and settings.

pub mod audio;
pub mod graph;
pub mod model;
pub mod package;
pub mod settings;
pub mod shader;
pub mod timeline;
pub mod validate;

pub use audio::{AudioFrame, BAND_COUNT, WAVE_COUNT};
pub use graph::{eval_graph, node_spec, NodeSpec, GraphEval, GraphState, NODE_SPECS};
pub use model::{
    layer_slot, parse_slot, post_slot, BlendMode, Graph, GraphEdge, GraphNode, GraphOutput, Layer,
    LayerKind, ParamDef, ParamMap, ParamSpec, ParamValue, PostFx, SlotRef, Transform, WallpaperDoc,
    WallpaperSummary, FORMAT_VERSION, LAYER_SLOTS, MAX_LAYERS, MAX_NODES, PACKAGE_FORMAT, POST_SLOTS,
};
pub use shader::resolve_color_spec;
pub use package::{pack_document, unpack_package, PackageError, UnpackedPackage};
pub use settings::{
    AudioSettings, AudioSource, MonitorStatus, PerformanceProfile, Settings, WorkerStatus,
};
pub use timeline::{Keyframe, Timeline, TimelineTrack};
pub use shader::{validate_shader, IMAGE_LAYER_SHADER, SHADER_PRELUDE};
pub use validate::{doc_has_audio_reactivity, validate_document, validate_issues, ValidationError};

//! GPU rendering engine (wgpu/WGSL) for Sonora wallpapers.
//!
//! The renderer composites shader, particle and image layers into an HDR
//! scene target, runs a bloom + colour-grade post chain into an LDR target,
//! and either presents that to a desktop surface or reads it back for live
//! previews, thumbnails and tests.

mod gpu;
mod instance;
mod particles;
mod shaders;
mod viewport;

pub use gpu::{GpuContext, GpuInfo, RenderError, Renderer};
pub use instance::WallpaperInstance;
pub use viewport::{
    encode_jpeg, encode_png, render_thumbnail, Readback, Viewport,
};

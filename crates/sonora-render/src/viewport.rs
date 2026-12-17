use std::collections::BTreeMap;

use image::ImageEncoder;
use sonora_core::{AudioFrame, ParamMap, WallpaperDoc};

use crate::gpu::{RenderError, Renderer};
use crate::instance::{LayerDraw, WallpaperInstance};

/// CPU copy of a rendered frame, tightly packed RGBA8 (sRGB encoded).
#[derive(Clone, Debug)]
pub struct Readback {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

fn make_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
    label: &str,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn post_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    tex_a: &wgpu::TextureView,
    tex_b: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    label: &str,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(tex_a),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(tex_b),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn fullscreen_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
}

/// Render targets and post-processing state for one output (a monitor or a
/// preview/thumbnail). Internal resolution follows the adaptive render scale;
/// presenting to a surface scales up to the surface size.
pub struct Viewport {
    base_width: u32,
    base_height: u32,
    scale: f32,
    width: u32,
    height: u32,
    scene_w: u32,
    scene_h: u32,
    bloom_w: u32,
    bloom_h: u32,
    ldr_texture: wgpu::Texture,
    post_ubo: wgpu::Buffer,
    threshold_bg: wgpu::BindGroup,
    blur_h_bg: wgpu::BindGroup,
    blur_v_bg: wgpu::BindGroup,
    final_bg: wgpu::BindGroup,
    blit_bg: wgpu::BindGroup,
    readback_pitch: u32,
    readback_buffer: wgpu::Buffer,
    _textures: Vec<wgpu::Texture>,
    _views: Vec<wgpu::TextureView>,
}

impl Viewport {
    pub fn new(renderer: &Renderer, width: u32, height: u32, scale: f32) -> Self {
        let device = &renderer.gpu.device;
        let base_width = width.max(1);
        let base_height = height.max(1);
        let scale = if scale.is_finite() { scale.clamp(0.25, 1.0) } else { 1.0 };
        let scene_w = ((base_width as f32) * scale).round().max(16.0) as u32;
        let scene_h = ((base_height as f32) * scale).round().max(16.0) as u32;
        let bloom_w = (scene_w / 2).max(8);
        let bloom_h = (scene_h / 2).max(8);
        let hdr = wgpu::TextureFormat::Rgba16Float;
        let ldr = wgpu::TextureFormat::Rgba8UnormSrgb;
        let sampled = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;

        let scene_tex = make_texture(device, scene_w, scene_h, hdr, sampled | wgpu::TextureUsages::COPY_SRC, "sonora-scene-hdr");
        let bloom_a = make_texture(device, bloom_w, bloom_h, hdr, sampled, "sonora-bloom-a");
        let bloom_b = make_texture(device, bloom_w, bloom_h, hdr, sampled, "sonora-bloom-b");
        let ldr_tex = make_texture(device, scene_w, scene_h, ldr, sampled | wgpu::TextureUsages::COPY_SRC, "sonora-ldr");

        let scene_view = scene_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bloom_a_view = bloom_a.create_view(&wgpu::TextureViewDescriptor::default());
        let bloom_b_view = bloom_b.create_view(&wgpu::TextureViewDescriptor::default());
        let ldr_view = ldr_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let post_ubo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sonora-post-uniforms"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let threshold_bg = post_bind_group(device, &renderer.post_layout, &post_ubo, &scene_view, &renderer.dummy_post_view, &renderer.sampler, "sonora-threshold-bg");
        let blur_h_bg = post_bind_group(device, &renderer.post_layout, &post_ubo, &bloom_a_view, &renderer.dummy_post_view, &renderer.sampler, "sonora-blur-h-bg");
        let blur_v_bg = post_bind_group(device, &renderer.post_layout, &post_ubo, &bloom_b_view, &renderer.dummy_post_view, &renderer.sampler, "sonora-blur-v-bg");
        let final_bg = post_bind_group(device, &renderer.post_layout, &post_ubo, &scene_view, &bloom_a_view, &renderer.sampler, "sonora-final-bg");
        let blit_bg = post_bind_group(device, &renderer.post_layout, &post_ubo, &ldr_view, &renderer.dummy_post_view, &renderer.sampler, "sonora-blit-bg");

        let readback_pitch = (scene_w * 4).div_ceil(256) * 256;
        let readback_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sonora-readback"),
            size: (readback_pitch as u64) * (scene_h as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let views = vec![
            ldr_view.clone(),
            bloom_a_view.clone(),
            scene_view.clone(),
            bloom_b_view.clone(),
        ];
        let textures = vec![scene_tex.clone(), bloom_a.clone(), bloom_b.clone(), ldr_tex.clone()];
        let _ = (&scene_tex, &bloom_a, &bloom_b, &ldr_tex, &scene_view, &bloom_a_view, &bloom_b_view, &ldr_view);
        let _ = (scene_tex, bloom_a, bloom_b, ldr_tex, scene_view, bloom_a_view, bloom_b_view);

        Self {
            base_width,
            base_height,
            scale,
            width: scene_w,
            height: scene_h,
            scene_w,
            scene_h,
            bloom_w,
            bloom_h,
            ldr_texture: textures[3].clone(),
            post_ubo,
            threshold_bg,
            blur_h_bg,
            blur_v_bg,
            final_bg,
            blit_bg,
            readback_pitch,
            readback_buffer,
            _textures: textures,
            _views: views,
        }
    }

    /// Change output size or render scale, recreating targets and bind groups.
    pub fn resize(&mut self, renderer: &Renderer, width: u32, height: u32, scale: f32) {
        let width = width.max(1);
        let height = height.max(1);
        let scale = if scale.is_finite() { scale.clamp(0.25, 1.0) } else { 1.0 };
        if self.base_width == width && self.base_height == height && (self.scale - scale).abs() < 0.001 {
            return;
        }
        *self = Self::new(renderer, width, height, scale);
    }

    pub fn base_size(&self) -> (u32, u32) {
        (self.base_width, self.base_height)
    }

    /// Internal (scaled) resolution actually rendered.
    pub fn internal_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Render one frame of the wallpaper into the internal LDR target.
    pub fn render(
        &mut self,
        renderer: &Renderer,
        instance: &mut WallpaperInstance,
        frame: &AudioFrame,
        time: f32,
        dt: f32,
        timeline_pos: f32,
    ) -> Result<(), RenderError> {
        instance.prepare(renderer, self.scene_w, self.scene_h, frame, time, dt, timeline_pos)?;
        let post = instance.post_values();
        let post_u = [
            post.exposure,
            post.bloom,
            post.bloom_threshold,
            post.vignette,
            post.grain,
            post.chromatic,
            post.saturation,
            post.contrast,
            time,
            1.0 / self.bloom_w as f32,
            1.0 / self.bloom_h as f32,
            self.scene_w as f32 / self.scene_h.max(1) as f32,
        ];
        renderer.gpu.queue.write_buffer(&self.post_ubo, 0, bytemuck::cast_slice(&post_u));

        let gpu = &renderer.gpu;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sonora-frame-encoder"),
        });

        // 1. Scene: composite visible layers into the HDR target.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sonora-scene-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self._views.get(2).expect("scene view"),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for (idx, rt) in instance.layers.iter().enumerate() {
                let layer = &instance.doc.layers[idx];
                if !layer.visible || instance.layer_opacity[idx] <= 0.0 {
                    continue;
                }
                match &rt.draw {
                    LayerDraw::Layer { bind_group, .. } => {
                        if let Some(key) = rt.pipeline_key {
                            if let Some(pipeline) = renderer.layer_pipeline(key) {
                                pass.set_pipeline(pipeline);
                                pass.set_bind_group(0, bind_group, &[]);
                                pass.draw(0..3, 0..1);
                            }
                        }
                    }
                    LayerDraw::Particles(system) => {
                        if rt.active_particles > 0 {
                            pass.set_pipeline(&renderer.particle_pipeline);
                            pass.set_vertex_buffer(0, system.buffer().slice(..));
                            pass.draw(0..6, 0..rt.active_particles);
                        }
                    }
                }
            }
        }

        // 2. Bloom: threshold + downsample, separable Gaussian blur.
        fullscreen_pass(&mut encoder, "sonora-bloom-threshold", &self._views[1], &renderer.bloom_threshold_pipeline, &self.threshold_bg);
        // H: bloom_a -> bloom_b ; V: bloom_b -> bloom_a
        {
            // The render pass target for H is bloom_b (views[3]); bind group reads bloom_a.
            let temp_b_view = self._views[3].clone();
            fullscreen_pass(&mut encoder, "sonora-bloom-blur-h", &temp_b_view, &renderer.bloom_blur_pipeline, &self.blur_h_bg);
        }
        fullscreen_pass(&mut encoder, "sonora-bloom-blur-v", &self._views[1], &renderer.bloom_blur_pipeline, &self.blur_v_bg);

        // 3. Final composite to LDR sRGB.
        fullscreen_pass(&mut encoder, "sonora-final-pass", &self._views[0], &renderer.final_pipeline, &self.final_bg);

        gpu.queue.submit(Some(encoder.finish()));
        Ok(())
    }

    /// Copy the internal LDR target to the GPU readback buffer and return tightly
    /// packed RGBA8 pixels. Blocks until the map completes; used by previews,
    /// thumbnails and tests, not by the desktop presentation path.
    pub fn read_rgba(&mut self, renderer: &Renderer) -> Result<Readback, RenderError> {
        let gpu = &renderer.gpu;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sonora-readback-encoder"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.ldr_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.readback_pitch),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit(Some(encoder.finish()));

        let slice = self.readback_buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Readback(format!("{e:?}")))?;
        rx.recv()
            .map_err(|e| RenderError::Readback(e.to_string()))?
            .map_err(|e| RenderError::Readback(e.to_string()))?;

        let mapped = slice
            .get_mapped_range()
            .map_err(|e| RenderError::Readback(format!("{e:?}")))?;
        let row_bytes = self.width as usize * 4;
        let mut pixels = Vec::with_capacity(row_bytes * self.height as usize);
        for y in 0..self.height as usize {
            let start = y * self.readback_pitch as usize;
            let end = start + row_bytes;
            if end > mapped.len() {
                break;
            }
            pixels.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        self.readback_buffer.unmap();
        if pixels.len() != row_bytes * self.height as usize {
            return Err(RenderError::Readback(format!(
                "short readback: got {} bytes, expected {}",
                pixels.len(),
                row_bytes * self.height as usize
            )));
        }
        Ok(Readback {
            width: self.width,
            height: self.height,
            pixels,
        })
    }

    /// Present the last rendered LDR frame to a surface texture view (scaled
    /// to the surface). The caller must acquire and present the surface texture.
    pub fn blit(
        &self,
        renderer: &mut Renderer,
        target_view: &wgpu::TextureView,
        target_format: wgpu::TextureFormat,
    ) -> Result<(), RenderError> {
        renderer.ensure_blit_pipeline(target_format)?;
        let pipeline = renderer
            .blit_pipeline(target_format)
            .ok_or_else(|| RenderError::Surface(format!("no blit pipeline for {target_format:?}")))?;
        let device = &renderer.gpu.device;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sonora-blit-encoder"),
        });
        fullscreen_pass(&mut encoder, "sonora-blit-pass", target_view, pipeline, &self.blit_bg);
        renderer.gpu.queue.submit(Some(encoder.finish()));
        Ok(())
    }
}

/// Render a single offscreen frame of a document at `width`×`height` and
/// return RGBA8 pixels. Used for library previews, thumbnails and tests.
#[allow(clippy::too_many_arguments)]
pub fn render_thumbnail(
    renderer: &mut Renderer,
    doc: &WallpaperDoc,
    params: &ParamMap,
    assets: &BTreeMap<String, Vec<u8>>,
    width: u32,
    height: u32,
    frame: &AudioFrame,
    time: f32,
) -> Result<Readback, RenderError> {
    let mut viewport = Viewport::new(renderer, width, height, 1.0);
    let mut instance = WallpaperInstance::new(renderer, doc.clone(), params, assets)?;
    viewport.render(renderer, &mut instance, frame, time, 1.0 / 60.0, time)?;
    viewport.read_rgba(renderer)
}

/// Encode RGBA8 pixels as JPEG.
pub fn encode_jpeg(readback: &Readback, quality: u8) -> Result<Vec<u8>, RenderError> {
    let mut rgb = Vec::with_capacity((readback.width * readback.height * 3) as usize);
    for px in readback.pixels.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100));
    encoder
        .encode(&rgb, readback.width, readback.height, image::ExtendedColorType::Rgb8)
        .map_err(|e| RenderError::Image(format!("JPEG encode failed: {e}")))?;
    Ok(out)
}

/// Encode RGBA8 pixels as PNG.
pub fn encode_png(readback: &Readback) -> Result<Vec<u8>, RenderError> {
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder
        .write_image(&readback.pixels, readback.width, readback.height, image::ExtendedColorType::Rgba8)
        .map_err(|e| RenderError::Image(format!("PNG encode failed: {e}")))?;
    Ok(out)
}

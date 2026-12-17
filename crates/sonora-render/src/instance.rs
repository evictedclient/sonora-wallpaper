use std::collections::BTreeMap;

use sonora_core::{
    eval_graph, layer_slot, post_slot, resolve_color_spec, validate_document, AudioFrame, GraphEval,
    GraphState, LayerKind, ParamMap, Transform, WallpaperDoc, IMAGE_LAYER_SHADER,
};

use crate::gpu::{RenderError, Renderer};
use crate::particles::ParticleSystem;

pub(crate) const UNIFORM_FLOATS: usize = 80; // 12 vec4 + 8 vec4 spectrum = 320 bytes

pub(crate) enum LayerDraw {
    Layer {
        uniform: wgpu::Buffer,
        bind_group: wgpu::BindGroup,
    },
    Particles(ParticleSystem),
}

pub(crate) struct LayerRuntime {
    pub pipeline_key: Option<(u64, u8)>,
    pub draw: LayerDraw,
    pub active_particles: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PostValues {
    pub exposure: f32,
    pub bloom: f32,
    pub bloom_threshold: f32,
    pub vignette: f32,
    pub grain: f32,
    pub chromatic: f32,
    pub saturation: f32,
    pub contrast: f32,
}

impl PostValues {
    fn from_doc(doc: &WallpaperDoc) -> Self {
        Self {
            exposure: doc.post.exposure,
            bloom: doc.post.bloom,
            bloom_threshold: doc.post.bloom_threshold,
            vignette: doc.post.vignette,
            grain: doc.post.grain,
            chromatic: doc.post.chromatic,
            saturation: doc.post.saturation,
            contrast: doc.post.contrast,
        }
    }

    fn clamp(&mut self) {
        self.exposure = self.exposure.clamp(0.05, 6.0);
        self.bloom = self.bloom.clamp(0.0, 3.0);
        self.bloom_threshold = self.bloom_threshold.clamp(0.0, 2.0);
        self.vignette = self.vignette.clamp(0.0, 1.0);
        self.grain = self.grain.clamp(0.0, 0.5);
        self.chromatic = self.chromatic.clamp(0.0, 1.0);
        self.saturation = self.saturation.clamp(0.0, 2.5);
        self.contrast = self.contrast.clamp(0.2, 3.0);
    }
}

fn create_uniform_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn layer_bind_group(renderer: &Renderer, uniform: &wgpu::Buffer, view: &wgpu::TextureView) -> wgpu::BindGroup {
    renderer.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sonora-layer-bind-group"),
        layout: &renderer.layer_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&renderer.sampler),
            },
        ],
    })
}

fn decode_image(layer_id: &str, asset: &str, bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), RenderError> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| RenderError::Image(format!("layer `{layer_id}` asset `{asset}`: {e}")))?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| RenderError::Image(format!("layer `{layer_id}` asset `{asset}`: {e}")))?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 || (w as u64) * (h as u64) > 33_554_432 {
        return Err(RenderError::Image(format!(
            "layer `{layer_id}` asset `{asset}` is {w}×{h}; the limit is 8192 px per side and 33.5 megapixels"
        )));
    }
    let img = image::load_from_memory(bytes)
        .map_err(|e| RenderError::Image(format!("layer `{layer_id}` asset `{asset}`: {e}")))?;
    Ok((w, h, img.to_rgba8().into_raw()))
}

fn create_image_texture(renderer: &Renderer, layer_id: &str, asset: &str, bytes: &[u8]) -> Result<(wgpu::Texture, wgpu::TextureView), RenderError> {
    let (w, h, rgba) = decode_image(layer_id, asset, bytes)?;
    let device = &renderer.gpu.device;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sonora-image-layer"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    // write_texture expects 256-byte aligned rows.
    let row_bytes = (w as usize) * 4;
    let pitch = row_bytes.div_ceil(256) * 256;
    let mut padded = vec![0u8; pitch * h as usize];
    for y in 0..h as usize {
        padded[y * pitch..y * pitch + row_bytes].copy_from_slice(&rgba[y * row_bytes..(y + 1) * row_bytes]);
    }
    renderer.gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &padded,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(pitch as u32),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Ok((texture, view))
}

/// A compiled wallpaper document bound to GPU resources. Recreate it when the
/// document changes; call `update_params` for cheap live parameter edits.
pub struct WallpaperInstance {
    pub doc: WallpaperDoc,
    pub params: ParamMap,
    graph_state: GraphState,
    graph_eval: GraphEval,
    pub(crate) layers: Vec<LayerRuntime>,
    pub(crate) layer_opacity: Vec<f32>,
    pub(crate) post: PostValues,
    /// Keep image layer textures alive alongside their bind groups.
    _image_textures: Vec<wgpu::Texture>,
    slots: BTreeMap<String, f32>,
    timeline_pos: f32,
}

impl WallpaperInstance {
    pub fn new(
        renderer: &mut Renderer,
        doc: WallpaperDoc,
        params: &ParamMap,
        assets: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Self, RenderError> {
        validate_document(&doc).map_err(|e| RenderError::Invalid(e.to_string()))?;
        let resolved = doc.resolve_params(params);
        let mut layers = Vec::with_capacity(doc.layers.len());
        let mut image_textures = Vec::new();

        for layer in &doc.layers {
            match &layer.kind {
                LayerKind::Shader { source } => {
                    let key = renderer.layer_pipeline_key(source, layer.blend)?;
                    let uniform = create_uniform_buffer(&renderer.gpu.device, "sonora-layer-uniforms", (UNIFORM_FLOATS * 4) as u64);
                    let bind_group = layer_bind_group(renderer, &uniform, &renderer.dummy_layer_view);
                    layers.push(LayerRuntime {
                        pipeline_key: Some(key),
                        draw: LayerDraw::Layer { uniform, bind_group },
                        active_particles: 0,
                    });
                }
                LayerKind::Image { asset } => {
                    let bytes = assets.get(asset).ok_or_else(|| {
                        RenderError::Image(format!("layer `{}` needs image asset `{asset}`, which is missing", layer.id))
                    })?;
                    let (texture, view) = create_image_texture(renderer, &layer.id, asset, bytes)?;
                    let key = renderer.layer_pipeline_key(IMAGE_LAYER_SHADER, layer.blend)?;
                    let uniform = create_uniform_buffer(&renderer.gpu.device, "sonora-image-uniforms", (UNIFORM_FLOATS * 4) as u64);
                    let bind_group = layer_bind_group(renderer, &uniform, &view);
                    image_textures.push(texture);
                    layers.push(LayerRuntime {
                        pipeline_key: Some(key),
                        draw: LayerDraw::Layer { uniform, bind_group },
                        active_particles: 0,
                    });
                }
                LayerKind::Particles { count, .. } => {
                    let scaled = ((*count as f32) * renderer.particle_scale.clamp(0.1, 1.0)).round() as u32;
                    let system = ParticleSystem::new(&renderer.gpu.device, &layer.id, scaled.clamp(1, 4096));
                    layers.push(LayerRuntime {
                        pipeline_key: None,
                        draw: LayerDraw::Particles(system),
                        active_particles: 0,
                    });
                }
            }
        }

        let post = PostValues::from_doc(&doc);
        let mut instance = Self {
            layer_opacity: vec![1.0; layers.len()],
            doc,
            params: resolved,
            graph_state: GraphState::default(),
            graph_eval: GraphEval::default(),
            layers,
            post,
            _image_textures: image_textures,
            slots: BTreeMap::new(),
            timeline_pos: 0.0,
        };
        // Populate slots immediately so the first render has sane values.
        instance.slots = instance
            .doc
            .graph
            .outputs
            .iter()
            .map(|o| (o.slot.clone(), o.default))
            .collect();
        Ok(instance)
    }

    /// Replace parameter overrides without recompiling shaders or reloading
    /// textures. Graph outputs, palettes and particle colours update live.
    pub fn update_params(&mut self, params: &ParamMap) {
        self.params = self.doc.resolve_params(params);
    }

    pub fn eval(&self) -> &GraphEval {
        &self.graph_eval
    }

    pub(crate) fn post_values(&self) -> PostValues {
        self.post
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        &mut self,
        renderer: &Renderer,
        width: u32,
        height: u32,
        frame: &AudioFrame,
        time: f32,
        dt: f32,
        timeline_pos: f32,
    ) -> Result<(), RenderError> {
        let eval = eval_graph(&self.doc.graph, &self.params, frame, time, dt, &mut self.graph_state)
            .map_err(|e| RenderError::Invalid(format!("graph evaluation failed: {e}")))?;
        self.graph_eval = eval;
        self.slots = self.graph_eval.slots.clone();

        let duration = self.doc.timeline.duration.max(0.001);
        self.timeline_pos = timeline_pos.rem_euclid(duration);
        let timeline = self.doc.timeline.sample(self.timeline_pos, true);

        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let aspect = w / h;

        // Post-processing values: static -> graph outputs -> timeline overrides.
        let mut post = PostValues::from_doc(&self.doc);
        let slot_or = |name: &str, fallback: f32| self.slots.get(&post_slot(name)).copied().unwrap_or(fallback);
        post.bloom = slot_or("bloom", post.bloom);
        post.vignette = slot_or("vignette", post.vignette);
        post.exposure = slot_or("exposure", post.exposure);
        post.grain = slot_or("grain", post.grain);
        post.chromatic = slot_or("chromatic", post.chromatic);
        post.saturation = slot_or("saturation", post.saturation);
        if let Some(v) = timeline.get("post:bloom") {
            post.bloom = *v;
        }
        if let Some(v) = timeline.get("post:vignette") {
            post.vignette = *v;
        }
        if let Some(v) = timeline.get("post:exposure") {
            post.exposure = *v;
        }
        if let Some(v) = timeline.get("post:grain") {
            post.grain = *v;
        }
        if let Some(v) = timeline.get("post:chromatic") {
            post.chromatic = *v;
        }
        if let Some(v) = timeline.get("post:saturation") {
            post.saturation = *v;
        }
        post.clamp();
        self.post = post;

        let slots = self.slots.clone();
        let tl_pos = self.timeline_pos;
        let queue = &renderer.gpu.queue;

        for (idx, rt) in self.layers.iter_mut().enumerate() {
            let layer = &self.doc.layers[idx];
            let id = layer.id.as_str();

            let mut transform: Transform = layer.transform.clone();
            if let Some(v) = timeline.get(&format!("layer:{id}:x")) {
                transform.x = *v;
            }
            if let Some(v) = timeline.get(&format!("layer:{id}:y")) {
                transform.y = *v;
            }
            if let Some(v) = timeline.get(&format!("layer:{id}:scale")) {
                transform.scale = *v;
            }
            if let Some(v) = timeline.get(&format!("layer:{id}:rotation")) {
                transform.rotation = *v;
            }
            if let Some(v) = timeline.get(&format!("layer:{id}:opacity")) {
                transform.opacity = *v;
            }
            transform.scale = transform.scale.clamp(0.05, 8.0);
            transform.opacity = transform.opacity.clamp(0.0, 1.0);
            self.layer_opacity[idx] = transform.opacity;

            let get_slot = |prop: &str, default: f32| slots.get(&layer_slot(id, prop)).copied().unwrap_or(default);
            let controls = [
                get_slot("intensity", 0.6),
                get_slot("speed", 0.5),
                get_slot("pulse", 0.0),
                get_slot("energy", 0.5),
            ];
            let extra = [
                get_slot("hue", 0.0),
                get_slot("glow", 0.55),
                get_slot("warp", 0.35),
                get_slot("reveal", 1.0),
            ];

            match (&layer.kind, &mut rt.draw) {
                (
                    LayerKind::Shader { .. } | LayerKind::Image { .. },
                    LayerDraw::Layer { uniform, .. },
                ) => {
                    let palette: [[f32; 3]; 4] = [
                        resolve_color_spec(&layer.palette[0], &self.params),
                        resolve_color_spec(&layer.palette[1], &self.params),
                        resolve_color_spec(&layer.palette[2], &self.params),
                        resolve_color_spec(&layer.palette[3], &self.params),
                    ];
                    let mut u = [0.0f32; UNIFORM_FLOATS];
                    u[0] = w;
                    u[1] = h;
                    u[2] = 1.0 / w;
                    u[3] = 1.0 / h;
                    u[4] = time;
                    u[5] = dt;
                    u[6] = tl_pos;
                    // Layer opacity: shaders use it through `sonora_finish`.
                    u[7] = transform.opacity.clamp(0.0, 1.0);
                    // audio_a: level, bass, mid, treble
                    u[8] = frame.level;
                    u[9] = frame.bass;
                    u[10] = frame.mid;
                    u[11] = frame.treble;
                    // audio_b: beat, beat_phase, bass_pulse, energy
                    u[12] = frame.beat;
                    u[13] = frame.beat_phase;
                    u[14] = frame.bass_pulse;
                    u[15] = frame.energy;
                    // audio_c: low_mid, high_mid, tempo/180, has_tempo
                    u[16] = frame.low_mid;
                    u[17] = frame.high_mid;
                    u[18] = frame.tempo / 180.0;
                    u[19] = if frame.tempo > 0.0 { 1.0 } else { 0.0 };
                    u[20..24].copy_from_slice(&controls);
                    u[24..28].copy_from_slice(&extra);
                    u[28] = transform.x;
                    u[29] = transform.y;
                    u[30] = transform.scale;
                    u[31] = transform.rotation;
                    for (p, color) in palette.iter().enumerate() {
                        let base = 32 + p * 4;
                        u[base] = color[0];
                        u[base + 1] = color[1];
                        u[base + 2] = color[2];
                        u[base + 3] = 1.0;
                    }
                    u[48..80].copy_from_slice(&frame.bands);
                    queue.write_buffer(uniform, 0, bytemuck::cast_slice(&u));
                }
                (LayerKind::Particles { color_a, color_b, .. }, LayerDraw::Particles(system)) => {
                    let ca = resolve_color_spec(color_a, &self.params);
                    let cb = resolve_color_spec(color_b, &self.params);
                    rt.active_particles = system.step(queue, dt, time, aspect, layer, &transform, controls, extra, frame, ca, cb);
                }
                _ => {}
            }
        }
        Ok(())
    }
}

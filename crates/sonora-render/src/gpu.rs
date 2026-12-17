use std::{borrow::Cow, collections::HashMap};
use thiserror::Error;

use crate::shaders::{
    BLOOM_BLUR_FS, BLOOM_THRESHOLD_FS, BLIT_FS, BLIT_LINEAR_FS, FINAL_FS, PARTICLE_SHADER,
    POST_COMMON,
};
use sonora_core::{validate_shader, BlendMode, SHADER_PRELUDE};

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("no suitable GPU adapter: {0}")]
    NoAdapter(String),
    #[error("GPU device error: {0}")]
    Device(String),
    #[error("shader error: {0}")]
    Shader(String),
    #[error("image layer error: {0}")]
    Image(String),
    #[error("document is invalid: {0}")]
    Invalid(String),
    #[error("readback failed: {0}")]
    Readback(String),
    #[error("surface error: {0}")]
    Surface(String),
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub backend: String,
    pub driver: String,
    pub adapter_type: String,
}

pub struct GpuContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: GpuInfo,
}

impl GpuContext {
    fn from_instance(instance: wgpu::Instance) -> Result<Self, RenderError> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .or_else(|_| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
                apply_limit_buckets: false,
            }))
        })
        .map_err(|e| RenderError::NoAdapter(format!("{e:?}")))?;
        let ai = adapter.get_info();
        let info = GpuInfo {
            name: ai.name.clone(),
            backend: format!("{:?}", ai.backend),
            driver: ai.driver.clone(),
            adapter_type: format!("{:?}", ai.device_type),
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Sonora GPU"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| RenderError::Device(format!("{e:?}")))?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            info,
        })
    }

    /// Offscreen context for previews and thumbnails.
    pub fn headless() -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        Self::from_instance(instance)
    }

    /// Windows worker context. Uses DX12 with DirectComposition swapchains
    /// (`DxgiFromVisual`) so presentation composites below desktop icons on
    /// the Windows 11 24H2+ raised desktop. Falls back to the default instance
    /// if DX12 is unavailable.
    pub fn desktop() -> Result<Self, RenderError> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::DX12;
        desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
        let instance = wgpu::Instance::new(desc);
        match Self::from_instance(instance) {
            Ok(ctx) => Ok(ctx),
            Err(first) => {
                let fallback = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
                Self::from_instance(fallback).map_err(|second| {
                    RenderError::NoAdapter(format!("DX12 composition failed ({first}); fallback failed ({second})"))
                })
            }
        }
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn blend_for(mode: BlendMode) -> wgpu::BlendState {
    // Layer shaders return premultiplied colour (see `sonora_finish`), so
    // every mode scales the source by layer opacity.
    match mode {
        BlendMode::Alpha => wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        BlendMode::Additive => wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        },
        BlendMode::Screen => wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrc,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        },
    }
}

fn tex_desc(label: &str, width: u32, height: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some(match label {
            "scene" => "sonora-scene-hdr",
            "bloom-a" => "sonora-bloom-a",
            "bloom-b" => "sonora-bloom-b",
            "ldr" => "sonora-ldr",
            _ => "sonora-texture",
        }),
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
    }
}

/// Shared GPU state and compiled pipeline cache. One Renderer is shared by
/// all monitors in the worker (and the preview thread in Studio).
pub struct Renderer {
    pub gpu: GpuContext,
    /// Multiplier for particle counts, driven by the performance profile.
    pub particle_scale: f32,
    pub(crate) layer_layout: wgpu::BindGroupLayout,
    pub(crate) post_layout: wgpu::BindGroupLayout,
    pub(crate) sampler: wgpu::Sampler,
    pub(crate) dummy_layer_view: wgpu::TextureView,
    pub(crate) dummy_post_view: wgpu::TextureView,
    layer_pipelines: HashMap<(u64, u8), wgpu::RenderPipeline>,
    blit_pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    layer_pipeline_layout: wgpu::PipelineLayout,
    post_pipeline_layout: wgpu::PipelineLayout,
    pub(crate) particle_pipeline: wgpu::RenderPipeline,
    pub(crate) bloom_threshold_pipeline: wgpu::RenderPipeline,
    pub(crate) bloom_blur_pipeline: wgpu::RenderPipeline,
    pub(crate) final_pipeline: wgpu::RenderPipeline,
    pub shader_compilations: u32,
    pub shader_cache_hits: u32,
}

impl Renderer {
    pub fn new_headless() -> Result<Self, RenderError> {
        Self::from_gpu(GpuContext::headless()?)
    }

    pub fn new_desktop() -> Result<Self, RenderError> {
        Self::from_gpu(GpuContext::desktop()?)
    }

    fn from_gpu(gpu: GpuContext) -> Result<Self, RenderError> {
        let device = &gpu.device;
        let layer_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sonora-layer-bind-group-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sonora-post-bind-group-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sonora-linear-clamp-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        // 1x1 fallback textures.
        let dummy_layer_texture = device.create_texture(&tex_desc(
            "dummy-layer",
            1,
            1,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        ));
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &dummy_layer_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[255u8, 255, 255, 255],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let dummy_layer_view = dummy_layer_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let dummy_post_texture = device.create_texture(&tex_desc(
            "dummy-post",
            1,
            1,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        ));
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &dummy_post_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&[0.0f32, 0.0, 0.0, 1.0]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(16),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let dummy_post_view = dummy_post_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let layer_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sonora-layer-pipeline-layout"),
            bind_group_layouts: &[Some(&layer_layout)],
            immediate_size: 0,
        });
        let post_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sonora-post-pipeline-layout"),
            bind_group_layouts: &[Some(&post_layout)],
            immediate_size: 0,
        });
        let empty_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sonora-particle-pipeline-layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });

        // Post-processing pipelines.
        let post_format = wgpu::TextureFormat::Rgba16Float;
        let make_post = |label: &str, fragment_source: &str, target_format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>, layout: &wgpu::PipelineLayout| -> wgpu::RenderPipeline {
            let source = format!("{POST_COMMON}{fragment_source}");
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(Cow::Owned(source)),
            });
            let targets = [Some(wgpu::ColorTargetState {
                format: target_format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let bloom_threshold_pipeline = make_post("sonora-bloom-threshold", BLOOM_THRESHOLD_FS, post_format, None, &post_pipeline_layout);
        let bloom_blur_pipeline = make_post("sonora-bloom-blur", BLOOM_BLUR_FS, post_format, None, &post_pipeline_layout);
        let final_pipeline = make_post("sonora-final", FINAL_FS, wgpu::TextureFormat::Rgba8UnormSrgb, None, &post_pipeline_layout);

        // Particle pipeline: additive premultiplied glow quads.
        let particle_pipeline = {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("sonora-particle-shader"),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(PARTICLE_SHADER)),
            });
            let vertex_layout = wgpu::VertexBufferLayout {
                array_stride: 32,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &[
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 0,
                        shader_location: 0,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 16,
                        shader_location: 1,
                    },
                ],
            };
            let blend = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sonora-particle-pipeline"),
                layout: Some(&empty_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(vertex_layout)],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: post_format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };

        Ok(Self {
            gpu,
            particle_scale: 1.0,
            layer_layout,
            post_layout,
            sampler,
            dummy_layer_view,
            dummy_post_view,
            layer_pipelines: HashMap::new(),
            blit_pipelines: HashMap::new(),
            layer_pipeline_layout,
            post_pipeline_layout,
            particle_pipeline,
            bloom_threshold_pipeline,
            bloom_blur_pipeline,
            final_pipeline,
            shader_compilations: 0,
            shader_cache_hits: 0,
        })
    }

    pub(crate) fn layer_pipeline(&self, key: (u64, u8)) -> Option<&wgpu::RenderPipeline> {
        self.layer_pipelines.get(&key)
    }

    /// Compile (or fetch from cache) a shader layer pipeline for a blend mode.
    /// The shader is validated offline with naga and inside a wgpu validation
    /// error scope, so errors are returned instead of panicking.
    pub fn layer_pipeline_key(&mut self, source: &str, blend: BlendMode) -> Result<(u64, u8), RenderError> {
        let hash = fnv1a64(source.as_bytes());
        let blend_id = blend as u8;
        let key = (hash, blend_id);
        if self.layer_pipelines.contains_key(&key) {
            self.shader_cache_hits += 1;
            return Ok(key);
        }
        validate_shader(source).map_err(RenderError::Shader)?;
        let full = format!("{SHADER_PRELUDE}{source}");
        let device = &self.gpu.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sonora-layer-shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Owned(full)),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sonora-layer-pipeline"),
            layout: Some(&self.layer_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(blend_for(blend)),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(RenderError::Shader(format!("GPU shader validation failed: {err}")));
        }
        self.shader_compilations += 1;
        self.layer_pipelines.insert(key, pipeline);
        Ok(key)
    }

    pub(crate) fn ensure_blit_pipeline(&mut self, format: wgpu::TextureFormat) -> Result<(), RenderError> {
        if self.blit_pipelines.contains_key(&format) {
            return Ok(());
        }
        let device = &self.gpu.device;
        let blit_fs = if format.is_srgb() { BLIT_FS } else { BLIT_LINEAR_FS };
        let source = format!("{POST_COMMON}{blit_fs}");
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sonora-blit-shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Owned(source)),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sonora-blit-pipeline"),
            layout: Some(&self.post_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(RenderError::Shader(format!("blit pipeline validation failed: {err}")));
        }
        self.blit_pipelines.insert(format, pipeline);
        Ok(())
    }

    pub(crate) fn blit_pipeline(&self, format: wgpu::TextureFormat) -> Option<&wgpu::RenderPipeline> {
        self.blit_pipelines.get(&format)
    }

    pub fn cached_pipeline_count(&self) -> usize {
        self.layer_pipelines.len() + self.blit_pipelines.len()
    }
}

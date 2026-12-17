use sonora_core::{AudioFrame, Layer, LayerKind, Transform};

/// Deterministic CPU particle system for particle layers. Particles live in
/// normalised 0..1 screen space; velocity, turbulence, brightness and radial
/// bursts are driven by the layer's graph-bound controls and raw audio.
#[derive(Clone)]
struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    seed: f32,
    size_bias: f32,
}

pub struct ParticleSystem {
    particles: Vec<Particle>,
    buffer: wgpu::Buffer,
    capacity: usize,
    scratch: Vec<f32>,
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

struct Rng(u64);
impl Rng {
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        ((x >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

fn create_particle_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sonora-particle-instances"),
        size: ((count.max(1) * 8 * 4) as u64).max(32),
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl ParticleSystem {
    pub fn new(device: &wgpu::Device, layer_id: &str, count: u32) -> Self {
        let count = count.max(1);
        let seed = fnv1a(layer_id.as_bytes()).max(1);
        let mut rng = Rng(seed);
        let mut particles = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let angle = rng.next_f32() * std::f32::consts::TAU;
            let speed = 0.010 + rng.next_f32() * 0.040;
            particles.push(Particle {
                x: -0.05 + rng.next_f32() * 1.10,
                y: -0.05 + rng.next_f32() * 1.10,
                vx: angle.cos() * speed,
                vy: angle.sin() * speed,
                seed: rng.next_f32(),
                size_bias: 0.35 + rng.next_f32() * 0.65,
            });
        }
        let buffer = create_particle_buffer(device, count as usize);
        let scratch = vec![0.0f32; count as usize * 8];
        Self {
            particles,
            buffer,
            capacity: count as usize,
            scratch,
        }
    }

    /// Advance the simulation and write instanced vertex data. Returns the
    /// number of instances to draw.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        queue: &wgpu::Queue,
        dt: f32,
        time: f32,
        aspect: f32,
        layer: &Layer,
        transform: &Transform,
        controls: [f32; 4],
        extra: [f32; 4],
        frame: &AudioFrame,
        color_a: [f32; 3],
        color_b: [f32; 3],
    ) -> u32 {
        let LayerKind::Particles {
            speed: layer_speed,
            size: layer_size,
            drift,
            turbulence,
            ..
        } = &layer.kind
        else {
            return 0;
        };
        let dt = dt.clamp(0.0, 0.05);
        let intensity = controls[0].clamp(0.0, 3.0);
        let speed = layer_speed.max(0.0) * (0.45 + 0.55 * controls[1].clamp(0.0, 4.0) + 0.35 * frame.energy);
        let pulse = controls[2].clamp(0.0, 3.0);
        let energy = controls[3].clamp(0.0, 3.0);
        let warp = controls_warp(extra).max(0.0) * turbulence;
        let glow = extra[1].clamp(0.0, 4.0);
        let opacity = transform.opacity.clamp(0.0, 1.0);
        let scale = transform.scale.clamp(0.05, 8.0);
        let aspect = aspect.max(0.05);

        let n = self.particles.len().min(self.capacity);
        let mut active = 0usize;
        for (i, p) in self.particles.iter_mut().take(n).enumerate() {
            let cx = p.x - 0.5;
            let cy = p.y - 0.5;
            let t = time * 0.35 + p.seed * 11.0;
            let flow_x = -cy * 1.5 + (p.y * 8.0 + t + p.seed * 4.0).sin() * 0.50 * warp;
            let flow_y = cx * 1.1 + (p.x * 7.0 * aspect - t * 0.8 + p.seed * 9.0).cos() * 0.50 * warp + drift * 0.35;
            let accel = speed * 0.115;
            p.vx += flow_x * accel * dt;
            p.vy += flow_y * accel * dt;

            let dist = (cx * cx + cy * cy).sqrt().max(0.03);
            let impulse = (pulse * (0.40 + 0.35 * p.seed) + energy * 0.10) * dt;
            p.vx += cx / dist * impulse;
            p.vy += cy / dist * impulse;

            let drag = (-dt * 0.50 / (0.35 + speed * 0.35)).exp();
            p.vx *= drag;
            p.vy *= drag;

            let travel = speed.max(0.18);
            p.x += p.vx * travel * dt;
            p.y += p.vy * travel * dt;

            // Wrap with a small margin so particles enter and leave smoothly.
            if p.x < -0.08 {
                p.x += 1.16;
            } else if p.x > 1.08 {
                p.x -= 1.16;
            }
            if p.y < -0.08 {
                p.y += 1.16;
            } else if p.y > 1.08 {
                p.y -= 1.16;
            }

            // Apply the layer transform around the screen centre, matching sonora_scene_uv.
            let px = cx * aspect * scale;
            let py = cy * scale;
            let cs = transform.rotation.cos();
            let sn = transform.rotation.sin();
            let rx = px * cs - py * sn;
            let ry = px * sn + py * cs;
            let ox = 0.5 + transform.x + rx / aspect;
            let oy = 0.5 + transform.y + ry;

            let twinkle = 0.55 + 0.45 * (time * (0.8 + p.seed * 1.7) + p.seed * 12.0).sin();
            let alpha = ((0.16 + 0.44 * intensity + 0.32 * frame.energy + 0.46 * pulse) * twinkle * (0.35 + 0.65 * p.seed) * opacity).clamp(0.0, 1.0);
            let size_norm = layer_size * (0.008 + 0.022 * p.size_bias * p.size_bias) * (1.0 + 0.50 * pulse + 0.22 * frame.energy) * scale;
            let ndc_y = size_norm;
            let ndc_x = size_norm / aspect;

            let blend = ((p.seed + 0.22 * (time * 0.25 + p.seed * 9.0).sin()).clamp(0.0, 1.0)).powf(1.2);
            let gain = 1.0 + 0.85 * glow;
            let cr = (color_a[0] + (color_b[0] - color_a[0]) * blend) * gain;
            let cg = (color_a[1] + (color_b[1] - color_a[1]) * blend) * gain;
            let cb = (color_a[2] + (color_b[2] - color_a[2]) * blend) * gain;

            let base = i * 8;
            self.scratch[base] = ox;
            self.scratch[base + 1] = oy;
            self.scratch[base + 2] = ndc_x;
            self.scratch[base + 3] = ndc_y;
            self.scratch[base + 4] = cr;
            self.scratch[base + 5] = cg;
            self.scratch[base + 6] = cb;
            self.scratch[base + 7] = alpha;
            active += 1;
        }
        if active > 0 {
            let bytes: &[u8] = bytemuck::cast_slice(&self.scratch[..active * 8]);
            queue.write_buffer(&self.buffer, 0, bytes);
        }
        active as u32
    }

    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }
}

fn controls_warp(extra: [f32; 4]) -> f32 {
    extra[2]
}

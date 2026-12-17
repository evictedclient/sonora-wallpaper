//! Built-in WGSL used by the renderer (particles, post-processing, blit).

pub const PARTICLE_SHADER: &str = r#"
struct ParticleVertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vi: u32,
    @location(0) inst: vec4<f32>,
    @location(1) color: vec4<f32>,
) -> ParticleVertexOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0)
    );
    let c = corners[vi];
    let ndc = vec2<f32>(
        inst.x * 2.0 - 1.0 + c.x * inst.z * 2.0,
        1.0 - inst.y * 2.0 + c.y * inst.w * 2.0
    );
    var out: ParticleVertexOut;
    out.position = vec4<f32>(ndc, 0.0, 1.0);
    out.local = c;
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: ParticleVertexOut) -> @location(0) vec4<f32> {
    let d = length(in.local);
    if (d > 1.0) {
        discard;
    }
    let halo = pow(1.0 - d, 2.4);
    let core = pow(max(0.0, 1.0 - d * 1.8), 5.0);
    let a = (halo * 0.72 + core * 0.95) * in.color.a;
    return vec4<f32>(in.color.rgb * a * 1.7, a);
}
"#;

pub const POST_COMMON: &str = r#"
struct PostUniforms {
    // x = exposure, y = bloom strength, z = bloom threshold, w = vignette
    params0: vec4<f32>,
    // x = grain, y = chromatic aberration, z = saturation, w = contrast
    params1: vec4<f32>,
    // x = time, y = texel x, z = texel y, w = aspect
    params2: vec4<f32>,
};

@group(0) @binding(0) var<uniform> p: PostUniforms;
@group(0) @binding(1) var tex_a: texture_2d<f32>;
@group(0) @binding(2) var tex_b: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

struct PostVSOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> PostVSOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let q = positions[vi];
    var out: PostVSOut;
    out.position = vec4<f32>(q, 0.0, 1.0);
    out.uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
    return out;
}
"#;

pub const BLOOM_THRESHOLD_FS: &str = r#"
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let c = textureSample(tex_a, samp, uv).rgb;
    let brightness = max(c.r, max(c.g, c.b));
    let k = smoothstep(p.params0.z - 0.08, p.params0.z + 0.22, brightness);
    return vec4<f32>(min(c * k, vec3<f32>(16.0)), 1.0);
}
"#;

pub const BLOOM_BLUR_FS: &str = r#"
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let d = p.params2.yz;
    var acc = textureSample(tex_a, samp, uv).rgb * 0.227027;
    acc = acc + (textureSample(tex_a, samp, uv + d * 1.384615) + textureSample(tex_a, samp, uv - d * 1.384615)).rgb * 0.316216;
    acc = acc + (textureSample(tex_a, samp, uv + d * 3.230769) + textureSample(tex_a, samp, uv - d * 3.230769)).rgb * 0.070270;
    return vec4<f32>(acc, 1.0);
}
"#;

pub const FINAL_FS: &str = r#"
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let dir = uv - vec2<f32>(0.5, 0.5);
    let ca = p.params1.y * 0.010 * length(dir);
    let r = textureSample(tex_a, samp, uv + dir * ca).r;
    let g = textureSample(tex_a, samp, uv).g;
    let b = textureSample(tex_a, samp, uv - dir * ca).b;
    let bloom = textureSample(tex_b, samp, uv).rgb;
    var c = vec3<f32>(r, g, b) + bloom * p.params0.y;
    c = c * p.params0.x;
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = mix(vec3<f32>(luma), c, p.params1.z);
    c = (c - vec3<f32>(0.5)) * p.params1.w + vec3<f32>(0.5);
    c = max(c, vec3<f32>(0.0));
    // Fitted ACES filmic tonemap.
    c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    c = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let vig = smoothstep(0.35, 1.05, length(dir) * 1.35);
    c = c * (1.0 - p.params0.w * vig);
    let seed = floor(uv * vec2<f32>(1920.0, 1080.0)) + floor(p.params2.x * 24.0) * vec2<f32>(17.0, 31.0);
    let n = fract(sin(dot(seed, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    c = c + vec3<f32>((n - 0.5) * p.params1.x);
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

pub const BLIT_FS: &str = r#"
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(tex_a, samp, uv).rgb, 1.0);
}
"#;

/// Blit for non-sRGB swapchain formats: the LDR target holds sRGB values, so
/// the linear sample is encoded to sRGB before it is written.
pub const BLIT_LINEAR_FS: &str = r#"
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let c = clamp(textureSample(tex_a, samp, uv).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    let srgb = select(hi, lo, c <= vec3<f32>(0.0031308));
    return vec4<f32>(srgb, 1.0);
}
"#;

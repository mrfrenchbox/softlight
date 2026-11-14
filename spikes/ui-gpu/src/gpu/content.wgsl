// Generated content for the canvas: moving colour bands and rings,
// optionally mixed with the current video frame.

struct Params {
    time: f32,
    video_mix: f32,
    aspect: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var video_tex: texture_2d<f32>;
@group(0) @binding(2) var video_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle covering the whole target.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    var out: VertexOut;
    out.position = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

fn hue(h: f32) -> vec3<f32> {
    let k = vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0);
    return clamp(abs(fract(vec3<f32>(h) + k) * 6.0 - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let t = params.time;
    let p = vec2<f32>((in.uv.x - 0.5) * params.aspect, in.uv.y - 0.5);
    let bands = 0.5 + 0.5 * sin(in.uv.x * 12.0 - t * 2.0);
    let ring = smoothstep(0.03, 0.0, abs(length(p) - fract(t * 0.25) * 0.8));
    let generated = hue(in.uv.x * 0.5 + t * 0.05) * bands + vec3<f32>(ring);
    let video = textureSample(video_tex, video_sampler, in.uv).rgb;
    return vec4<f32>(mix(generated, video, params.video_mix), 1.0);
}

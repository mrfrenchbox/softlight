// A kept picture of an output, copied into its window pixel for pixel
// (`output_delay.rs`): one triangle covers the viewport, which egui set to
// the window; the picture has the window's size and format.

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) picture_point: vec2<f32>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var nearest: sampler;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    // (0, 0), (2, 0), (0, 2): the triangle around the square 0..1.
    let point = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VertexOutput;
    out.position = vec4<f32>(point.x * 2.0 - 1.0, 1.0 - point.y * 2.0, 0.0, 1.0);
    out.picture_point = point;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(picture, nearest, in.picture_point);
}

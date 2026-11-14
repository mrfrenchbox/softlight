// LED pixel sampling: each invocation reads the canvas colour under one
// pixel position (in 0..1 canvas coordinates) and packs it as RGBA8.

@group(0) @binding(0) var content: texture_2d<f32>;
@group(0) @binding(1) var<storage, read> positions: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read_write> colors: array<u32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= arrayLength(&positions)) {
        return;
    }
    let size = textureDimensions(content);
    let max_coord = vec2<f32>(size - vec2<u32>(1u, 1u));
    let coord = vec2<u32>(clamp(positions[i], vec2<f32>(0.0), vec2<f32>(1.0)) * max_coord);
    colors[i] = pack4x8unorm(textureLoad(content, coord, 0));
}

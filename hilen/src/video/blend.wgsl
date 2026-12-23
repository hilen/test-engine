// The 2 pictures of a blend into 1, `part` of it is the one that comes in.
// Both are encoded sRGB like every color of the engine, and they are mixed as
// they are, the same as an export mixes the samples of its frames.

struct Params {
    // What a place of the canvas is multiplied by, from its middle, to get
    // the place in each picture.
    out_scale: vec2<f32>,
    over_scale: vec2<f32>,
    part: f32,
    padding: f32,
}

@group(0) @binding(0) var t_out: texture_2d<f32>;
@group(0) @binding(1) var t_over: texture_2d<f32>;
@group(0) @binding(2) var s_pictures: sampler;

@group(1) @binding(0) var<uniform> params: Params;

struct VertexOutput {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn v_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    let x = f32(i32(index & 1u) * 4 - 1);
    let y = f32(i32(index & 2u) * 2 - 1);
    var out: VertexOutput;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, 1.0 - (y + 1.0) * 0.5);
    return out;
}

// How much of a pixel a picture covers, nothing outside of the picture.
fn cover(at: vec2<f32>) -> f32 {
    let inside = at.x >= 0.0 && at.x <= 1.0 && at.y >= 0.0 && at.y <= 1.0;
    return select(0.0, 1.0, inside);
}

@fragment
fn f_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let from_middle = in.uv - vec2<f32>(0.5);
    let out_at = from_middle * params.out_scale + vec2<f32>(0.5);
    let over_at = from_middle * params.over_scale + vec2<f32>(0.5);
    let out_color = textureSample(t_out, s_pictures, out_at).rgb;
    let over_color = textureSample(t_over, s_pictures, over_at).rgb;

    let out_part = (1.0 - params.part) * cover(out_at);
    let over_part = params.part * cover(over_at);
    let alpha = out_part + over_part;
    let color = (out_color * out_part + over_color * over_part) / max(alpha, 0.0001);
    return vec4<f32>(color, alpha);
}

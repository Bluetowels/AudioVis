// AudioVis: copy a frame drawn in linear scRGB (1.0 = 80 nits) to an SDR
// surface, for a window on a monitor that can't show HDR. See SdrFallback in
// winit.rs.

struct Params {
    // 1 / the HDR brightness of white, so that white comes out as 1.0.
    scale: f32,
    // 1.0 when the surface format doesn't apply the sRGB curve itself.
    encode: f32,
    _pad0: f32,
    _pad1: f32,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: Params;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // One triangle that covers the screen.
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn srgb(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let linear = textureLoad(source, vec2<i32>(position.xy), 0).rgb;
    var c = clamp(linear * params.scale, vec3<f32>(0.0), vec3<f32>(1.0));
    if (params.encode > 0.5) {
        c = srgb(c);
    }
    return vec4<f32>(c, 1.0);
}

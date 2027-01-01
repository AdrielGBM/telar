struct Viewport {
    size: vec2<f32>,
    offset: vec2<f32>,
    scale: f32,
    // Three scalar pads (not a vec3, whose 16-byte alignment would inflate the struct) keep the WGSL size at 32 bytes, matching the Rust #[repr(C)] struct.
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

@group(0) @binding(0) var<uniform> viewport: Viewport;

// The positions within a pixel a GPU tells a vertex apart by. Put on one of them before its attachment's offset is taken, a vertex is on the same one in every attachment, where rounding after it would depend on the offset.
const POSITIONS: f32 = 256.0;

fn to_ndc(px: f32, py: f32) -> vec2<f32> {
    let at = round(vec2<f32>(px, py) * viewport.scale * POSITIONS) / POSITIONS - viewport.offset;
    return vec2<f32>(at.x / viewport.size.x * 2.0 - 1.0, 1.0 - at.y / viewport.size.y * 2.0);
}

fn quad_uv(vertex_index: u32) -> vec2<f32> {
    var offsets = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
        vec2(1.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0),
    );
    return offsets[vertex_index];
}

// `map` holds the rows of the matrix carrying an offset from `origin` into gradient space, where a linear ramp (kind 1) runs along x and a radial one (kind 2) outward from the center.
fn gradient_t(kind: u32, origin: vec2<f32>, map: vec4<f32>, p: vec2<f32>) -> f32 {
    let d = p - origin;
    let q = vec2<f32>(dot(map.xy, d), dot(map.zw, d));
    if kind == 2u {
        return length(q);
    }
    return q.x;
}

fn sample_gradient(
    t: f32,
    positions: array<f32, 8>,
    colors: array<vec4<f32>, 8>,
    stop_count: u32,
) -> vec4<f32> {
    let tc = clamp(t, 0.0, 1.0);
    if stop_count == 0u { return vec4<f32>(0.0); }
    if stop_count == 1u { return colors[0]; }
    var result = colors[0];
    for (var i = 1u; i < stop_count; i++) {
        let p0 = positions[i - 1u];
        let p1 = positions[i];
        if tc <= p1 {
            if p1 <= p0 {
                result = colors[i - 1u];
            } else {
                let local_t = (tc - p0) / (p1 - p0);
                result = mix(colors[i - 1u], colors[i], local_t);
            }
            return result;
        }
        result = colors[i];
    }
    return result;
}

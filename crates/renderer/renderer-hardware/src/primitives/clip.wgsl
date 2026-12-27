struct Clip {
    // The rounded clip in force, in the window's logical pixels (x, y, w, h), wherever the attachment drawn into lies.
    rect: vec4<f32>,
    // Its corner radius; 0 masks nothing.
    radius: f32,
    // Scalar pads (not a vec3, whose 16-byte alignment would inflate the struct) keep the WGSL size at 32 bytes, matching the Rust #[repr(C)] struct.
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

@group(3) @binding(0) var<uniform> clip: Clip;

// Returns distance to a rounded rect in world space; negative inside, positive outside.
fn sdf_clip_rounded_rect(world_pos: vec2<f32>, rect: vec4<f32>, radius: f32) -> f32 {
    let center = rect.xy + rect.zw * 0.5;
    let half = rect.zw * 0.5 - vec2<f32>(radius);
    let p = abs(world_pos - center) - half;
    return length(max(p, vec2<f32>(0.0))) + min(max(p.x, p.y), 0.0) - radius;
}

// How much of the fragment the rounded clip in force lets through: 1 inside, 0 outside, antialiased across the edge.
fn clip_coverage(world_pos: vec2<f32>) -> f32 {
    if clip.radius > 0.0 {
        return smoothstep(0.5, -0.5, sdf_clip_rounded_rect(world_pos, clip.rect, clip.radius));
    }
    return 1.0;
}

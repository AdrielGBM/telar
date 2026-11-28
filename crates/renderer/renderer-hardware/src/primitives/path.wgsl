struct PathFillData {
    fill_type: u32,
    _pad_0: u32,
    _pad_1: u32,
    _pad_2: u32,
    fill_color: vec4<f32>,
    grad_origin: vec2<f32>,
    grad_stop_count: u32,
    _pad2: u32,
    grad_map: vec4<f32>,
    grad_positions_0: vec4<f32>,
    grad_positions_1: vec4<f32>,
    grad_colors_0: vec4<f32>,
    grad_colors_1: vec4<f32>,
    grad_colors_2: vec4<f32>,
    grad_colors_3: vec4<f32>,
    grad_colors_4: vec4<f32>,
    grad_colors_5: vec4<f32>,
    grad_colors_6: vec4<f32>,
    grad_colors_7: vec4<f32>,
}

@group(1) @binding(0) var<storage, read> fill_data: array<PathFillData>;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) fill_index: u32,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec2<f32>,
    @location(1) @interpolate(flat) fill_index: u32,
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let ndc = to_ndc(in.position.x, in.position.y);
    var out: VertexOutput;
    out.clip_position = vec4<f32>(ndc.x, ndc.y, 0.0, 1.0);
    out.world_pos = in.position;
    out.fill_index = in.fill_index;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if apply_clip_sdf(in.world_pos) { discard; }
    let fd = fill_data[in.fill_index];
    let grad_colors = array<vec4<f32>, 8>(
        fd.grad_colors_0,
        fd.grad_colors_1,
        fd.grad_colors_2,
        fd.grad_colors_3,
        fd.grad_colors_4,
        fd.grad_colors_5,
        fd.grad_colors_6,
        fd.grad_colors_7,
    );
    let grad_positions = array<f32, 8>(
        fd.grad_positions_0.x, fd.grad_positions_0.y, fd.grad_positions_0.z, fd.grad_positions_0.w,
        fd.grad_positions_1.x, fd.grad_positions_1.y, fd.grad_positions_1.z, fd.grad_positions_1.w,
    );

    var color: vec4<f32>;
    if fd.fill_type == 0u {
        color = fd.fill_color;
    } else {
        let t = gradient_t(fd.fill_type, fd.grad_origin, fd.grad_map, in.world_pos);
        color = sample_gradient(t, grad_positions, grad_colors, fd.grad_stop_count);
    }

    if color.a < 0.001 {
        discard;
    }
    // Premultiplied output required by PREMULTIPLIED_ALPHA_BLENDING.
    return vec4<f32>(color.rgb * color.a, color.a);
}

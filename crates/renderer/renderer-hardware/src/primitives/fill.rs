//! The fill encoding every instanced pipeline shares, solid and gradient alike.

/// Intermediate fill encoding, with a slot for every stop a core gradient can carry. Not a GPU type: its fields are copied into the `#[repr(C)]` instance structs. A gradient is sampled at `q = M·(p − grad_origin)`, where `grad_map` holds the rows of `M`: a linear ramp reads `q.x`, a radial one `|q|`, so either reaches its last stop at 1.
/// As many stops as a core gradient carries, so every pipeline draws every gradient whole.
pub(crate) const STOPS: usize = renderer_core::GradientStops::CAPACITY;

pub(crate) struct EncodedFill {
    pub fill_type: u32,
    pub fill_color: [f32; 4],
    pub grad_origin: [f32; 2],
    pub grad_map: [f32; 4],
    pub grad_stop_count: u32,
    pub grad_positions: [f32; STOPS],
    pub grad_colors: [[f32; 4]; STOPS],
}

impl EncodedFill {
    /// The "no paint at all" encoding: solid, fully transparent. What an absent fill or stroke uploads.
    pub(crate) fn none() -> Self {
        Self::solid([0.0; 4])
    }

    fn solid(color: [f32; 4]) -> Self {
        Self {
            fill_type: 0,
            fill_color: color,
            grad_origin: [0.0; 2],
            grad_map: [0.0; 4],
            grad_stop_count: 0,
            grad_positions: [0.0; STOPS],
            grad_colors: [[0.0; 4]; STOPS],
        }
    }
}

pub(crate) fn encode_fill_style(
    fill: &renderer_core::Paint,
    matrix: geometry_core::Transform,
) -> EncodedFill {
    let resolved = match fill {
        renderer_core::Paint::Solid(c) => return EncodedFill::solid(c.to_array()),
        renderer_core::Paint::Gradient(g) => g.transformed(matrix).resolve(),
    };
    let (fill_type, grad_origin, grad_map, stops) = match resolved {
        renderer_core::ResolvedGradient::Solid(c) => return EncodedFill::solid(c.to_array()),
        renderer_core::ResolvedGradient::Linear {
            start, ramp, stops, ..
        } => (1, [start.x, start.y], [ramp[0], ramp[1], 0.0, 0.0], stops),
        renderer_core::ResolvedGradient::Radial {
            transform,
            inverse,
            stops,
        } => (
            2,
            [transform.e, transform.f],
            [inverse.a, inverse.c, inverse.b, inverse.d],
            stops,
        ),
    };
    let mut positions = [0.0f32; STOPS];
    let mut colors = [[0.0f32; 4]; STOPS];
    let active = stops.active();
    for (i, s) in active.iter().enumerate() {
        positions[i] = s.position;
        colors[i] = s.color.to_array();
    }
    EncodedFill {
        fill_type,
        fill_color: [0.0; 4],
        grad_origin,
        grad_map,
        grad_stop_count: active.len() as u32,
        grad_positions: positions,
        grad_colors: colors,
    }
}

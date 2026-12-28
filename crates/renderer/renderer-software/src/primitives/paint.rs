//! The blend helpers the glyph and shadow blits are written in.

#[inline(always)]
pub(crate) fn to_skia_color(color: renderer_core::Color) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba(
        color.r.clamp(0.0, 1.0),
        color.g.clamp(0.0, 1.0),
        color.b.clamp(0.0, 1.0),
        color.a.clamp(0.0, 1.0),
    )
    .expect("channels clamped to [0,1]")
}

fn to_skia_line_cap(cap: renderer_core::LineCap) -> tiny_skia::LineCap {
    match cap {
        renderer_core::LineCap::Butt => tiny_skia::LineCap::Butt,
        renderer_core::LineCap::Round => tiny_skia::LineCap::Round,
        renderer_core::LineCap::Square => tiny_skia::LineCap::Square,
    }
}

fn to_skia_line_join(join: renderer_core::LineJoin) -> tiny_skia::LineJoin {
    match join {
        renderer_core::LineJoin::Miter => tiny_skia::LineJoin::Miter,
        renderer_core::LineJoin::Round => tiny_skia::LineJoin::Round,
        renderer_core::LineJoin::Bevel => tiny_skia::LineJoin::Bevel,
    }
}

pub(crate) fn to_skia_stroke(stroke: &renderer_core::Stroke) -> tiny_skia::Stroke {
    tiny_skia::Stroke {
        width: stroke.width,
        line_cap: to_skia_line_cap(stroke.cap),
        line_join: to_skia_line_join(stroke.join),
        miter_limit: renderer_core::MITER_LIMIT,
        dash: stroke
            .dash
            .and_then(|dash| tiny_skia::StrokeDash::new(dash.lengths().to_vec(), dash.offset())),
    }
}

fn skia_stops(stops: &renderer_core::GradientStops) -> Vec<tiny_skia::GradientStop> {
    stops
        .active()
        .iter()
        .map(|s| tiny_skia::GradientStop::new(s.position, to_skia_color(s.color)))
        .collect()
}

#[inline]
pub(crate) fn fill_to_paint(fill: renderer_core::Paint) -> tiny_skia::Paint<'static> {
    let mut paint = tiny_skia::Paint {
        anti_alias: true,
        ..Default::default()
    };
    match fill {
        renderer_core::Paint::Solid(c) => {
            paint.set_color(to_skia_color(c));
        }
        renderer_core::Paint::Gradient(g) => match g.resolve() {
            renderer_core::ResolvedGradient::Solid(c) => paint.set_color(to_skia_color(c)),
            renderer_core::ResolvedGradient::Linear {
                start, end, stops, ..
            } => {
                if let Some(shader) = tiny_skia::LinearGradient::new(
                    tiny_skia::Point::from_xy(start.x, start.y),
                    tiny_skia::Point::from_xy(end.x, end.y),
                    skia_stops(&stops),
                    tiny_skia::SpreadMode::Pad,
                    tiny_skia::Transform::identity(),
                ) {
                    paint.shader = shader;
                }
            }
            renderer_core::ResolvedGradient::Radial {
                transform, stops, ..
            } => {
                let origin = tiny_skia::Point::zero();
                if let Some(shader) = tiny_skia::RadialGradient::new(
                    origin,
                    0.0,
                    origin,
                    1.0,
                    skia_stops(&stops),
                    tiny_skia::SpreadMode::Pad,
                    tiny_skia::Transform::from_row(
                        transform.a,
                        transform.b,
                        transform.c,
                        transform.d,
                        transform.e,
                        transform.f,
                    ),
                ) {
                    paint.shader = shader;
                }
            }
        },
    }
    paint
}

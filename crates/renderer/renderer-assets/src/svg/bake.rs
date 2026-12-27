//! Turning a parsed SVG into the Rust literal the transpiler bakes into generated code.

#[cfg(any(feature = "bake", test))]
use std::sync::Arc;

#[cfg(feature = "bake")]
use crate::image::byte_string_literal;
#[cfg(any(feature = "bake", test))]
use renderer_core::ImageData;
#[cfg(feature = "bake")]
use renderer_core::{
    Color, Dash, FillRule, Gradient, GradientKind, LineCap, LineJoin, Paint, PathData, PathStyle,
    PathVerb, Stroke,
};

#[cfg(any(feature = "bake", test))]
use super::parse::parse;
#[cfg(any(feature = "bake", test))]
use super::raster::raster_px;
#[cfg(any(feature = "bake", test))]
use super::vector::convert;
#[cfg(any(feature = "bake", test))]
use super::{BakedSvg, SvgError, Unsupported};
#[cfg(feature = "bake")]
use super::{VectorCommand, has_strokes};

/// Parses `content` and converts it to a `BakedSvg`: a vector display list when every feature has a primitive, otherwise the whole document rasterized. Shared by `bake_to_source` and the equivalence tests.
#[cfg(any(feature = "bake", test))]
pub(crate) fn bake(content: &str) -> Result<((f32, f32), BakedSvg), SvgError> {
    let tree = parse(content)?;
    let size = tree.size();
    let intrinsic = (size.width(), size.height());

    match convert(&tree) {
        Ok(commands) => Ok((intrinsic, BakedSvg::Vector(commands))),
        Err(Unsupported) => {
            let (image, raster_size) = rasterize(&tree, intrinsic)?;
            Ok((
                intrinsic,
                BakedSvg::Raster {
                    image: Arc::new(image),
                    raster_size,
                },
            ))
        }
    }
}

#[cfg(any(feature = "bake", test))]
fn rasterize(
    tree: &usvg::Tree,
    intrinsic: (f32, f32),
) -> Result<(ImageData, (f32, f32)), SvgError> {
    let (vb_w, vb_h) = intrinsic;
    let (pw, ph) = raster_px(vb_w, vb_h);

    let mut pixmap = resvg::tiny_skia::Pixmap::new(pw, ph)
        .ok_or_else(|| SvgError("failed to allocate raster pixmap".into()))?;
    let render_ts = resvg::tiny_skia::Transform::from_scale(pw as f32 / vb_w, ph as f32 / vb_h);
    resvg::render(tree, render_ts, &mut pixmap.as_mut());
    let pixels = pixmap.take();
    let image =
        ImageData::from_premultiplied(pixels, pw, ph).map_err(|e| SvgError(e.to_string()))?;
    Ok((image, (pw as f32, ph as f32)))
}

/// Build-time entry point: bake `content` and emit a Rust expression that reconstructs the equivalent `SvgData` with no runtime SVG dependency.
#[cfg(feature = "bake")]
pub fn bake_to_source(content: &str) -> Result<String, SvgError> {
    let (size, baked) = bake(content)?;
    Ok(serialize(size, &baked))
}

/// Why an SVG has no stroke once baked, so that nothing said of its strokes changes it.
#[cfg(feature = "bake")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoStrokes {
    /// Every shape is filled.
    Filled,
    /// It is drawn as pixels, for using a feature with no drawing primitive, such as a filter, a mask or a pattern.
    Pixels,
}

/// Why `content` has no stroke once baked, or `None` where it has at least one.
#[cfg(feature = "bake")]
pub fn no_strokes(content: &str) -> Result<Option<NoStrokes>, SvgError> {
    let (_, baked) = bake(content)?;
    Ok(match baked {
        BakedSvg::Vector(commands) if has_strokes(&commands) => None,
        BakedSvg::Vector(_) => Some(NoStrokes::Filled),
        BakedSvg::Raster { .. } => Some(NoStrokes::Pixels),
    })
}

// Emits bare type names (`SvgData`, `DrawCommand`, `Point`, …) because the transpiler drops this expression into generated code that does `use telar::*`, whose facade re-exports every renderer-core / geometry-core type unqualified.
#[cfg(feature = "bake")]
fn serialize(size: (f32, f32), baked: &BakedSvg) -> String {
    match baked {
        BakedSvg::Vector(cmds) => {
            let mut s = String::from("SvgData::from_baked_vector(");
            s.push_str(&ser_size(size));
            s.push_str(", vec![");
            for cmd in cmds {
                s.push_str(&ser_command(cmd));
                s.push(',');
            }
            s.push_str("])");
            s
        }
        BakedSvg::Raster { image, raster_size } => format!(
            "SvgData::from_baked_raster({}, ImageData::from_premultiplied({}.to_vec(), {}, {}).expect(\"a baked raster fills its size\"), {})",
            ser_size(size),
            byte_string_literal(image.pixels()),
            image.width(),
            image.height(),
            ser_size(*raster_size),
        ),
    }
}

#[cfg(feature = "bake")]
fn ser_command(cmd: &VectorCommand) -> String {
    match cmd {
        VectorCommand::Path { data, style, unit } => format!(
            "VectorCommand::Path {{ data: std::sync::Arc::new({}), style: std::sync::Arc::new({}), unit: {} }}",
            ser_path_data(data),
            ser_path_style(style),
            fmt_f32(*unit),
        ),
        VectorCommand::PushLayer { opacity } => format!(
            "VectorCommand::PushLayer {{ opacity: {} }}",
            fmt_f32(*opacity),
        ),
        VectorCommand::PopLayer => "VectorCommand::PopLayer".to_string(),
    }
}

#[cfg(feature = "bake")]
fn ser_path_data(data: &PathData) -> String {
    let mut s = String::from("PathData::new()");
    for verb in data.verbs() {
        match verb {
            PathVerb::MoveTo(p) => s.push_str(&format!(".move_to({})", ser_point(p))),
            PathVerb::LineTo(p) => s.push_str(&format!(".line_to({})", ser_point(p))),
            PathVerb::QuadTo { ctrl, to } => {
                s.push_str(&format!(".quad_to({}, {})", ser_point(ctrl), ser_point(to)))
            }
            PathVerb::CubicTo { ctrl1, ctrl2, to } => s.push_str(&format!(
                ".cubic_to({}, {}, {})",
                ser_point(ctrl1),
                ser_point(ctrl2),
                ser_point(to),
            )),
            PathVerb::Close => s.push_str(".close()"),
        }
    }
    s
}

#[cfg(feature = "bake")]
fn ser_path_style(style: &PathStyle) -> String {
    format!(
        "PathStyle {{ fill: {}, stroke: {}, shadow: None, fill_rule: {} }}",
        ser_opt_paint(&style.fill),
        ser_opt_stroke(&style.stroke),
        ser_fill_rule(style.fill_rule),
    )
}

#[cfg(feature = "bake")]
fn ser_opt_paint(paint: &Option<Paint>) -> String {
    match paint {
        None => "None".to_string(),
        Some(p) => format!("Some({})", ser_paint(p)),
    }
}

#[cfg(feature = "bake")]
fn ser_opt_stroke(stroke: &Option<Stroke>) -> String {
    match stroke {
        None => "None".to_string(),
        Some(st) => format!(
            "Some(Stroke {{ paint: {}, width: {}, cap: {}, join: {}, dash: {} }})",
            ser_paint(&st.paint),
            fmt_f32(st.width),
            ser_cap(st.cap),
            ser_join(st.join),
            ser_opt_dash(st.dash.as_ref()),
        ),
    }
}

#[cfg(feature = "bake")]
fn ser_opt_dash(dash: Option<&Dash>) -> String {
    match dash {
        None => "None".to_string(),
        Some(dash) => {
            let lengths: Vec<String> = dash.lengths().iter().map(|l| fmt_f32(*l)).collect();
            format!(
                "Dash::new(&[{}], {})",
                lengths.join(", "),
                fmt_f32(dash.offset())
            )
        }
    }
}

#[cfg(feature = "bake")]
fn ser_paint(paint: &Paint) -> String {
    match paint {
        Paint::Solid(c) => format!("Paint::Solid({})", ser_color(*c)),
        Paint::Gradient(g) => format!("Paint::Gradient({})", ser_gradient(g)),
    }
}

#[cfg(feature = "bake")]
fn ser_gradient(g: &Gradient) -> String {
    let stops = ser_stops(g);
    match g.kind {
        GradientKind::Linear { start, end } => format!(
            "Gradient::linear({}, {}, {})",
            ser_point(&start),
            ser_point(&end),
            stops,
        ),
        GradientKind::Radial { transform } => format!(
            "Gradient::elliptical({}, {})",
            ser_transform(&transform),
            stops,
        ),
    }
}

#[cfg(feature = "bake")]
fn ser_stops(g: &Gradient) -> String {
    let mut s = String::from("&[");
    for stop in g.stops.active() {
        s.push_str(&format!(
            "({}, {}),",
            fmt_f32(stop.position),
            ser_color(stop.color)
        ));
    }
    s.push(']');
    s
}

#[cfg(feature = "bake")]
fn ser_color(c: Color) -> String {
    format!(
        "Color::rgba({}, {}, {}, {})",
        fmt_f32(c.r),
        fmt_f32(c.g),
        fmt_f32(c.b),
        fmt_f32(c.a),
    )
}

#[cfg(feature = "bake")]
fn ser_cap(cap: LineCap) -> String {
    match cap {
        LineCap::Butt => "LineCap::Butt",
        LineCap::Round => "LineCap::Round",
        LineCap::Square => "LineCap::Square",
    }
    .to_string()
}

#[cfg(feature = "bake")]
fn ser_join(join: LineJoin) -> String {
    match join {
        LineJoin::Miter => "LineJoin::Miter",
        LineJoin::Round => "LineJoin::Round",
        LineJoin::Bevel => "LineJoin::Bevel",
    }
    .to_string()
}

#[cfg(feature = "bake")]
fn ser_fill_rule(rule: FillRule) -> String {
    match rule {
        FillRule::Winding => "FillRule::Winding",
        FillRule::EvenOdd => "FillRule::EvenOdd",
    }
    .to_string()
}

#[cfg(feature = "bake")]
fn ser_point(p: &geometry_core::Point) -> String {
    format!("Point::new({}, {})", fmt_f32(p.x), fmt_f32(p.y))
}

#[cfg(feature = "bake")]
fn ser_transform(t: &geometry_core::Transform) -> String {
    format!(
        "Transform {{ a: {}, b: {}, c: {}, d: {}, e: {}, f: {} }}",
        fmt_f32(t.a),
        fmt_f32(t.b),
        fmt_f32(t.c),
        fmt_f32(t.d),
        fmt_f32(t.e),
        fmt_f32(t.f),
    )
}

#[cfg(feature = "bake")]
fn ser_size(size: (f32, f32)) -> String {
    format!("({}, {})", fmt_f32(size.0), fmt_f32(size.1))
}

// `{:?}` yields the shortest string that round-trips to the same f32; the `f32` suffix pins the literal's type so no `f64 -> f32` rounding can creep in.
#[cfg(feature = "bake")]
fn fmt_f32(v: f32) -> String {
    format!("{v:?}f32")
}

//! Guards that the baked and dynamic SVG paths produce the same display list.

use std::sync::Arc;

use geometry_core::{ObjectFit, Point};

use renderer_core::{
    Color, DrawCommand, GradientKind, GradientStops, Paint, PathData, PathStyle, PathVerb, Stroke,
};

use super::{ArtworkStroke, PixelGrid, SvgData};

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SvgData>();
};

fn only_path(cmds: &[DrawCommand]) -> (&PathData, &PathStyle) {
    match cmds.iter().find(|c| matches!(c, DrawCommand::Path { .. })) {
        Some(DrawCommand::Path { data, style }) => (data, style),
        _ => panic!("expected a Path command, got {cmds:?}"),
    }
}

const RADIAL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><radialGradient id="g" gradientUnits="userSpaceOnUse" cx="5" cy="5" r="5"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></radialGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>"##;
const STROKE_GRADIENT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" width="20" height="20"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="20" y2="0"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs><rect x="2" y="2" width="16" height="16" fill="none" stroke="url(#g)" stroke-width="2"/></svg>"##;

fn assert_rasterized(svg: &str) {
    let cmds = SvgData::from_str(svg).unwrap().commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert!(
        matches!(cmds.as_slice(), [DrawCommand::Image { .. }]),
        "expected the whole SVG as one image: {cmds:?}"
    );
}

#[test]
fn from_str_parses_and_reports_intrinsic_size() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="16"><rect width="24" height="16"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let (w, h) = data.intrinsic_size();
    assert!((w - 24.0).abs() < 1e-3, "width {w}");
    assert!((h - 16.0).abs() < 1e-3, "height {h}");
}

#[test]
fn invalid_svg_returns_err() {
    assert!(SvgData::from_str("not an svg at all").is_err());
}

#[test]
fn solid_path_scales_and_centers() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><rect x="0" y="0" width="10" height="10" fill="#ff0000"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let cmds = data.commands_for(
        20.0,
        40.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let (path, style) = only_path(&cmds);

    let xs: Vec<Point> = path
        .verbs()
        .iter()
        .filter_map(|v| match v {
            PathVerb::MoveTo(p) | PathVerb::LineTo(p) => Some(*p),
            _ => None,
        })
        .collect();
    let min_x = xs.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let max_x = xs.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
    let min_y = xs.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let max_y = xs.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
    assert!((min_x - 0.0).abs() < 1e-2, "min_x {min_x}");
    assert!((max_x - 20.0).abs() < 1e-2, "max_x {max_x}");
    assert!((min_y - 10.0).abs() < 1e-2, "min_y {min_y}");
    assert!((max_y - 30.0).abs() < 1e-2, "max_y {max_y}");

    match style.fill {
        Some(Paint::Solid(c)) => {
            assert!((c.r - 1.0).abs() < 1e-3 && c.g.abs() < 1e-3 && c.b.abs() < 1e-3);
            assert!((c.a - 1.0).abs() < 1e-3);
        }
        other => panic!("expected solid fill, got {other:?}"),
    }
}

#[test]
fn group_opacity_emits_balanced_layer() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><g opacity="0.5"><rect width="10" height="10" fill="#00ff00"/></g></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let cmds = data.commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let pushes = cmds
        .iter()
        .filter(|c| matches!(c, DrawCommand::PushLayer { .. }))
        .count();
    let pops = cmds
        .iter()
        .filter(|c| matches!(c, DrawCommand::PopLayer))
        .count();
    assert_eq!(pushes, 1, "one PushLayer expected: {cmds:?}");
    assert_eq!(pops, 1, "one PopLayer expected: {cmds:?}");
    let push_idx = cmds
        .iter()
        .position(|c| matches!(c, DrawCommand::PushLayer { .. }))
        .unwrap();
    let pop_idx = cmds
        .iter()
        .position(|c| matches!(c, DrawCommand::PopLayer))
        .unwrap();
    assert!(push_idx < pop_idx);
}

#[test]
fn linear_gradient_becomes_gradient_paint() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10">
        <defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="10" y2="0">
          <stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/>
        </linearGradient></defs>
        <rect width="10" height="10" fill="url(#g)"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let cmds = data.commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let (_, style) = only_path(&cmds);
    match style.fill {
        Some(Paint::Gradient(g)) => match g.kind {
            GradientKind::Linear { start, end } => {
                assert!((start.x - 0.0).abs() < 1e-2, "start.x {}", start.x);
                assert!((end.x - 10.0).abs() < 1e-2, "end.x {}", end.x);
            }
            other => panic!("expected linear gradient, got {other:?}"),
        },
        other => panic!("expected gradient fill, got {other:?}"),
    }
}

#[test]
fn filter_falls_back_to_raster_image() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10">
        <defs><filter id="b"><feGaussianBlur stdDeviation="1"/></filter></defs>
        <g filter="url(#b)"><rect width="10" height="10" fill="#ff0000"/></g></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let cmds = data.commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert_eq!(
        cmds.len(),
        1,
        "fallback should be a single command: {cmds:?}"
    );
    match &cmds[0] {
        DrawCommand::Image { data, .. } => {
            assert_eq!(data.width(), 20);
            assert_eq!(data.height(), 20);
        }
        other => panic!("expected Image fallback, got {other:?}"),
    }
}

#[test]
fn a_radial_gradient_stretches_into_an_ellipse_under_a_wide_fill() {
    let data = SvgData::from_str(RADIAL).unwrap();
    let cmds = data.commands_for(40.0, 20.0, None, ArtworkStroke::default(), ObjectFit::Fill);
    let (_, style) = only_path(&cmds);
    let Some(Paint::Gradient(gradient)) = style.fill else {
        panic!("expected a gradient fill, got {:?}", style.fill);
    };
    let GradientKind::Radial { transform } = gradient.kind else {
        panic!("expected a radial gradient, got {:?}", gradient.kind);
    };
    assert_eq!(
        transform.apply(Point::new(0.0, 0.0)),
        Point::new(20.0, 10.0)
    );
    assert_eq!(
        transform.apply(Point::new(1.0, 0.0)),
        Point::new(40.0, 10.0)
    );
    assert_eq!(
        transform.apply(Point::new(0.0, 1.0)),
        Point::new(20.0, 20.0)
    );
}

#[test]
fn a_gradient_stroke_stays_vector() {
    let data = SvgData::from_str(STROKE_GRADIENT).unwrap();
    let cmds = data.commands_for(
        20.0,
        20.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let (_, style) = only_path(&cmds);
    let stroke = style.stroke.as_ref().expect("stroked path");
    assert!(
        matches!(stroke.paint, Paint::Gradient(_)),
        "expected a gradient stroke, got {:?}",
        stroke.paint
    );
}

#[test]
fn a_focal_radial_gradient_falls_back_to_raster() {
    assert_rasterized(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><radialGradient id="g" gradientUnits="userSpaceOnUse" cx="5" cy="5" r="5" fx="3" fy="5"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></radialGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>"##,
    );
}

#[test]
fn a_gradient_mixed_in_linear_light_falls_back_to_raster() {
    for gradient in ["linearGradient", "radialGradient"] {
        assert_rasterized(&format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><{gradient} id="g" color-interpolation="linearRGB"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></{gradient}></defs><rect width="10" height="10" fill="url(#g)"/></svg>"##
        ));
    }
}

#[test]
fn a_pattern_fill_falls_back_to_raster() {
    assert_rasterized(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><pattern id="p" patternUnits="userSpaceOnUse" width="2" height="2"><rect width="1" height="1" fill="#ff0000"/></pattern></defs><rect width="10" height="10" fill="url(#p)"/></svg>"##,
    );
}

#[test]
fn a_gradient_with_more_stops_than_a_gradient_holds_falls_back_to_raster() {
    let stops: String = (0..=GradientStops::CAPACITY)
        .map(|i| {
            let offset = i as f32 / GradientStops::CAPACITY as f32;
            let shade = if i % 2 == 0 { "000000" } else { "ffffff" };
            format!(r##"<stop offset="{offset}" stop-color="#{shade}"/>"##)
        })
        .collect();
    assert_rasterized(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="10" y2="0">{stops}</linearGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>"##
    ));
}

#[test]
fn a_clip_path_falls_back_to_raster() {
    assert_rasterized(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><clipPath id="c"><circle cx="5" cy="5" r="4"/></clipPath></defs><g clip-path="url(#c)"><rect width="10" height="10" fill="#ff0000"/></g></svg>"##,
    );
}

#[test]
fn a_mask_falls_back_to_raster() {
    assert_rasterized(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><mask id="m"><circle cx="5" cy="5" r="4" fill="#ffffff"/></mask></defs><g mask="url(#m)"><rect width="10" height="10" fill="#ff0000"/></g></svg>"##,
    );
}

#[test]
fn a_blend_mode_falls_back_to_raster() {
    assert_rasterized(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><rect width="10" height="10" fill="#0000ff"/><g style="mix-blend-mode:multiply"><rect width="10" height="10" fill="#ff0000"/></g></svg>"##,
    );
}

#[test]
fn tint_replaces_vector_paint() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let tint = Color::rgba(0.0, 0.0, 1.0, 1.0);
    let cmds = data.commands_for(
        10.0,
        10.0,
        Some(tint),
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let (_, style) = only_path(&cmds);
    match style.fill {
        Some(Paint::Solid(c)) => {
            assert!(c.b > 0.9 && c.r < 0.1 && c.g < 0.1, "tinted color {c:?}");
        }
        other => panic!("expected tinted solid fill, got {other:?}"),
    }
}

#[test]
fn stroke_override_replaces_every_stroke_width() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><path d="M0 5 L10 5" stroke="#000000" stroke-width="1" fill="none"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let width_of = |cmds: &[DrawCommand]| {
        only_path(cmds)
            .1
            .stroke
            .as_ref()
            .expect("stroked path")
            .width
    };

    let base = data.commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert!(
        (width_of(&base) - 1.0).abs() < 1e-3,
        "own width kept: {}",
        width_of(&base)
    );
    let thick = data.commands_for(10.0, 10.0, None, widened(4.0), ObjectFit::Contain);
    assert!(
        (width_of(&thick) - 4.0).abs() < 1e-3,
        "override applied: {}",
        width_of(&thick)
    );
    assert!(!Arc::ptr_eq(&base, &thick));
}

fn widened(width: f32) -> ArtworkStroke {
    ArtworkStroke {
        width: Some(width),
        ..ArtworkStroke::default()
    }
}

fn stroke_drawn(svg: &str, side: f32, stroke: ArtworkStroke) -> Stroke {
    let data = SvgData::from_str(svg).unwrap();
    let cmds = data.commands_for(side, side, None, stroke, ObjectFit::Contain);
    only_path(&cmds).1.stroke.expect("a stroked path")
}

const HALF_SIZE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="48" height="48"><path d="M2 12 L22 12" fill="none" stroke="#000" stroke-width="2" stroke-dasharray="4 2"/></svg>"##;

#[test]
fn a_stroke_in_pixels_is_as_wide_as_its_number_at_every_size() {
    let own = ArtworkStroke {
        in_pixels: true,
        ..ArtworkStroke::default()
    };
    let given = ArtworkStroke {
        in_pixels: true,
        ..widened(1.0)
    };
    for side in [12.0, 24.0, 96.0] {
        let drawn = stroke_drawn(HALF_SIZE, side, own);
        assert_eq!(drawn.width, 2.0, "its own number, at {side}");
        assert_eq!(drawn.dash.unwrap().lengths(), &[4.0, 2.0], "at {side}");
        assert_eq!(stroke_drawn(HALF_SIZE, side, given).width, 1.0, "at {side}");
    }
}

#[test]
fn a_stroke_not_in_pixels_grows_with_the_artwork() {
    for (side, width) in [(12.0, 1.0), (24.0, 2.0), (96.0, 8.0)] {
        assert_eq!(
            stroke_drawn(HALF_SIZE, side, ArtworkStroke::default()).width,
            width
        );
        assert_eq!(
            stroke_drawn(HALF_SIZE, side, widened(1.0)).width,
            width / 2.0
        );
    }
}

#[test]
fn only_artwork_drawn_in_strokes_says_it_has_them() {
    let filled = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#f00"/></svg>"##;
    let blurred = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><filter id="b"><feGaussianBlur stdDeviation="1"/></filter></defs><path d="M1 1 L9 9" stroke="#000" filter="url(#b)"/></svg>"##;
    for (svg, strokes) in [(HALF_SIZE, true), (filled, false), (blurred, false)] {
        assert_eq!(SvgData::from_str(svg).unwrap().has_strokes(), strokes);
    }
}

#[test]
fn artwork_without_strokes_is_drawn_the_same_however_strokes_are_asked_for() {
    let filled = SvgData::from_str(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M3 11L12 3l9 8v10H3z" fill="#f00"/></svg>"##).unwrap();
    let plain = filled.commands_for(
        16.0,
        16.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let asked = ArtworkStroke {
        in_pixels: true,
        grid: Some(PixelGrid {
            density: 1.0,
            places: true,
        }),
        ..widened(3.0)
    };
    assert_eq!(
        *plain,
        *filled.commands_for(16.0, 16.0, None, asked, ObjectFit::Contain)
    );
}

#[test]
fn a_dashed_stroke_stays_vector_and_scales_its_pattern() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><path d="M0 5 L10 5" stroke="#000000" stroke-width="1" stroke-dasharray="1 2 3" stroke-dashoffset="1" fill="none"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let cmds = data.commands_for(
        20.0,
        20.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let dash = only_path(&cmds)
        .1
        .stroke
        .as_ref()
        .expect("stroked path")
        .dash
        .expect("a dashed stroke");
    assert_eq!(dash.lengths(), &[2.0, 4.0, 6.0, 2.0, 4.0, 6.0]);
    assert_eq!(dash.offset(), 2.0);
}

#[test]
fn commands_for_is_memoized() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let a = data.commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    let b = data.commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert!(Arc::ptr_eq(&a, &b), "same args must return the same Arc");
    let c = data.commands_for(
        20.0,
        20.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert!(
        !Arc::ptr_eq(&a, &c),
        "different args must return a different Arc"
    );
}

// The three walks over a baked vector list — the hasher, the re-fitter and the serializer — each answered differently when handed a command outside the set. `VectorCommand` is the set, so there is no fourth case to disagree about.
#[cfg(feature = "bake")]
#[test]
fn a_baked_vector_list_round_trips_through_every_walk() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><rect width="10" height="10" fill="#00ff00"/></svg>"##;
    let baked = SvgData::from_str(svg).unwrap();
    let source = super::bake_to_source(svg).unwrap();
    assert!(source.contains("VectorCommand::Path"), "{source}");

    let commands = baked.commands_for(
        20.0,
        20.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert!(
        commands.iter().all(|c| matches!(
            c,
            DrawCommand::Path { .. } | DrawCommand::PushLayer { .. } | DrawCommand::PopLayer
        )),
        "a vector list re-fits to exactly the commands it is made of"
    );
}

#[cfg(feature = "bake")]
#[test]
fn a_baked_radial_gradient_is_spelled_as_the_transform_of_its_unit_circle() {
    let source = super::bake_to_source(RADIAL).unwrap();
    assert!(
        source.contains(
            "Gradient::elliptical(Transform { a: 5.0f32, b: 0.0f32, c: 0.0f32, d: 5.0f32, e: 5.0f32, f: 5.0f32 },"
        ),
        "{source}"
    );
}

#[test]
fn id_is_stable_across_instances() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><rect width="10" height="10"/></svg>"##;
    assert_eq!(
        SvgData::from_str(svg).unwrap().id(),
        SvgData::from_str(svg).unwrap().id()
    );
}

// Artwork baked and artwork parsed at run time draw the same display list, whatever they are fitted to and however their strokes are drawn.
#[cfg(feature = "dynamic-svg")]
mod equivalence {
    use std::sync::Arc;

    use super::super::bake::bake;
    use super::{ArtworkStroke, ObjectFit, RADIAL, STROKE_GRADIENT, SvgData};
    use renderer_core::{Color, DrawCommand};

    // The non-square ones force an offset under contain and cover, and a stretch under fill.
    const SIZES: &[(f32, f32)] = &[
        (20.0, 20.0),
        (20.0, 40.0),
        (40.0, 20.0),
        (60.0, 60.0),
        (30.0, 30.0),
    ];

    const FITS: &[ObjectFit] = &[ObjectFit::Contain, ObjectFit::Cover, ObjectFit::Fill];

    /// The widths the picture was drawn with, ones over them, and each in pixels.
    const STROKES: &[ArtworkStroke] = &[
        stroked(None, false),
        stroked(Some(0.5), false),
        stroked(Some(3.0), false),
        stroked(None, true),
        stroked(Some(1.5), true),
    ];

    const fn stroked(width: Option<f32>, in_pixels: bool) -> ArtworkStroke {
        ArtworkStroke {
            width,
            in_pixels,
            grid: None,
        }
    }

    fn tints() -> [Option<Color>; 3] {
        [
            None,
            Some(Color::rgba(0.0, 0.0, 1.0, 0.5)),
            Some(Color::rgba(1.0, 0.5, 0.0, 1.0)),
        ]
    }

    fn dynamic(
        svg: &str,
        w: f32,
        h: f32,
        tint: Option<Color>,
        stroke: ArtworkStroke,
        fit: ObjectFit,
    ) -> Arc<Vec<DrawCommand>> {
        SvgData::from_str(svg)
            .unwrap()
            .commands_for(w, h, tint, stroke, fit)
    }

    fn baked(
        svg: &str,
        w: f32,
        h: f32,
        tint: Option<Color>,
        stroke: ArtworkStroke,
        fit: ObjectFit,
    ) -> Arc<Vec<DrawCommand>> {
        let (size, baked) = bake(svg).unwrap();
        SvgData::from_baked(size, baked).commands_for(w, h, tint, stroke, fit)
    }

    fn assert_vector_equivalent(svg: &str) {
        for &(w, h) in SIZES {
            for tint in tints() {
                for &fit in FITS {
                    for &stroke in STROKES {
                        let d = dynamic(svg, w, h, tint, stroke, fit);
                        let b = baked(svg, w, h, tint, stroke, fit);
                        assert_eq!(
                            *d, *b,
                            "baked != dynamic at ({w}x{h}) tint={tint:?} stroke={stroke:?} fit={fit:?}\n dynamic={d:#?}\n baked={b:#?}"
                        );
                    }
                }
            }
        }
    }

    // A rasterized fallback can only match structurally: `Image`'s equality compares a fresh per-instance id, and the dynamic fallback rasterizes at twice the fitted size while the bake uses twice intrinsic. What must agree is placement — the same single image in the same content rect with the same filter.
    fn assert_raster_structurally_equivalent(svg: &str) {
        for &(w, h) in SIZES {
            for tint in tints() {
                for &fit in FITS {
                    let d = dynamic(svg, w, h, tint, ArtworkStroke::default(), fit);
                    let b = baked(svg, w, h, tint, ArtworkStroke::default(), fit);
                    assert_eq!(d.len(), 1, "dynamic raster should be one command");
                    assert_eq!(b.len(), 1, "baked raster should be one command");
                    let context = format!("({w}x{h}) tint={tint:?} fit={fit:?}");
                    assert_fallback_pixels(&d[0], tint, &format!("dynamic {context}"));
                    assert_fallback_pixels(&b[0], tint, &format!("baked {context}"));
                    match (&d[0], &b[0]) {
                        (
                            DrawCommand::Image {
                                rect: rd,
                                raster: fd,
                                ..
                            },
                            DrawCommand::Image {
                                rect: rb,
                                raster: fb,
                                ..
                            },
                        ) => {
                            assert_eq!(
                                rd, rb,
                                "raster content rect mismatch at ({w}x{h}) fit={fit:?}"
                            );
                            assert_eq!(fd, fb, "raster filter mismatch at ({w}x{h}) fit={fit:?}");
                        }
                        other => panic!("expected an Image fallback from both, got {other:?}"),
                    }
                }
            }
        }
    }

    const FILLS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><rect x="0" y="0" width="10" height="10" fill="#ff0000"/></svg>"##;
    const STROKE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" width="20" height="20"><rect x="2" y="2" width="16" height="16" fill="none" stroke="#00ff00" stroke-width="2"/></svg>"##;
    const GRADIENT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="10" y2="0"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>"##;
    const OPACITY_GROUP: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><g opacity="0.5"><rect width="10" height="10" fill="#00ff00"/></g></svg>"##;
    /// Drawn on a grid half the size it is shown at, one of its strokes inside a group scaled again.
    const SCALED_STROKES: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="48" height="48"><path d="M2 12 L22 12" fill="none" stroke="#00ff00" stroke-width="2"/><g transform="scale(2)"><path d="M1 6 L11 6" fill="none" stroke="#0000ff" stroke-width="1"/></g></svg>"##;
    const DASHED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" width="20" height="20"><rect x="2" y="2" width="16" height="16" fill="none" stroke="#00ff00" stroke-width="2" stroke-dasharray="1 4" stroke-dashoffset="3"/></svg>"##;
    const RASTER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><defs><filter id="b"><feGaussianBlur stdDeviation="1"/></filter></defs><g filter="url(#b)"><rect width="10" height="10" fill="#ff0000"/></g></svg>"##;

    // The pixmap is premultiplied and covers the blurred red square, whose center is fully inside the blur. A tint is srcIn: its color scaled by the coverage and by its own alpha.
    fn assert_fallback_pixels(command: &DrawCommand, tint: Option<Color>, context: &str) {
        let DrawCommand::Image { data, .. } = command else {
            panic!("expected an Image fallback, got {command:?}");
        };
        let pixels = data.pixels();
        let center = (data.height() / 2 * data.width() + data.width() / 2) as usize;
        let px: [u8; 4] = pixels[center * 4..center * 4 + 4].try_into().unwrap();
        let near = |a: u8, b: f32| (a as f32 - b).abs() <= 1.0;
        match tint {
            None => assert_eq!(px, [255, 0, 0, 255], "untinted center pixel, {context}"),
            Some(t) => {
                let alpha = t.a * 255.0;
                assert!(near(px[3], alpha), "tinted alpha {px:?}, {context}");
                assert!(near(px[0], t.r * alpha), "tinted red {px:?}, {context}");
                assert!(near(px[1], t.g * alpha), "tinted green {px:?}, {context}");
                assert!(near(px[2], t.b * alpha), "tinted blue {px:?}, {context}");
            }
        }
        assert!(
            pixels.as_chunks::<4>().0.iter().all(|p| p[0] <= p[3]),
            "premultiplied red never exceeds alpha, {context}"
        );
    }

    #[test]
    fn fills_only_equivalent() {
        assert_vector_equivalent(FILLS);
    }

    #[test]
    fn stroke_equivalent() {
        assert_vector_equivalent(STROKE);
    }

    #[test]
    fn strokes_of_scaled_drawings_equivalent() {
        assert_vector_equivalent(SCALED_STROKES);
    }

    #[test]
    fn dashed_stroke_equivalent() {
        assert_vector_equivalent(DASHED);
    }

    #[test]
    fn linear_gradient_equivalent() {
        assert_vector_equivalent(GRADIENT);
    }

    #[test]
    fn radial_gradient_equivalent() {
        assert_vector_equivalent(RADIAL);
    }

    #[test]
    fn gradient_stroke_equivalent() {
        assert_vector_equivalent(STROKE_GRADIENT);
    }

    #[test]
    fn opacity_group_equivalent() {
        assert_vector_equivalent(OPACITY_GROUP);
    }

    #[test]
    fn raster_fallback_equivalent() {
        assert_raster_structurally_equivalent(RASTER);
    }
}

#[test]
fn runtime_svg_does_not_read_a_device_path_through_image_href() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10">
        <image href="/dev/zero" width="10" height="10"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let cmds = data.commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert!(
        !cmds.iter().any(|c| matches!(c, DrawCommand::Image { .. })),
        "{cmds:?}"
    );
}

#[test]
fn runtime_svg_does_not_draw_a_local_file_through_image_href() {
    let path = std::env::temp_dir().join(format!("telar-svg-href-{}.svg", std::process::id()));
    std::fs::write(
        &path,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##,
    )
    .unwrap();
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><image href="{}" width="10" height="10"/></svg>"##,
        path.display()
    );
    let result = SvgData::from_str(&svg);
    std::fs::remove_file(&path).unwrap();
    let cmds = result.unwrap().commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert!(cmds.is_empty(), "local file was drawn: {cmds:?}");
}

#[test]
fn runtime_svg_still_draws_a_data_url_image() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="10" height="10"><image href="data:image/svg+xml;utf8,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10' width='10' height='10'%3E%3Crect width='10' height='10' fill='%23ff0000'/%3E%3C/svg%3E" width="10" height="10"/></svg>"##;
    let data = SvgData::from_str(svg).unwrap();
    let cmds = data.commands_for(
        10.0,
        10.0,
        None,
        ArtworkStroke::default(),
        ObjectFit::Contain,
    );
    assert!(
        cmds.iter().any(|c| matches!(c, DrawCommand::Image { .. })),
        "data URL image was not drawn: {cmds:?}"
    );
}

mod raster_size {
    use super::super::raster::raster_px;

    #[test]
    fn renders_at_twice_the_region_rounded_up() {
        assert_eq!(raster_px(10.2, 3.1), (21, 7));
    }

    #[test]
    fn a_region_below_a_pixel_still_gets_one() {
        assert_eq!(raster_px(0.0, 0.0), (1, 1));
    }

    #[test]
    fn the_long_side_at_the_limit_is_not_scaled() {
        assert_eq!(raster_px(2048.0, 1024.0), (4096, 2048));
    }

    #[test]
    fn a_larger_region_is_clamped_with_its_aspect_kept() {
        assert_eq!(raster_px(8192.0, 1024.0), (4096, 512));
        assert_eq!(raster_px(1024.0, 8192.0), (512, 4096));
    }

    #[test]
    fn a_thin_strip_clamped_keeps_one_pixel() {
        assert_eq!(raster_px(1.0e6, 0.001), (4096, 1));
    }
}

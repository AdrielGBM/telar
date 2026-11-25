[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};
use crate::shared::components::prop_row::{PropRowProps, prop_row};
use std::sync::Arc;

// The widest x the fixed-coordinate art reaches, so the drawing can be scaled to fit a narrower canvas.
const PATHS_DESIGN_W: f32 = 520.0;

fn draw_paths(rect: Rect) -> RenderNode {
    let t = crate::core::theme::theme();
    let (primary, success, danger, warning, purple, ink, muted) = (
        t.primary, t.success, t.danger, t.warning, t.purple, t.ink, t.muted,
    );
    let mut kids: Vec<RenderNode> = Vec::new();

    // Row 1 — filled and stroked polygons.
    let triangle = Arc::new(PathData::polygon(&[
        Point::new(60.0, 30.0),
        Point::new(110.0, 120.0),
        Point::new(10.0, 120.0),
    ]));
    kids.push(RenderNode::path(
        triangle,
        PathStyle::default().with_fill(primary),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("polygon fill"),
        Rect {
            x: 0.0,
            y: 128.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let star = {
        let (cx, cy, outer, inner) = (230.0f32, 76.0f32, 48.0f32, 20.0f32);
        let pts: Vec<Point> = (0..10)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 10.0 - std::f32::consts::FRAC_PI_2;
                let r = if i % 2 == 0 { outer } else { inner };
                Point::new(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        Arc::new(PathData::polygon(&pts))
    };
    kids.push(RenderNode::path(
        star,
        PathStyle::default()
            .with_fill(warning)
            .with_stroke(Stroke::new(ink, 1.5)),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("fill + stroke"),
        Rect {
            x: 175.0,
            y: 128.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    // Even-odd fill carves a hole where two rectangles overlap.
    let donut = Arc::new(
        PathData::new()
            .move_to(Point::new(360.0, 30.0))
            .line_to(Point::new(460.0, 30.0))
            .line_to(Point::new(460.0, 120.0))
            .line_to(Point::new(360.0, 120.0))
            .close()
            .move_to(Point::new(385.0, 55.0))
            .line_to(Point::new(435.0, 55.0))
            .line_to(Point::new(435.0, 95.0))
            .line_to(Point::new(385.0, 95.0))
            .close(),
    );
    kids.push(RenderNode::path(
        donut,
        PathStyle::default()
            .with_fill(purple)
            .with_fill_rule(FillRule::EvenOdd),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("even-odd fill"),
        Rect {
            x: 350.0,
            y: 128.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    // Row 2 — Bézier curves.
    let quad = Arc::new(
        PathData::new()
            .move_to(Point::new(10.0, 250.0))
            .quad_to(Point::new(80.0, 180.0), Point::new(150.0, 250.0)),
    );
    kids.push(RenderNode::path(
        quad,
        PathStyle::default().with_stroke(Stroke::new(success, 3.0).with_cap(LineCap::Round)),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("quad_to arch"),
        Rect {
            x: 0.0,
            y: 258.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let cubic = Arc::new(PathData::new().move_to(Point::new(185.0, 200.0)).cubic_to(
        Point::new(260.0, 200.0),
        Point::new(185.0, 250.0),
        Point::new(260.0, 250.0),
    ));
    kids.push(RenderNode::path(
        cubic,
        PathStyle::default().with_stroke(Stroke::new(danger, 3.0).with_cap(LineCap::Round)),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("cubic_to S-curve"),
        Rect {
            x: 175.0,
            y: 258.0,
            width: 160.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    // A drop shadow under a hand-rolled circle.
    let k = 0.5523f32;
    let (cx, cy, r) = (410.0f32, 220.0f32, 34.0f32);
    let circle = Arc::new(
        PathData::new()
            .move_to(Point::new(cx, cy - r))
            .cubic_to(
                Point::new(cx + k * r, cy - r),
                Point::new(cx + r, cy - k * r),
                Point::new(cx + r, cy),
            )
            .cubic_to(
                Point::new(cx + r, cy + k * r),
                Point::new(cx + k * r, cy + r),
                Point::new(cx, cy + r),
            )
            .cubic_to(
                Point::new(cx - k * r, cy + r),
                Point::new(cx - r, cy + k * r),
                Point::new(cx - r, cy),
            )
            .cubic_to(
                Point::new(cx - r, cy - k * r),
                Point::new(cx - k * r, cy - r),
                Point::new(cx, cy - r),
            )
            .close(),
    );
    kids.push(RenderNode::path(
        circle,
        PathStyle::default()
            .with_fill(primary)
            .with_shadow(Shadow::new(3.0, 5.0, 8.0, Color::rgba(0.0, 0.0, 0.0, 0.4))),
    ));
    kids.push(RenderNode::text(
        telar::static_rc_str!("path + drop shadow"),
        Rect {
            x: 350.0,
            y: 268.0,
            width: 170.0,
            height: 14.0,
        },
        TextStyle::new(11.0, muted),
    ));

    let scale = (rect.width / PATHS_DESIGN_W).min(1.0);
    RenderNode::transform_with(Transform::scale_around(scale, scale, 0.0, 0.0), kids)
}

const DASH_CELL: f32 = 24.0;

fn draw_dashes(rect: Rect) -> RenderNode {
    let t = crate::core::theme::theme();
    let mut kids: Vec<RenderNode> = Vec::new();

    let (cols, rows) = ((rect.width / DASH_CELL).floor() as usize, 3usize);
    let mut grid = PathData::new();
    for row in 0..=rows {
        let y = row as f32 * DASH_CELL + 0.5;
        grid = grid
            .move_to(Point::new(0.0, y))
            .line_to(Point::new(cols as f32 * DASH_CELL, y));
    }
    for col in 0..=cols {
        let x = col as f32 * DASH_CELL + 0.5;
        grid = grid
            .move_to(Point::new(x, 0.0))
            .line_to(Point::new(x, rows as f32 * DASH_CELL));
    }
    kids.push(RenderNode::path(
        Arc::new(grid),
        PathStyle::default().with_stroke(Stroke::new(t.muted, 1.0).with_dash(&[1.0, 4.0], 0.0)),
    ));

    let top = rows as f32 * DASH_CELL + 28.0;
    let samples = [
        (
            Stroke::new(t.primary, 2.0).with_dash(&[8.0, 4.0], 0.0),
            "8 4",
        ),
        (
            Stroke::new(t.success, 3.0)
                .with_cap(LineCap::Round)
                .with_dash(&[0.0, 7.0], 0.0),
            "0 7, round caps",
        ),
        (
            Stroke::new(t.danger, 2.0).with_dash(&[10.0, 4.0, 2.0, 4.0], 0.0),
            "10 4 2 4",
        ),
    ];
    let mut waves: Vec<RenderNode> = Vec::new();
    let mut x = 0.0f32;
    for (stroke, label) in samples {
        let wave = PathData::new().move_to(Point::new(x, top + 20.0)).cubic_to(
            Point::new(x + 40.0, top - 10.0),
            Point::new(x + 80.0, top + 50.0),
            Point::new(x + 140.0, top + 20.0),
        );
        waves.push(RenderNode::path(
            Arc::new(wave),
            PathStyle::default().with_stroke(stroke),
        ));
        waves.push(RenderNode::text(
            label,
            Rect {
                x,
                y: top + 50.0,
                width: 150.0,
                height: 14.0,
            },
            TextStyle::new(11.0, t.muted),
        ));
        x += 170.0;
    }
    let scale = (rect.width / PATHS_DESIGN_W).min(1.0);
    kids.push(RenderNode::transform_with(
        Transform::scale_around(scale, scale, 0.0, 0.0),
        waves,
    ));

    RenderNode::group(kids)
}

[view]
col gap:20
    doc_header kicker:"MEDIA" title:"Paths" desc:"Build vector geometry with PathData — lines, quadratic and cubic Béziers, winding vs even-odd fills, stroke caps and dashes, and per-path shadows — then draw it in a Canvas."
    example title:"Polygons, curves, fills and a path shadow"
        card
            canvas paint:draw_paths height:430
        code_line code:"PathData::new().move_to(p).cubic_to(a, b, c)   >   RenderNode::path(d, style)"
    example title:"Declarative paths in [view]"
        card
            row gap:28 align:center
                path d:"M0,0 L100,0 L50,80 Z" fill:$theme.primary stroke:$theme.ink stroke_width:2 width:100 height:80
                path d:"M6,42 L34,70 L74,14" stroke:$theme.success stroke_width:7 width:80 height:80
                path d:"M40,2 L50,30 L80,30 L56,48 L64,78 L40,60 L16,78 L24,48 L0,30 L30,30 Z" fill:$theme.warning stroke:$theme.ink stroke_width:1 width:80 height:80
        code_line code:"path d:\"M0,0 L100,0 L50,80 Z\" fill:$theme.primary stroke:$theme.ink stroke_width:2 width:100 height:80"
    example title:"Dashed strokes"
        card
            col gap:16
                canvas paint:draw_dashes height:180
                row gap:28 align:center
                    path d:"M0,40 L120,40" stroke:$theme.ink stroke_width:1 stroke_dash:"1 4" width:120 height:80
                    path d:"M0,0 L100,0 L50,80 Z" stroke:$theme.primary stroke_width:2 stroke_dash:"6 3" width:100 height:80
                    path d:"M40,2 L50,30 L80,30 L56,48 L64,78 L40,60 L16,78 L24,48 L0,30 L30,30 Z" stroke:$theme.warning stroke_width:2 stroke_dash:"8 4" stroke_dash_offset:4 width:80 height:80
        code_line code:"path d:\"M0,0 L100,0 L50,80 Z\" stroke:$theme.primary stroke_width:2 stroke_dash:\"6 3\"   /   Stroke::new(c, 1.0).with_dash(&[1.0, 4.0], 0.0)"
    example title:"The PathData API"
        col gap:6
            prop_row name:"move_to / line_to" values:"Point" about:"Start a subpath, add a straight segment."
            prop_row name:"quad_to / cubic_to" values:"Points" about:"Quadratic and cubic Bézier curves."
            prop_row name:"fill_rule" values:"Winding · EvenOdd" about:"How overlapping regions are filled."
            prop_row name:"Stroke::with_cap" values:"Butt·Round·Square" about:"Line ends (and with_join for corners)."
            prop_row name:"Stroke::with_dash" values:"pattern, offset" about:"Drawn and skipped lengths, and where the stroke starts in them."

[previews "Media/Paths" layout:padded]
A `path` with a `view_box` draws its data scaled into whatever box it is laid out in, in the ink of the text around it.

[preview "View box"]
row gap:8 align:center color:#ff0000
    path d:"M4,12 A8,8 0 0 1 20,12 L20,20" view_box:"0 0 24 24" stroke:$text.ink stroke_width:2 stroke_cap:round width:24 height:24 a11y:hidden
    path d:"M4,12 A8,8 0 0 1 20,12 L20,20" view_box:"0 0 24 24" stroke:$text.ink stroke_width:2 stroke_cap:round width:48 height:48 a11y:hidden

[play]
let drawn: Vec<(Vec<telar::Point>, Option<telar::Paint>)> = canvas
    .frame()
    .commands
    .iter()
    .filter_map(|command| match command {
        telar::DrawCommand::Path { data, style } => Some((
            data.verbs()
                .iter()
                .flat_map(|verb| match *verb {
                    telar::PathVerb::MoveTo(p) | telar::PathVerb::LineTo(p) => vec![p],
                    telar::PathVerb::QuadTo { ctrl, to } => vec![ctrl, to],
                    telar::PathVerb::CubicTo { ctrl1, ctrl2, to } => vec![ctrl1, ctrl2, to],
                    telar::PathVerb::Close => Vec::new(),
                })
                .collect(),
            style.stroke.map(|stroke| stroke.paint),
        )),
        _ => None,
    })
    .collect();
let [(small, small_ink), (large, large_ink)] = drawn.as_slice() else {
    return Err(PlayError::new(format!(
        "two paths are drawn, got {}",
        drawn.len()
    )));
};
let doubled: Vec<telar::Point> = small
    .iter()
    .map(|p| telar::Point::new(p.x * 2.0, p.y * 2.0))
    .collect();
if *large != doubled {
    return Err(PlayError::new(format!(
        "the 48px box draws the 24px one at twice the scale: {small:?} then {large:?}"
    )));
}
let red = Some(telar::Paint::Solid(telar::Color::rgba(1.0, 0.0, 0.0, 1.0)));
if *small_ink != red || *large_ink != red {
    return Err(PlayError::new(format!(
        "both strokes take the ink of the row they sit in: {small_ink:?}, {large_ink:?}"
    )));
}

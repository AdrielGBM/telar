//! Smoke test for the headless (offscreen) rendering path: build a windowless renderer, render a simple frame, and confirm `read_rgba` returns a tightly-packed, non-zero RGBA buffer with the drawn rect distinguishable from the cleared background. Skips when no GPU adapter is available, unless `TELAR_REQUIRE_GPU` says one was expected — see [`skip_without_gpu`].

use telar_renderer_hardware::testing::skip_without_gpu;

use std::sync::Arc;

use geometry_core::{Point, Rect, Transform};
use platform_headless::HeadlessWindow;
use renderer_core::{
    BackdropBlur, BlendMode, BorderRadius, Color, DrawCommand, Gradient, ImageData, ImageFill,
    Paint, PathData, PathStyle, Raster, RectStyle, RenderBackend, Shadow, ShapeStyle, Stroke,
    TextShadow, TextStyle,
};
use renderer_software::{SoftwareRenderer, SoftwareRendererConfig};
use renderer_text::TextShaperConfig;
use telar_renderer_hardware::HardwareRenderer;

#[test]
fn headless_renders_non_empty_frame() {
    let w = 64u32;
    let h = 48u32;

    let mut renderer = match pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
        w,
        h,
        None,
        false,
        TextShaperConfig::default(),
        renderer_core::DebugSettings::default(),
    )) {
        Ok(r) => r,
        Err(e) => {
            skip_without_gpu("headless smoke test", e);
            return;
        }
    };

    let cmds = vec![DrawCommand::Rect {
        rect: Rect::new(8.0, 8.0, 40.0, 30.0),
        style: Arc::new(RectStyle::filled(Color::rgb(0.2, 0.6, 0.9), 4.0)),
    }];

    renderer.begin_frame(w, h, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::rgb(0.05, 0.05, 0.08)))
        .expect("render_frame");

    let pixels = renderer.read_rgba().expect("read_rgba");
    assert_eq!(
        pixels.len(),
        (w * h * 4) as usize,
        "read_rgba must be tightly packed width*height*4"
    );
    assert!(
        pixels.iter().any(|&b| b != 0),
        "rendered frame is entirely zero — nothing was drawn"
    );

    let center = (((h / 2) * w + (w / 2)) * 4) as usize;
    assert_ne!(
        &pixels[center..center + 3],
        &pixels[0..3],
        "rect region should differ from cleared background"
    );
}

/// A gradient-painted stroke must vary along the trace, not flatten to its first stop.
///
/// The hardware backend used to resolve a stroke's paint with `solid_color()`, which returns stop 0 — so a red→blue stroke came out uniformly red on GPU while the software backend painted the real ramp. Asserted as "each end leans toward its own stop" rather than on exact values, so it does not encode llvmpipe's rounding; before the fix both ends read red and the second assertion fails.
#[test]
fn a_gradient_stroke_varies_along_the_path() {
    let (w, h) = (64u32, 32u32);
    let Some(mut renderer) = headless(w, h) else {
        return;
    };

    let (x0, x1, y) = (8.0f32, 56.0f32, 16.0f32);
    let cmds = vec![DrawCommand::Path {
        data: Arc::new(
            PathData::new()
                .move_to(Point::new(x0, y))
                .line_to(Point::new(x1, y)),
        ),
        style: Arc::new(PathStyle {
            stroke: Some(Stroke::new(red_to_blue(x0, x1, y), 12.0)),
            ..Default::default()
        }),
    }];

    renderer.begin_frame(w, h, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");

    let at = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        (pixels[i], pixels[i + 2])
    };
    let (lr, lb) = at(14, y as u32);
    let (rr, rb) = at(50, y as u32);

    assert!(
        lr > lb,
        "the start of the stroke should lean red, got r={lr} b={lb}"
    );
    assert!(
        rb > rr,
        "the end of the stroke should lean blue, got r={rr} b={rb} — a flattened stroke paints stop 0 everywhere"
    );
}

/// Builds a headless renderer, or `None` when the machine has no GPU adapter (CI without one).
fn headless(w: u32, h: u32) -> Option<HardwareRenderer<HeadlessWindow>> {
    match pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
        w,
        h,
        None,
        false,
        TextShaperConfig::default(),
        renderer_core::DebugSettings::default(),
    )) {
        Ok(r) => Some(r),
        Err(e) => {
            skip_without_gpu("layer-target test", e);
            None
        }
    }
}

/// A red→blue linear gradient spanning `x0..x1` at height `y`.
fn red_to_blue(x0: f32, x1: f32, y: f32) -> Paint {
    Paint::Gradient(Gradient::linear(
        Point::new(x0, y),
        Point::new(x1, y),
        &[
            (0.0, Color::rgb(1.0, 0.0, 0.0)),
            (1.0, Color::rgb(0.0, 0.0, 1.0)),
        ],
    ))
}

/// A rect's border is drawn by the same SDF shader as its fill, from its own paint slots — so a gradient stroke ramps across the border instead of painting stop 0 all the way round. The two sampled points sit on the top edge, inside the stroke band, near each end.
#[test]
fn a_gradient_stroke_varies_along_a_rect_border() {
    let (w, h) = (64u32, 40u32);
    let Some(mut renderer) = headless(w, h) else {
        return;
    };

    let (x0, x1) = (4.0f32, 60.0f32);
    let cmds = vec![DrawCommand::Rect {
        rect: Rect::new(x0, 4.0, x1 - x0, 32.0),
        style: Arc::new(RectStyle {
            fill: None,
            border: Some(renderer_core::Border::uniform(
                red_to_blue(x0, x1, 4.0),
                6.0,
            )),
            ..Default::default()
        }),
    }];

    renderer.begin_frame(w, h, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");
    let at = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        (pixels[i], pixels[i + 2])
    };

    let (lr, lb) = at(9, 6);
    let (rr, rb) = at(55, 6);
    assert!(
        lr > lb,
        "the border's left end should lean red, r={lr} b={lb}"
    );
    assert!(
        rb > rr,
        "the border's right end should lean blue, r={rr} b={rb} — a flattened stroke paints stop 0 everywhere"
    );
}

/// The `line` primitive resolves its paint per fragment for the same reason.
#[test]
fn a_gradient_line_varies_along_its_length() {
    let (w, h) = (64u32, 32u32);
    let Some(mut renderer) = headless(w, h) else {
        return;
    };

    let (x0, x1, y) = (8.0f32, 56.0f32, 16.0f32);
    let cmds = vec![DrawCommand::Line {
        p1: Point::new(x0, y),
        p2: Point::new(x1, y),
        style: Arc::new(Stroke::new(red_to_blue(x0, x1, y), 10.0)),
    }];

    renderer.begin_frame(w, h, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");
    let at = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        (pixels[i], pixels[i + 2])
    };

    let (lr, lb) = at(14, y as u32);
    let (rr, rb) = at(50, y as u32);
    assert!(lr > lb, "the line's start should lean red, r={lr} b={lb}");
    assert!(
        rb > rr,
        "the line's end should lean blue, r={rr} b={rb} — a flattened paint uses stop 0 everywhere"
    );
}

/// A stroke is blended by its alpha, over its body and along its soft edge alike.
#[test]
fn a_translucent_line_shows_what_is_behind_it_on_the_gpu() {
    const W: u32 = 64;
    const H: u32 = 32;
    let clear = Color::WHITE;
    let cmds = vec![DrawCommand::Line {
        p1: Point::new(8.0, 16.0),
        p2: Point::new(56.0, 16.0),
        style: Arc::new(Stroke::new(
            Color::from_rgb_u8(204, 0, 0).with_alpha(0.5),
            10.0,
        )),
    }];
    let Some(gpu) = drawn_on_the_gpu(W, H, &cmds, clear) else {
        return;
    };
    let software = drawn_in_software(W, H, &cmds, clear);

    let (drawn, expected) = (gpu.rgb(32, 16), software.rgb(32, 16));
    assert!(
        drawn.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
        "half of the white behind shows through: {drawn:?}, {expected:?} in software"
    );
}

/// lyon strokes solid lines, so a dashed path and a dashed line both reach the GPU already cut into their dashes.
#[test]
fn a_dashed_stroke_leaves_its_gaps_on_the_gpu() {
    let (w, h) = (64u32, 48u32);
    let Some(mut renderer) = headless(w, h) else {
        return;
    };

    let dashed = Stroke::new(Color::WHITE, 4.0).with_dash(&[8.0, 8.0], 0.0);
    let cmds = vec![
        DrawCommand::Path {
            data: Arc::new(
                PathData::new()
                    .move_to(Point::new(8.0, 16.0))
                    .line_to(Point::new(56.0, 16.0)),
            ),
            style: Arc::new(PathStyle {
                stroke: Some(dashed),
                ..Default::default()
            }),
        },
        DrawCommand::Line {
            p1: Point::new(8.0, 32.0),
            p2: Point::new(56.0, 32.0),
            style: Arc::new(dashed),
        },
    ];

    renderer.begin_frame(w, h, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");
    let red = |x: u32, y: u32| pixels[((y * w + x) * 4) as usize];

    for (what, y) in [("path", 16), ("line", 32)] {
        for dash in [12, 28, 44] {
            assert!(red(dash, y) > 200, "the {what} paints its dash at x={dash}");
            assert!(
                red(dash + 8, y) < 40,
                "the {what} leaves its gap at x={}",
                dash + 8
            );
        }
    }
}

// `highlight` recolors exactly one cell, so two renders differing only in it produce a single-cell dirty rect.
fn grid_scene(highlight: Option<usize>) -> Vec<DrawCommand> {
    const W: f32 = 800.0;
    const H: f32 = 600.0;
    let cols = 10usize;
    let rows = 8usize;
    let pad = 8.0f32;
    let cw = (W - pad) / cols as f32;
    let ch = (H - pad) / rows as f32;
    let mut cmds = vec![DrawCommand::Rect {
        rect: Rect::new(0.0, 0.0, W, H),
        style: Arc::new(RectStyle::filled(Color::from_rgb_u8(20, 20, 28), 0.0)),
    }];
    for r in 0..rows {
        for c in 0..cols {
            let idx = r * cols + c;
            let x = pad + c as f32 * cw;
            let y = pad + r as f32 * ch;
            let color = if highlight == Some(idx) {
                Color::from_rgb_u8(240, 60, 60)
            } else {
                Color::from_rgb_u8(60, 70, 90)
            };
            cmds.push(DrawCommand::Rect {
                rect: Rect::new(x, y, cw - pad, ch - pad),
                style: Arc::new(RectStyle::filled(color, 4.0)),
            });
        }
    }
    cmds
}

/// Rendering frame B *after* frame A (so B goes through the damage-prime path — prime the retained frame A, repaint only the changed cell) must produce the same pixels as rendering B from scratch (a full repaint). A missing or ghosted cell would leave a whole cell (~1.6% of the surface) diverging, far above the MSAA-edge tolerance. Skips without a GPU, and is only exercised on the MSAA path (`msaa_samples > 1`); on single-sample GPUs the damage path no-ops and the two renders are trivially equal.
#[test]
fn damage_prime_matches_full_repaint() {
    const W: u32 = 800;
    const H: u32 = 600;
    let clear = Some(Color::from_rgb_u8(20, 20, 28));
    let scene_a = grid_scene(None);
    let scene_b = grid_scene(Some(3 * 10 + 4)); // an interior cell, well away from the edges

    let make = || {
        pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
            W,
            H,
            None,
            false,
            TextShaperConfig::default(),
            renderer_core::DebugSettings::default(),
        ))
    };

    let mut r1 = match make() {
        Ok(r) => r,
        Err(e) => {
            skip_without_gpu("damage-prime pixel test", e);
            return;
        }
    };
    // Frame A establishes `prev_commands` and the retained texture; B triggers the damage prime.
    r1.begin_frame(W, H, 1.0, 1).expect("begin_frame a");
    r1.render_frame(&scene_a, clear).expect("render a");
    r1.begin_frame(W, H, 1.0, 2).expect("begin_frame b");
    r1.render_frame(&scene_b, clear).expect("render b");
    let f1 = r1.read_rgba().expect("read_rgba f1");

    let mut r2 = make().expect("second headless renderer");
    r2.begin_frame(W, H, 1.0, 1).expect("begin_frame full");
    r2.render_frame(&scene_b, clear).expect("render full");
    let full = r2.read_rgba().expect("read_rgba full");

    assert_eq!(f1.len(), full.len(), "readbacks differ in size");
    let mut diff_px = 0usize;
    for i in (0..f1.len()).step_by(4) {
        let d = (0..3)
            .map(|k| (f1[i + k] as i32 - full[i + k] as i32).abs())
            .max()
            .unwrap_or(0);
        if d > 16 {
            diff_px += 1;
        }
    }
    let total = (W * H) as usize;
    let frac = diff_px as f64 / total as f64;
    assert!(
        frac < 0.003,
        "damage-prime output diverges from a full repaint: {diff_px}/{total} px differ by >16 ({:.3}%) — a ghosted or unrepainted cell",
        frac * 100.0
    );
}

// The panel is much bigger than the indicator's dirty rect, so an unconfined layer composite would double-apply opacity everywhere outside it — the case damage tracking must skip. A grid of small translucent cells does not reproduce it: cells outside the dirty rect are culled to empty layers.
fn translucent_panel_scene(indicator: Color) -> Vec<DrawCommand> {
    const W: f32 = 800.0;
    const H: f32 = 600.0;
    vec![
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, W, H),
            style: Arc::new(RectStyle::filled(Color::from_rgb_u8(20, 20, 28), 0.0)),
        },
        DrawCommand::Rect {
            rect: Rect::new(100.0, 80.0, 600.0, 440.0),
            style: Arc::new(RectStyle::filled(Color::rgba(0.4, 0.5, 0.7, 0.5), 20.0)),
        },
        DrawCommand::Rect {
            rect: Rect::new(360.0, 280.0, 80.0, 40.0),
            style: Arc::new(RectStyle::filled(indicator, 4.0)),
        },
    ]
}

/// Damage tracking of a frame containing a fill-layer-expanded translucent panel must match a full repaint — this exercises `confine_to_dirty`, which clips the panel's opacity composite to the dirty rect. Without confinement the composite double-applies opacity outside the dirty rect and B-after-A diverges from a full repaint of B by ~54% (measured); confined, it matches.
#[test]
fn damage_confines_translucent_layer_composite() {
    const W: u32 = 800;
    const H: u32 = 600;
    let clear = Some(Color::from_rgb_u8(20, 20, 28));
    let scene_a = translucent_panel_scene(Color::from_rgb_u8(40, 40, 50));
    let scene_b = translucent_panel_scene(Color::from_rgb_u8(240, 200, 60));

    let make = || {
        pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
            W,
            H,
            None,
            false,
            TextShaperConfig::default(),
            renderer_core::DebugSettings::default(),
        ))
    };

    let mut r1 = match make() {
        Ok(r) => r,
        Err(e) => {
            skip_without_gpu("translucent-layer damage test", e);
            return;
        }
    };
    r1.begin_frame(W, H, 1.0, 1).expect("begin a");
    r1.render_frame(&scene_a, clear).expect("render a");
    r1.begin_frame(W, H, 1.0, 2).expect("begin b");
    r1.render_frame(&scene_b, clear).expect("render b");
    let after = r1.read_rgba().expect("read after");

    let mut r2 = make().expect("second renderer");
    r2.begin_frame(W, H, 1.0, 1).expect("begin full");
    r2.render_frame(&scene_b, clear).expect("render full");
    let full = r2.read_rgba().expect("read full");

    let mut diff_px = 0usize;
    for i in (0..after.len()).step_by(4) {
        let d = (0..3)
            .map(|k| (after[i + k] as i32 - full[i + k] as i32).abs())
            .max()
            .unwrap_or(0);
        if d > 16 {
            diff_px += 1;
        }
    }
    let frac = diff_px as f64 / (W * H) as f64;
    assert!(
        frac < 0.003,
        "translucent-fill damage frame diverged from a full repaint: {diff_px} px differ ({:.3}%) — the \
         panel's opacity composite was not confined to the dirty rect (double-applied outside it)",
        frac * 100.0
    );
}

// The same shape as the translucent-panel case, but via a real `PushLayer{opacity}` rather than fill expansion.
fn opacity_layer_scene(indicator: Color) -> Vec<DrawCommand> {
    const W: f32 = 800.0;
    const H: f32 = 600.0;
    vec![
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, W, H),
            style: Arc::new(RectStyle::filled(Color::from_rgb_u8(20, 20, 28), 0.0)),
        },
        DrawCommand::PushLayer {
            opacity: 0.6,
            backdrop_blur: None,
            blend: BlendMode::Normal,
            mask: renderer_core::LayerMask::None,
        },
        DrawCommand::Rect {
            rect: Rect::new(100.0, 80.0, 600.0, 440.0),
            style: Arc::new(RectStyle::filled(Color::from_rgb_u8(120, 180, 240), 0.0)),
        },
        DrawCommand::PopLayer,
        DrawCommand::Rect {
            rect: Rect::new(360.0, 280.0, 80.0, 40.0),
            style: Arc::new(RectStyle::filled(indicator, 4.0)),
        },
    ]
}

/// Same confinement check as the fill-layer test but through an explicit `PushLayer{opacity}`: the layer spans far beyond the indicator's dirty rect, so its opacity composite must be clipped to the dirty rect to match a full repaint.
#[test]
fn damage_confines_opacity_layer() {
    const W: u32 = 800;
    const H: u32 = 600;
    let clear = Some(Color::from_rgb_u8(20, 20, 28));
    let scene_a = opacity_layer_scene(Color::from_rgb_u8(40, 40, 50));
    let scene_b = opacity_layer_scene(Color::from_rgb_u8(240, 200, 60));

    let make = || {
        pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
            W,
            H,
            None,
            false,
            TextShaperConfig::default(),
            renderer_core::DebugSettings::default(),
        ))
    };
    let mut r1 = match make() {
        Ok(r) => r,
        Err(e) => {
            skip_without_gpu("opacity-layer damage test", e);
            return;
        }
    };
    r1.begin_frame(W, H, 1.0, 1).expect("begin a");
    r1.render_frame(&scene_a, clear).expect("render a");
    r1.begin_frame(W, H, 1.0, 2).expect("begin b");
    r1.render_frame(&scene_b, clear).expect("render b");
    let after = r1.read_rgba().expect("read after");

    let mut r2 = make().expect("second renderer");
    r2.begin_frame(W, H, 1.0, 1).expect("begin full");
    r2.render_frame(&scene_b, clear).expect("render full");
    let full = r2.read_rgba().expect("read full");

    let mut diff_px = 0usize;
    for i in (0..after.len()).step_by(4) {
        let d = (0..3)
            .map(|k| (after[i + k] as i32 - full[i + k] as i32).abs())
            .max()
            .unwrap_or(0);
        if d > 16 {
            diff_px += 1;
        }
    }
    let frac = diff_px as f64 / (W * H) as f64;
    assert!(
        frac < 0.003,
        "opacity-layer damage frame diverged from a full repaint: {diff_px} px differ ({:.3}%) — the \
         layer's composite was not confined to the dirty rect",
        frac * 100.0
    );
}

// A representative dense-UI scene exercising every major primitive path, both shadow resolve kinds and a translucent backdrop-blur overlay layer.
fn dashboard_scene() -> Vec<DrawCommand> {
    const W: f32 = 1280.0;
    const H: f32 = 800.0;
    let mut cmds = Vec::new();

    cmds.push(DrawCommand::Rect {
        rect: Rect::new(0.0, 0.0, W, H),
        style: Arc::new(RectStyle::filled(Color::from_rgb_u8(24, 24, 32), 0.0)),
    });

    let card_style = Arc::new(
        RectStyle::filled(Color::from_rgb_u8(52, 58, 74), 8.0).with_shadow(Shadow::new(
            0.0,
            4.0,
            12.0,
            Color::rgba(0.0, 0.0, 0.0, 0.5),
        )),
    );
    let text_style = Arc::new(TextStyle::new(14.0, Color::WHITE));
    let cols = 8;
    let rows = 6;
    let pad = 16.0;
    let cell_w = (W - pad) / cols as f32;
    let cell_h = ((H - pad) * 0.85) / rows as f32;
    for r in 0..rows {
        for col in 0..cols {
            let x = pad + col as f32 * cell_w;
            let y = pad + r as f32 * cell_h;
            cmds.push(DrawCommand::Rect {
                rect: Rect::new(x, y, cell_w - pad, cell_h - pad),
                style: card_style.clone(),
            });
            cmds.push(DrawCommand::Text {
                spans: None,
                text: Arc::from("Widget label"),
                rect: Rect::new(x + 12.0, y + 12.0, cell_w - pad - 24.0, 20.0),
                style: text_style.clone(),
            });
        }
    }

    let heading_style = Arc::new(TextStyle {
        text_shadow: TextShadow::Cast(Shadow::new(1.0, 2.0, 4.0, Color::rgba(0.0, 0.0, 0.0, 0.7))),
        ..TextStyle::new(22.0, Color::WHITE)
    });
    cmds.push(DrawCommand::Text {
        spans: None,
        text: Arc::from("Dashboard"),
        rect: Rect::new(24.0, H - 60.0, 400.0, 30.0),
        style: heading_style,
    });

    let path_style = Arc::new(PathStyle::default().with_fill(Color::from_rgb_u8(120, 200, 255)));
    for i in 0..24 {
        let cx = 40.0 + i as f32 * 50.0;
        let path = PathData::polygon(&[
            Point::new(cx, H - 70.0),
            Point::new(cx + 22.0, H - 24.0),
            Point::new(cx - 22.0, H - 24.0),
        ]);
        cmds.push(DrawCommand::Path {
            data: Arc::new(path),
            style: path_style.clone(),
        });
    }

    let shadow_path_style = Arc::new(
        PathStyle::default()
            .with_fill(Color::from_rgb_u8(255, 180, 80))
            .with_shadow(Shadow::new(2.0, 3.0, 6.0, Color::rgba(0.0, 0.0, 0.0, 0.5))),
    );
    let star = PathData::polygon(&[
        Point::new(1180.0, 690.0),
        Point::new(1200.0, 740.0),
        Point::new(1150.0, 710.0),
        Point::new(1210.0, 710.0),
        Point::new(1160.0, 740.0),
    ]);
    cmds.push(DrawCommand::Path {
        data: Arc::new(star),
        style: shadow_path_style,
    });

    cmds.push(DrawCommand::PushLayer {
        opacity: 0.85,
        backdrop_blur: Some(BackdropBlur {
            radius: 12.0,
            area: Rect::new(320.0, 240.0, 640.0, 320.0),
        }),
        blend: BlendMode::Normal,
        mask: renderer_core::LayerMask::None,
    });
    cmds.push(DrawCommand::Rect {
        rect: Rect::new(320.0, 240.0, 640.0, 320.0),
        style: Arc::new(RectStyle::filled(Color::rgba(0.1, 0.1, 0.15, 0.6), 16.0)),
    });
    for i in 0..6 {
        cmds.push(DrawCommand::Text {
            spans: None,
            text: Arc::from("Overlay content line"),
            rect: Rect::new(360.0, 280.0 + i as f32 * 32.0, 560.0, 24.0),
            style: text_style.clone(),
        });
    }
    cmds.push(DrawCommand::PopLayer);

    cmds
}

/// Renders the dashboard scene and reads back the solid fills it is made of, each sampled well inside its shape so antialiased edges, shadows and glyphs stay out of the sample.
#[test]
fn the_dashboard_scene_paints_its_solid_fills_where_it_puts_them() {
    const WIDTH: u32 = 1280;
    const HEIGHT: u32 = 800;
    // A pixel hash would break on every Mesa update of the runner image, and drivers may round a blended channel differently, so a fill is allowed a few levels off its color and no more.
    const CHANNEL_TOLERANCE: u8 = 3;

    let mut renderer = match pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
        WIDTH,
        HEIGHT,
        None,
        false,
        TextShaperConfig::default(),
        renderer_core::DebugSettings::default(),
    )) {
        Ok(r) => r,
        Err(e) => {
            skip_without_gpu("dashboard pixel test", e);
            return;
        }
    };

    renderer
        .begin_frame(WIDTH, HEIGHT, 1.0, 1)
        .expect("begin_frame");
    renderer
        .render_frame(&dashboard_scene(), Some(Color::from_rgb_u8(18, 18, 24)))
        .expect("render_frame");

    let pixels = renderer.read_rgba().expect("read_rgba");
    assert_eq!(
        pixels.len(),
        (WIDTH * HEIGHT * 4) as usize,
        "readback must be tightly packed width*height*4"
    );

    let backdrop = [24, 24, 32];
    let card = [52, 58, 74];
    let triangle = [120, 200, 255];
    for (x, y, expected, what) in [
        (2, 2, backdrop, "the backdrop's top-left corner"),
        (1277, 797, backdrop, "the backdrop's bottom-right corner"),
        (
            640,
            710,
            backdrop,
            "the backdrop between the cards and the triangles",
        ),
        (87, 76, card, "the first card, below its label"),
        (1193, 76, card, "the last card of the first row"),
        (1193, 631, card, "the last card of the last row"),
        (640, 765, triangle, "a triangle clear of the heading"),
    ] {
        let i = ((y * WIDTH + x) * 4) as usize;
        let got = [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]];
        let [r, g, b] = expected;
        assert!(
            got.iter()
                .zip([r, g, b, 255])
                .all(|(&got, want)| got.abs_diff(want) <= CHANNEL_TOLERANCE),
            "{what} at ({x}, {y}) should be {:?}, got {got:?}",
            [r, g, b, 255]
        );
    }
}

/// A clip nested inside a layer may name pixels outside that layer's texture: the layer is sized to the bounds of what it draws, while the clip carries window coordinates. Scissors are clamped to the bound attachment, so this must stay in-bounds — clamping to the surface instead made wgpu reject the scissor as a fatal validation error the moment a scrolling page was wrapped in an opacity/transition layer.
#[test]
fn clip_below_a_layers_bounds_stays_in_the_attachment() {
    const W: u32 = 640;
    const H: u32 = 1080;

    let mut renderer = match pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
        W,
        H,
        None,
        false,
        TextShaperConfig::default(),
        renderer_core::DebugSettings::default(),
    )) {
        Ok(r) => r,
        Err(e) => {
            skip_without_gpu("layer-scissor test", e);
            return;
        }
    };

    // The layer draws only near the top, so its texture is a fraction of the 1080px surface.
    let cmds = vec![
        DrawCommand::PushLayer {
            opacity: 0.5,
            backdrop_blur: None,
            blend: BlendMode::Normal,
            mask: renderer_core::LayerMask::None,
        },
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 640.0, 192.0),
            style: Arc::new(RectStyle::filled(Color::rgb(0.2, 0.6, 0.9), 0.0)),
        },
        // This clip sits far past the layer's texture height. It emits its scissor unconditionally and the draw inside falls outside it, so the draw is culled and never grows the layer's bounds — leaving the scissor pointing well outside the layer's texture.
        DrawCommand::PushClip {
            rect: Rect::new(48.0, 1063.0, 604.0, 1.0),
            radius: Default::default(),
        },
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            style: Arc::new(RectStyle::filled(Color::rgb(0.9, 0.3, 0.3), 0.0)),
        },
        DrawCommand::PopClip,
        DrawCommand::PopLayer,
    ];

    renderer.begin_frame(W, H, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::rgb(0.05, 0.05, 0.08)))
        .expect("render_frame must not raise a wgpu scissor validation error");
    let pixels = renderer.read_rgba().expect("read_rgba");
    assert_eq!(pixels.len(), (W * H * 4) as usize);
}

/// The GPU's half of the per-side border, asserted on the same box and the same four points the rasterizer's `border_sides` test uses.
///
/// Written twice on purpose. The two backends derive their border from one shared function (`renderer_core::border_inner_shape`), but only the rasterizer *calls* it — the shader re-derives the same inner shape in WGSL, because an SDF cannot be handed a path. So the guarantee that a rule under a header lands in the same place on both is exactly a guarantee that these two tests agree, and nothing else enforces it.
#[test]
fn a_bottom_border_paints_only_the_bottom_edge_on_the_gpu() {
    let (w, h) = (40u32, 40u32);
    let Some(mut renderer) = headless(w, h) else {
        return;
    };

    let cmds = vec![DrawCommand::Rect {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        style: Arc::new(
            RectStyle::default().with_border(renderer_core::Border::per_side(
                Color::RED,
                0.0,
                0.0,
                1.0,
                0.0,
            )),
        ),
    }];

    renderer.begin_frame(w, h, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");
    let red_at = |x: u32, y: u32| pixels[((y * w + x) * 4) as usize];

    assert!(
        red_at(20, 39) > 150,
        "the bottom row carries the rule, got {}",
        red_at(20, 39)
    );
    for (x, y, edge) in [(20, 0, "top"), (39, 20, "right"), (0, 20, "left")] {
        assert!(
            red_at(x, y) < 40,
            "the {edge} edge was never asked for, got {}",
            red_at(x, y)
        );
    }
}

/// Sides keep their own thicknesses on the GPU too — the shader's inner rect is off-center when they differ, which is the part an offset of the outer SDF could not have expressed.
#[test]
fn sides_keep_their_own_thicknesses_on_the_gpu() {
    let (w, h) = (40u32, 40u32);
    let Some(mut renderer) = headless(w, h) else {
        return;
    };

    let cmds = vec![DrawCommand::Rect {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        style: Arc::new(
            RectStyle::default().with_border(renderer_core::Border::per_side(
                Color::RED,
                4.0,
                0.0,
                1.0,
                0.0,
            )),
        ),
    }];

    renderer.begin_frame(w, h, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");
    let red_at = |x: u32, y: u32| pixels[((y * w + x) * 4) as usize];

    assert!(red_at(20, 3) > 150, "the top is four rows deep");
    assert!(red_at(20, 6) < 40, "and stops well before the sixth");
    assert!(red_at(20, 39) > 150, "the bottom is its own single row");
    assert!(red_at(20, 36) < 40, "which does not reach four rows up");
}

/// The clip stack's own invariants, which the dashboard scene never touches: what a `PopClip` restores and what a nested clip intersects to.
fn clip_scene() -> Vec<DrawCommand> {
    let red = Arc::new(RectStyle::filled(Color::rgb(0.9, 0.1, 0.1), 0.0));
    let green = Arc::new(RectStyle::filled(Color::rgb(0.1, 0.9, 0.1), 0.0));
    let blue = Arc::new(RectStyle::filled(Color::rgb(0.1, 0.1, 0.9), 0.0));
    vec![
        DrawCommand::PushClip {
            rect: Rect::new(0.0, 0.0, 100.0, 200.0),
            radius: Default::default(),
        },
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 200.0, 200.0),
            style: red.clone(),
        },
        // Intersected with the outer clip, this leaves the top-left quarter.
        DrawCommand::PushClip {
            rect: Rect::new(0.0, 0.0, 200.0, 50.0),
            radius: Default::default(),
        },
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 200.0, 200.0),
            style: green.clone(),
        },
        DrawCommand::PopClip,
        // Reaches y=150, which the nested clip forbade: it can only paint once that clip is gone.
        DrawCommand::Rect {
            rect: Rect::new(0.0, 150.0, 200.0, 20.0),
            style: blue.clone(),
        },
        DrawCommand::PopClip,
        // Outside every clip, proving the stack emptied rather than leaking the last scissor.
        DrawCommand::Rect {
            rect: Rect::new(150.0, 150.0, 40.0, 40.0),
            style: red,
        },
    ]
}

#[test]
fn the_clip_stack_intersects_nests_and_unwinds() {
    const W: u32 = 200;
    const H: u32 = 200;
    let Some(mut renderer) = headless(W, H) else {
        return;
    };
    renderer.begin_frame(W, H, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&clip_scene(), Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");

    let at = |x: u32, y: u32| {
        let i = ((y * W + x) * 4) as usize;
        (pixels[i], pixels[i + 1], pixels[i + 2])
    };
    let dominant = |(r, g, b): (u8, u8, u8)| {
        if r > 128 && g < 128 && b < 128 {
            'r'
        } else if g > 128 && r < 128 && b < 128 {
            'g'
        } else if b > 128 && r < 128 && g < 128 {
            'b'
        } else {
            '.'
        }
    };

    assert_eq!(dominant(at(25, 25)), 'g', "the nested clip's intersection");
    assert_eq!(
        dominant(at(125, 25)),
        '.',
        "the outer clip cuts the nested one at x=100"
    );
    assert_eq!(
        dominant(at(25, 100)),
        'r',
        "below the nested clip, inside the outer one"
    );
    assert_eq!(
        dominant(at(25, 155)),
        'b',
        "PopClip restored the outer clip rather than the nested one"
    );
    assert_eq!(
        dominant(at(125, 155)),
        '.',
        "and the outer clip still applies to it"
    );
    assert_eq!(
        dominant(at(170, 170)),
        'r',
        "the stack emptied: a draw after the last PopClip is unclipped"
    );
}

/// A rounded clip has to cut a composite's corners, not merely scissor it to the clip's box.
///
/// A layer composites in a pass of its own, which has to bind the rounded clip in force where the layer lands, or the layer fills the square corners of the scissor that the rounded clip should have cut away.
#[test]
fn a_rounded_clip_cuts_the_corners_of_a_layer_composited_inside_it() {
    const W: u32 = 64;
    const H: u32 = 64;
    let Some(mut renderer) = headless(W, H) else {
        return;
    };

    let clip = Rect::new(8.0, 8.0, 48.0, 48.0);
    let cmds = vec![
        DrawCommand::PushClip {
            rect: clip,
            radius: renderer_core::BorderRadius::all(16.0),
        },
        DrawCommand::PushLayer {
            opacity: 1.0,
            backdrop_blur: None,
            blend: BlendMode::Normal,
            mask: renderer_core::LayerMask::None,
        },
        filled(
            clip.x,
            clip.y,
            clip.width,
            clip.height,
            Color::from_rgb_u8(240, 200, 60),
        ),
        DrawCommand::PopLayer,
        DrawCommand::PopClip,
    ];

    renderer.begin_frame(W, H, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::from_rgb_u8(20, 20, 28)))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");
    let red_at = |x: u32, y: u32| pixels[((y * W + x) * 4) as usize];

    assert!(
        red_at(32, 32) > 200,
        "the layer covers the middle of the clip, got {}",
        red_at(32, 32)
    );
    // 20 logical pixels out from the corner arc's center, whose radius is 16: outside the rounded corner, inside the scissor box.
    assert!(
        red_at(10, 10) < 80,
        "the clip's rounded corner cut the composite, got {}",
        red_at(10, 10)
    );
}

/// A frame read back as RGBA bytes, `width` pixels to a row.
struct Drawn {
    pixels: Vec<u8>,
    width: u32,
}

impl Drawn {
    fn rgb(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    fn assert_matches(&self, software: &Drawn, what: &str) {
        let frac = diverging_fraction(&self.pixels, &software.pixels);
        assert!(
            frac < 0.003,
            "{what}: the frame diverged from the software backend's over {:.3}% of the surface",
            frac * 100.0
        );
    }
}

/// `commands` drawn on the GPU, or `None` when the machine has no adapter.
fn drawn_on_the_gpu(w: u32, h: u32, commands: &[DrawCommand], clear: Color) -> Option<Drawn> {
    let mut renderer = headless(w, h)?;
    renderer.begin_frame(w, h, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(commands, Some(clear))
        .expect("render_frame");
    Some(Drawn {
        pixels: renderer.read_rgba().expect("read_rgba"),
        width: w,
    })
}

/// `commands` drawn by the software backend, the frame the GPU's is held to.
fn drawn_in_software(w: u32, h: u32, commands: &[DrawCommand], clear: Color) -> Drawn {
    let mut renderer: SoftwareRenderer<HeadlessWindow, HeadlessWindow> =
        SoftwareRenderer::new_headless(w, h, SoftwareRendererConfig::default());
    renderer.begin_frame(w, h, 1.0, 0).expect("begin_frame");
    renderer
        .render_frame(commands, Some(clear))
        .expect("render_frame");
    Drawn {
        pixels: renderer.read_rgba().expect("read_rgba").to_vec(),
        width: w,
    }
}

fn opaque_layer() -> DrawCommand {
    DrawCommand::PushLayer {
        opacity: 1.0,
        backdrop_blur: None,
        blend: BlendMode::Normal,
        mask: renderer_core::LayerMask::None,
    }
}

/// A card inside a frame with rounded corners, as a preview sits in the workshop: its own rounded clip holds a cover cropped by a clip of its own, then the body below it.
fn card_with_a_cover_in_a_rounded_frame(cover: Color, body: Color) -> Vec<DrawCommand> {
    let picture = ImageData::from_premultiplied(cover.to_rgba8().repeat(4), 2, 2)
        .expect("the pixels fill the picture");
    vec![
        DrawCommand::PushClip {
            rect: Rect::new(8.0, 8.0, 304.0, 284.0),
            radius: BorderRadius::all(12.0),
        },
        DrawCommand::PushClip {
            rect: Rect::new(41.0, 41.0, 238.0, 218.0),
            radius: BorderRadius::all(11.0),
        },
        DrawCommand::PushMatrix {
            transform: Transform::translate(40.0, 40.0),
        },
        DrawCommand::PushClip {
            rect: Rect::new(0.0, 0.0, 240.0, 100.0),
            radius: BorderRadius::default(),
        },
        DrawCommand::Image {
            data: Arc::new(picture),
            rect: Rect::new(0.0, -20.0, 240.0, 140.0),
            raster: Raster::Pixel,
            fill: ImageFill::Stretch,
        },
        DrawCommand::PopClip,
        DrawCommand::PopMatrix,
        filled(52.0, 160.0, 216.0, 20.0, body),
        DrawCommand::PopClip,
        DrawCommand::PopClip,
    ]
}

/// A rounded clip inside another draws into a texture of its own, which starts at the clip's corner while every scissor is planned in the window: unless a scissor is placed relative to that corner, the cover's crop lands off by it, and the scissor its end restores hides the rest of the card.
#[test]
fn a_clip_inside_a_nested_rounded_clip_crops_where_it_is_in_the_window() {
    const W: u32 = 320;
    const H: u32 = 300;
    let clear = Color::WHITE;
    let cmds = card_with_a_cover_in_a_rounded_frame(
        Color::from_rgb_u8(230, 120, 40),
        Color::from_rgb_u8(40, 60, 220),
    );
    let Some(gpu) = drawn_on_the_gpu(W, H, &cmds, clear) else {
        return;
    };

    assert_eq!(
        gpu.rgb(160, 90),
        [230, 120, 40],
        "the cover shows in its box"
    );
    assert_eq!(
        gpu.rgb(160, 150),
        [255, 255, 255],
        "the cover is cropped at the bottom of its box"
    );
    assert_eq!(
        gpu.rgb(160, 170),
        [40, 60, 220],
        "the body shows below the cover"
    );
    gpu.assert_matches(&drawn_in_software(W, H, &cmds, clear), "the card");
}

/// A layer's texture starts where the layer draws rather than at the window's corner, so a clip inside it, and a layer composited under that clip, crop at their own place in the window.
#[test]
fn a_clip_inside_a_layer_crops_where_it_is_in_the_window() {
    const W: u32 = 200;
    const H: u32 = 200;
    let clear = Color::BLACK;
    let fill = filled(100.0, 100.0, 80.0, 80.0, Color::from_rgb_u8(40, 60, 220));
    for (what, clipped) in [
        ("a fill", vec![fill.clone()]),
        ("a layer", vec![opaque_layer(), fill, DrawCommand::PopLayer]),
    ] {
        let cmds: Vec<DrawCommand> = [
            opaque_layer(),
            filled(100.0, 100.0, 80.0, 80.0, Color::from_rgb_u8(220, 40, 40)),
            DrawCommand::PushClip {
                rect: Rect::new(120.0, 120.0, 40.0, 40.0),
                radius: BorderRadius::default(),
            },
        ]
        .into_iter()
        .chain(clipped)
        .chain([DrawCommand::PopClip, DrawCommand::PopLayer])
        .collect();
        let Some(gpu) = drawn_on_the_gpu(W, H, &cmds, clear) else {
            return;
        };

        assert_eq!(
            gpu.rgb(140, 140),
            [40, 60, 220],
            "{what} shows inside the clip"
        );
        assert_eq!(
            gpu.rgb(110, 110),
            [220, 40, 40],
            "{what} is cropped outside the clip"
        );
        gpu.assert_matches(&drawn_in_software(W, H, &cmds, clear), what);
    }
}

/// A layer's texture is placed and sized by what the layer draws, so a rounded clip opened inside it has to mask in the window's coordinates while its draws land in the texture's, and what the layer draws after the clip closes lands there too.
#[test]
fn a_rounded_clip_inside_a_layer_rounds_its_corners_where_it_is_in_the_window() {
    const W: u32 = 400;
    const H: u32 = 300;
    let clear = Color::WHITE;
    let cmds = vec![
        opaque_layer(),
        filled(100.0, 100.0, 200.0, 150.0, Color::from_rgb_u8(220, 40, 40)),
        DrawCommand::PushClip {
            rect: Rect::new(120.0, 120.0, 160.0, 110.0),
            radius: BorderRadius::all(20.0),
        },
        filled(100.0, 100.0, 200.0, 150.0, Color::from_rgb_u8(40, 60, 220)),
        DrawCommand::PopClip,
        filled(110.0, 235.0, 50.0, 10.0, Color::from_rgb_u8(40, 200, 60)),
        DrawCommand::PopLayer,
    ];
    let Some(gpu) = drawn_on_the_gpu(W, H, &cmds, clear) else {
        return;
    };

    assert_eq!(
        gpu.rgb(200, 175),
        [40, 60, 220],
        "the clip shows what it holds"
    );
    assert_eq!(
        gpu.rgb(122, 122),
        [220, 40, 40],
        "the clip's rounded corner cuts what it holds"
    );
    assert_eq!(
        gpu.rgb(130, 240),
        [40, 200, 60],
        "the layer draws on after the clip closes"
    );
    gpu.assert_matches(&drawn_in_software(W, H, &cmds, clear), "the layer");
}

/// A layer draws in a pass of its own, and the pass its parent resumes in afterwards has to take the rounded clip back up, or what the clip holds after the layer fills the corners the clip cuts away.
#[test]
fn a_rounded_clip_keeps_its_corners_after_a_layer_inside_it() {
    const W: u32 = 300;
    const H: u32 = 300;
    let clear = Color::WHITE;
    let cmds = vec![
        DrawCommand::PushClip {
            rect: Rect::new(50.0, 50.0, 200.0, 200.0),
            radius: BorderRadius::all(40.0),
        },
        opaque_layer(),
        filled(100.0, 100.0, 20.0, 20.0, Color::from_rgb_u8(220, 40, 40)),
        DrawCommand::PopLayer,
        filled(0.0, 0.0, 300.0, 300.0, Color::from_rgb_u8(40, 60, 220)),
        DrawCommand::PopClip,
    ];
    let Some(gpu) = drawn_on_the_gpu(W, H, &cmds, clear) else {
        return;
    };

    assert_eq!(
        gpu.rgb(150, 150),
        [40, 60, 220],
        "the clip shows what it holds"
    );
    assert_eq!(
        gpu.rgb(55, 55),
        [255, 255, 255],
        "the clip's rounded corner still cuts what it holds after the layer"
    );
    gpu.assert_matches(&drawn_in_software(W, H, &cmds, clear), "the clip");
}

/// Whatever a rounded clip cuts, each primitive drawing in a pipeline of its own, is cut along a smooth edge, and nothing shows past it.
#[test]
fn a_rounded_clip_cuts_everything_along_a_smooth_edge() {
    const W: u32 = 120;
    const H: u32 = 120;
    let clear = Color::WHITE;
    let ink = Color::from_rgb_u8(40, 60, 220);
    let all = Rect::new(0.0, 0.0, W as f32, H as f32);
    let picture = ImageData::from_premultiplied(ink.to_rgba8().repeat(4), 2, 2)
        .expect("the pixels fill the picture");
    let contents = [
        ("a box", filled(0.0, 0.0, W as f32, H as f32, ink)),
        (
            "a path",
            DrawCommand::Path {
                data: Arc::new(
                    PathData::new()
                        .move_to(Point::new(0.0, 0.0))
                        .line_to(Point::new(W as f32, 0.0))
                        .line_to(Point::new(W as f32, H as f32))
                        .line_to(Point::new(0.0, H as f32))
                        .close(),
                ),
                style: Arc::new(PathStyle {
                    fill: Some(Paint::Solid(ink)),
                    ..Default::default()
                }),
            },
        ),
        (
            "a line",
            DrawCommand::Line {
                p1: Point::new(0.0, 60.0),
                p2: Point::new(W as f32, 60.0),
                style: Arc::new(Stroke::new(ink, 160.0)),
            },
        ),
        (
            "a picture",
            DrawCommand::Image {
                data: Arc::new(picture),
                rect: all,
                raster: Raster::Pixel,
                fill: ImageFill::Stretch,
            },
        ),
    ];
    for (what, content) in contents {
        let cmds = vec![
            DrawCommand::PushClip {
                rect: Rect::new(10.0, 10.0, 100.0, 100.0),
                radius: BorderRadius::all(40.0),
            },
            content,
            DrawCommand::PopClip,
        ];
        let Some(gpu) = drawn_on_the_gpu(W, H, &cmds, clear) else {
            return;
        };
        let software = drawn_in_software(W, H, &cmds, clear);
        let worst = gpu
            .pixels
            .iter()
            .zip(&software.pixels)
            .map(|(a, b)| a.abs_diff(*b))
            .max();
        assert!(
            worst < Some(48),
            "{what}: a pixel is {worst:?} levels of 255 away from the software backend's"
        );
    }
}

/// A corner sharper than a stroke's limit is cut off flat, and one within it runs to its tip, where the software backend does either.
#[test]
fn a_sharp_corner_reaches_as_far_as_the_software_backend_s() {
    const W: u32 = 200;
    const H: u32 = 80;
    let clear = Color::WHITE;
    for spread in [8.0, 16.0, 30.0, 60.0] {
        let corner = DrawCommand::Path {
            data: Arc::new(
                PathData::new()
                    .move_to(Point::new(10.0, 40.0 - spread / 2.0))
                    .line_to(Point::new(100.0, 40.0))
                    .line_to(Point::new(10.0, 40.0 + spread / 2.0)),
            ),
            style: Arc::new(
                PathStyle::default().with_stroke(Stroke::new(Color::from_rgb_u8(40, 60, 220), 8.0)),
            ),
        };
        let Some(gpu) = drawn_on_the_gpu(W, H, std::slice::from_ref(&corner), clear) else {
            return;
        };
        let software = drawn_in_software(W, H, &[corner], clear);
        let reach = |drawn: &Drawn| (0..W).rev().find(|&x| drawn.rgb(x, 40)[0] < 200);
        let (gpu, software) = (reach(&gpu), reach(&software));
        assert!(
            gpu.zip(software).is_some_and(|(a, b)| a.abs_diff(b) <= 1),
            "legs {spread} apart: {gpu:?} on the GPU and {software:?} in software"
        );
    }
}

/// `PushLayer::backdrop_blur` is a CSS blur radius and the blur pass takes a sigma, so the backdrop path has to convert between them — as the shadow path already does inside `ShadowLayout::compute`, and as the damage padding around a backdrop layer does in `renderer-core`. Painting the raw radius as a sigma spread the blur twice as far as the region repainted for it.
///
/// An empty backdrop layer over the whole surface blurs the whole framebuffer and composites it back at full opacity, so the frame becomes its own blur and a hard white/black edge turns into the blur's step response. The thresholds bracket a sigma of 12 — radius 24 converted — against the 24 a raw radius would give: a Gaussian step edge reads `0.5 * erfc(d / (sigma * sqrt(2)))` at distance `d`, which is ~94/255 four pixels in either way, and ~0/255 thirty-six pixels in at sigma 12 against ~17/255 at sigma 24.
#[test]
fn a_backdrop_blur_spreads_by_its_radius_converted_to_a_sigma() {
    const W: u32 = 160;
    const H: u32 = 64;
    const EDGE: u32 = 80;
    let Some(mut renderer) = headless(W, H) else {
        return;
    };

    let cmds = vec![
        filled(0.0, 0.0, EDGE as f32, H as f32, Color::WHITE),
        DrawCommand::PushLayer {
            opacity: 1.0,
            backdrop_blur: Some(BackdropBlur {
                radius: 24.0,
                area: Rect::new(0.0, 0.0, W as f32, H as f32),
            }),
            blend: BlendMode::Normal,
            mask: renderer_core::LayerMask::None,
        },
        DrawCommand::PopLayer,
    ];

    renderer.begin_frame(W, H, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");
    let white_at = |x: u32| pixels[((H / 2 * W) + x) as usize * 4];

    assert!(
        white_at(EDGE + 4) > 30,
        "the edge is blurred at all, got {}",
        white_at(EDGE + 4)
    );
    assert!(
        white_at(EDGE + 36) < 8,
        "and spreads by the converted sigma, not the raw radius, got {}",
        white_at(EDGE + 36)
    );
}

/// A box whose own style paints nothing draws no rect at all, so its blur covers the area it declares and no more: a white edge inside that area is blurred, and one just outside it keeps its hard step.
#[test]
fn a_backdrop_blur_covers_exactly_the_area_its_box_declares() {
    const W: u32 = 160;
    const H: u32 = 64;
    let Some(mut renderer) = headless(W, H) else {
        return;
    };

    let cmds = vec![
        filled(0.0, 0.0, 80.0, H as f32, Color::WHITE),
        filled(140.0, 0.0, 20.0, H as f32, Color::WHITE),
        DrawCommand::PushLayer {
            opacity: 1.0,
            backdrop_blur: Some(BackdropBlur {
                radius: 24.0,
                area: Rect::new(40.0, 0.0, 80.0, H as f32),
            }),
            blend: BlendMode::Normal,
            mask: renderer_core::LayerMask::None,
        },
        DrawCommand::PopLayer,
    ];

    renderer.begin_frame(W, H, 1.0, 1).expect("begin_frame");
    renderer
        .render_frame(&cmds, Some(Color::BLACK))
        .expect("render_frame");
    let pixels = renderer.read_rgba().expect("read_rgba");
    let white_at = |x: u32| pixels[((H / 2 * W) + x) as usize * 4];

    assert!(
        white_at(84) > 30,
        "the edge inside the area is blurred, got {}",
        white_at(84)
    );
    assert!(
        white_at(136) < 8,
        "the edge outside the area is not, got {}",
        white_at(136)
    );
}

fn filled(x: f32, y: f32, width: f32, height: f32, color: Color) -> DrawCommand {
    DrawCommand::Rect {
        rect: Rect::new(x, y, width, height),
        style: Arc::new(RectStyle::filled(color, 0.0)),
    }
}

fn diverging_fraction(a: &[u8], b: &[u8]) -> f64 {
    let diverging = a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(p, q)| (0..3).any(|k| (p[k] as i32 - q[k] as i32).abs() > 16))
        .count();
    diverging as f64 / (a.len() / 4) as f64
}

// `None` when the machine has no adapter.
fn after_and_from_scratch(
    first: (&[DrawCommand], Option<Color>),
    second: (&[DrawCommand], Option<Color>),
    what: &str,
) -> Option<(Vec<u8>, Vec<u8>)> {
    const W: u32 = 800;
    const H: u32 = 600;
    let make = || {
        pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
            W,
            H,
            None,
            false,
            TextShaperConfig::default(),
            renderer_core::DebugSettings::default(),
        ))
    };
    let mut incremental = match make() {
        Ok(r) => r,
        Err(e) => {
            skip_without_gpu(what, e);
            return None;
        }
    };
    incremental.begin_frame(W, H, 1.0, 1).expect("begin first");
    incremental
        .render_frame(first.0, first.1)
        .expect("render first");
    incremental.begin_frame(W, H, 1.0, 2).expect("begin second");
    incremental
        .render_frame(second.0, second.1)
        .expect("render second");
    let mut fresh = make().expect("second renderer");
    fresh.begin_frame(W, H, 1.0, 1).expect("begin fresh");
    fresh
        .render_frame(second.0, second.1)
        .expect("render fresh");
    Some((
        incremental.read_rgba().expect("read incremental"),
        fresh.read_rgba().expect("read fresh"),
    ))
}

fn scrolling_window(offset: f32, tooltip: bool) -> Vec<DrawCommand> {
    let mut commands = vec![
        filled(0.0, 0.0, 150.0, 600.0, Color::from_rgb_u8(30, 30, 40)),
        filled(150.0, 0.0, 650.0, 50.0, Color::from_rgb_u8(50, 50, 60)),
        DrawCommand::PushClip {
            rect: Rect::new(170.0, 70.0, 400.0, 400.0),
            radius: Default::default(),
        },
        DrawCommand::PushMatrix {
            transform: Transform::translate(170.0, 70.0 - offset),
        },
    ];
    for row in 0..20 {
        let shade = if row % 2 == 0 { 90 } else { 200 };
        commands.push(filled(
            0.0,
            row as f32 * 40.0,
            400.0,
            32.0,
            Color::from_rgb_u8(shade, 120, 220),
        ));
    }
    commands.extend([DrawCommand::PopMatrix, DrawCommand::PopClip]);
    if tooltip {
        commands.push(filled(
            600.0,
            100.0,
            180.0,
            120.0,
            Color::from_rgb_u8(240, 200, 60),
        ));
    }
    commands
}

/// A list scrolls while a tooltip beside it is dismissed. The prime moves only the list's pixels, so where the tooltip was is repainted like any other damage rather than left behind or shifted.
#[test]
fn a_scroll_prime_moves_only_the_pixels_inside_the_clip() {
    let clear = Some(Color::from_rgb_u8(20, 20, 28));
    let Some((incremental, fresh)) = after_and_from_scratch(
        (&scrolling_window(0.0, true), clear),
        (&scrolling_window(24.0, false), clear),
        "scroll-prime test",
    ) else {
        return;
    };
    let frac = diverging_fraction(&incremental, &fresh);
    assert!(
        frac < 0.003,
        "the scrolled frame diverged from a full repaint over {:.3}% of the surface",
        frac * 100.0
    );
}

/// A new clear color is under every pixel the previous frame left, so a small change beside it cannot confine the repaint.
#[test]
fn a_clear_color_change_repaints_the_whole_surface() {
    let card = |x: f32| {
        vec![filled(
            x,
            280.0,
            80.0,
            40.0,
            Color::from_rgb_u8(240, 200, 60),
        )]
    };
    let Some((incremental, fresh)) = after_and_from_scratch(
        (&card(360.0), Some(Color::from_rgb_u8(20, 20, 28))),
        (&card(364.0), Some(Color::from_rgb_u8(40, 90, 160))),
        "clear-color test",
    ) else {
        return;
    };
    let frac = diverging_fraction(&incremental, &fresh);
    assert!(
        frac < 0.003,
        "the frame with a new clear color diverged from a full repaint over {:.3}% of the surface",
        frac * 100.0
    );
}

fn card_clip() -> DrawCommand {
    DrawCommand::PushClip {
        rect: Rect::new(100.0, 100.0, 400.0, 200.0),
        radius: Default::default(),
    }
}

fn card_below_its_clip() -> DrawCommand {
    filled(
        100.0,
        150.0,
        400.0,
        400.0,
        Color::from_rgb_u8(240, 240, 240),
    )
}

fn indicator(color: Color) -> DrawCommand {
    filled(450.0, 400.0, 60.0, 60.0, color)
}

/// A card runs on under the clip that shows its top, as the last row of a scrolled list does, and a change past the clip falls on the part of the card it hides. The card reaches the damage, so it is drawn, but only where its clip meets the damage: nowhere, rather than over the whole clip, where it would paint over the title it carries, which lies outside the damage and is not drawn again.
#[test]
fn a_clip_beside_the_damage_draws_nothing_of_what_it_holds() {
    let clear = Some(Color::from_rgb_u8(20, 20, 28));
    let scene = |color| {
        vec![
            card_clip(),
            card_below_its_clip(),
            filled(120.0, 170.0, 300.0, 100.0, Color::from_rgb_u8(30, 60, 160)),
            DrawCommand::PopClip,
            indicator(color),
        ]
    };
    let Some((incremental, fresh)) = after_and_from_scratch(
        (&scene(Color::from_rgb_u8(40, 160, 80)), clear),
        (&scene(Color::from_rgb_u8(240, 200, 60)), clear),
        "clip-beside-damage test",
    ) else {
        return;
    };
    let frac = diverging_fraction(&incremental, &fresh);
    assert!(
        frac < 0.003,
        "the frame diverged from a full repaint over {:.3}% of the surface",
        frac * 100.0
    );
}

/// The same card inside a layer, which composites where its clip meets the damage: nowhere, rather than over the whole damage, where the part of the card the clip hides would cover what was drawn under it.
#[test]
fn a_layer_in_a_clip_beside_the_damage_composites_nothing() {
    let clear = Some(Color::from_rgb_u8(20, 20, 28));
    let scene = |color| {
        vec![
            indicator(color),
            card_clip(),
            DrawCommand::PushLayer {
                opacity: 0.9,
                backdrop_blur: None,
                blend: BlendMode::Normal,
                mask: renderer_core::LayerMask::None,
            },
            card_below_its_clip(),
            DrawCommand::PopLayer,
            DrawCommand::PopClip,
        ]
    };
    let Some((incremental, fresh)) = after_and_from_scratch(
        (&scene(Color::from_rgb_u8(40, 160, 80)), clear),
        (&scene(Color::from_rgb_u8(240, 200, 60)), clear),
        "layer-beside-damage test",
    ) else {
        return;
    };
    let frac = diverging_fraction(&incremental, &fresh);
    assert!(
        frac < 0.003,
        "the frame diverged from a full repaint over {:.3}% of the surface",
        frac * 100.0
    );
}

/// What is drawn after a layer is confined to the damage as what is drawn before it: a panel after a notice that fades, under a veil, and only the caret in the panel changes. Drawn whole again, the veil would darken what it already covers and the panel would hide the title it carries, which lies outside the damage and is not drawn again.
#[test]
fn what_follows_a_layer_stays_in_the_damage() {
    let clear = Some(Color::from_rgb_u8(20, 20, 28));
    let scene = |caret| {
        vec![
            DrawCommand::PushLayer {
                opacity: 0.5,
                backdrop_blur: None,
                blend: BlendMode::Normal,
                mask: renderer_core::LayerMask::None,
            },
            filled(500.0, 350.0, 200.0, 150.0, Color::from_rgb_u8(40, 160, 80)),
            DrawCommand::PopLayer,
            filled(0.0, 0.0, 800.0, 600.0, Color::from_rgba_u8(0, 0, 0, 128)),
            filled(250.0, 200.0, 300.0, 250.0, Color::from_rgb_u8(60, 70, 120)),
            filled(270.0, 220.0, 200.0, 40.0, Color::from_rgb_u8(230, 230, 230)),
            indicator(caret),
        ]
    };
    let Some((incremental, fresh)) = after_and_from_scratch(
        (&scene(Color::from_rgb_u8(40, 160, 80)), clear),
        (&scene(Color::from_rgb_u8(240, 200, 60)), clear),
        "after-a-layer test",
    ) else {
        return;
    };
    let frac = diverging_fraction(&incremental, &fresh);
    assert!(
        frac < 0.003,
        "the frame diverged from a full repaint over {:.3}% of the surface",
        frac * 100.0
    );
}

/// A radial gradient twice as wide as it is tall, filling the 80×40 box it is centered in.
fn wide_radial() -> Paint {
    Paint::Gradient(Gradient::elliptical(
        Transform {
            a: 40.0,
            b: 0.0,
            c: 0.0,
            d: 20.0,
            e: 40.0,
            f: 20.0,
        },
        &[
            (0.0, Color::rgb(1.0, 0.0, 0.0)),
            (1.0, Color::rgb(0.0, 0.0, 1.0)),
        ],
    ))
}

/// The rect and the path pipelines each sample the gradient in their own shader, so both are drawn.
fn wide_radial_scenes() -> [(&'static str, DrawCommand); 2] {
    let outline = PathData::new()
        .move_to(Point::new(0.0, 0.0))
        .line_to(Point::new(80.0, 0.0))
        .line_to(Point::new(80.0, 40.0))
        .line_to(Point::new(0.0, 40.0))
        .close();
    [
        (
            "rect",
            DrawCommand::Rect {
                rect: Rect::new(0.0, 0.0, 80.0, 40.0),
                style: Arc::new(RectStyle::default().with_fill(wide_radial())),
            },
        ),
        (
            "path",
            DrawCommand::Path {
                data: Arc::new(outline),
                style: Arc::new(PathStyle::default().with_fill(wide_radial())),
            },
        ),
    ]
}

// A circle would paint the two samples 15px from the center alike; the ellipse paints 30px across like 15px down.
#[test]
fn an_elliptical_radial_gradient_ramps_half_as_fast_across_as_down_on_the_gpu() {
    for (what, command) in wide_radial_scenes() {
        let Some(mut renderer) = headless(80, 40) else {
            return;
        };
        renderer.begin_frame(80, 40, 1.0, 1).expect("begin_frame");
        renderer
            .render_frame(&[command], Some(Color::BLACK))
            .expect("render_frame");
        let pixels = renderer.read_rgba().expect("read_rgba");
        let red_at = |x: u32, y: u32| i32::from(pixels[((y * 80 + x) * 4) as usize]);

        let (across, down, near_across) = (red_at(70, 20), red_at(40, 35), red_at(55, 20));
        assert!(
            (across - down).abs() <= 10,
            "{what}: 30px across ({across}) and 15px down ({down}) should sit on the same ring"
        );
        assert!(
            near_across > down + 60,
            "{what}: 15px across ({near_across}) should still be far redder than 15px down ({down})"
        );
    }
}

#[test]
fn a_radial_gradient_with_no_area_paints_its_last_stop_on_the_gpu() {
    let fill = || {
        Paint::Gradient(Gradient::radial(
            Point::new(40.0, 20.0),
            0.0,
            &[(0.0, Color::RED), (1.0, Color::BLUE)],
        ))
    };
    let outline = PathData::new()
        .move_to(Point::new(0.0, 0.0))
        .line_to(Point::new(80.0, 0.0))
        .line_to(Point::new(80.0, 40.0))
        .line_to(Point::new(0.0, 40.0))
        .close();
    let scenes = [
        (
            "rect",
            DrawCommand::Rect {
                rect: Rect::new(0.0, 0.0, 80.0, 40.0),
                style: Arc::new(RectStyle::default().with_fill(fill())),
            },
        ),
        (
            "path",
            DrawCommand::Path {
                data: Arc::new(outline),
                style: Arc::new(PathStyle::default().with_fill(fill())),
            },
        ),
    ];
    for (what, command) in scenes {
        let Some(mut renderer) = headless(80, 40) else {
            return;
        };
        renderer.begin_frame(80, 40, 1.0, 1).expect("begin_frame");
        renderer
            .render_frame(&[command], Some(Color::BLACK))
            .expect("render_frame");
        let pixels = renderer.read_rgba().expect("read_rgba");
        for (x, y) in [(10usize, 10usize), (40, 20), (75, 35)] {
            let px = &pixels[(y * 80 + x) * 4..][..4];
            assert!(
                px[0] <= 2 && px[1] <= 2 && px[2] >= 253 && px[3] == 255,
                "{what}: pixel ({x}, {y}) is {px:?}, expected the last stop"
            );
        }
    }
}

#[test]
fn a_linear_gradient_with_no_length_paints_its_last_stop_on_the_gpu() {
    let point = Point::new(40.0, 20.0);
    let fill = || {
        Paint::Gradient(Gradient::linear(
            point,
            point,
            &[(0.0, Color::RED), (1.0, Color::BLUE)],
        ))
    };
    let outline = PathData::new()
        .move_to(Point::new(0.0, 0.0))
        .line_to(Point::new(80.0, 0.0))
        .line_to(Point::new(80.0, 40.0))
        .line_to(Point::new(0.0, 40.0))
        .close();
    let scenes = [
        (
            "rect",
            DrawCommand::Rect {
                rect: Rect::new(0.0, 0.0, 80.0, 40.0),
                style: Arc::new(RectStyle::default().with_fill(fill())),
            },
        ),
        (
            "path",
            DrawCommand::Path {
                data: Arc::new(outline),
                style: Arc::new(PathStyle::default().with_fill(fill())),
            },
        ),
    ];
    for (what, command) in scenes {
        let Some(mut renderer) = headless(80, 40) else {
            return;
        };
        renderer.begin_frame(80, 40, 1.0, 1).expect("begin_frame");
        renderer
            .render_frame(&[command], Some(Color::BLACK))
            .expect("render_frame");
        let pixels = renderer.read_rgba().expect("read_rgba");
        for (x, y) in [(10usize, 10usize), (40, 20), (75, 35)] {
            let px = &pixels[(y * 80 + x) * 4..][..4];
            assert!(
                px[0] <= 2 && px[1] <= 2 && px[2] >= 253 && px[3] == 255,
                "{what}: pixel ({x}, {y}) is {px:?}, expected the last stop"
            );
        }
    }
}

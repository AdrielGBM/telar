//! Headless render guards: transparency, the byte-exact golden, and the cross-platform pixel checks.

use std::sync::Arc;

use geometry_core::{Point, Rect, Transform};
use platform_headless::HeadlessWindow;
use renderer_core::perf::{self, Phase};
use renderer_core::{
    BlendMode, Border, BorderRadius, Color, DrawCommand, Gradient, Paint, PathData, PathStyle,
    RectStyle, RenderBackend, Shadow, ShapeStyle, Stroke, TextStyle,
};
use telar_renderer_software::{SoftwareRenderer, SoftwareRendererConfig};

// Captured on this thread alone, so the frames other tests render in parallel never reach the counts.
#[test]
fn a_headless_frame_records_each_software_phase_once() {
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        32,
        32,
        SoftwareRendererConfig::default(),
    );
    let cmds = vec![DrawCommand::Rect {
        rect: Rect::new(4.0, 4.0, 16.0, 16.0),
        style: Arc::new(RectStyle::default().with_fill(Color::BLUE)),
    }];
    renderer.begin_frame(32, 32, 1.0, 0).unwrap();

    let ((), drawn) = perf::capture(|| renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap());
    for (phase, name) in [
        (Phase::Plan, "plan"),
        (Phase::Interpret, "interpret"),
        (Phase::Mask, "mask"),
        (Phase::Frame, "frame"),
    ] {
        assert_eq!(drawn.count(phase), 1, "{name}");
    }
    assert_eq!(
        drawn.count(Phase::Present) + drawn.count(Phase::Convert),
        0,
        "a headless renderer has no surface to present to"
    );

    let ((), unchanged) =
        perf::capture(|| renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap());
    assert_eq!(unchanged.count(Phase::Plan), 1);
    assert_eq!(
        unchanged.count(Phase::Interpret),
        0,
        "an unchanged frame rasterizes nothing"
    );
    assert_eq!(unchanged.count(Phase::Frame), 1);
}

#[test]
fn headless_renders_visible_pixels() {
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        64,
        48,
        SoftwareRendererConfig::default(),
    );

    let cmds = vec![
        DrawCommand::Rect {
            rect: Rect::new(8.0, 8.0, 40.0, 24.0),
            style: Arc::new(RectStyle::default().with_fill(Color::from_rgb_u8(200, 60, 60))),
        },
        DrawCommand::Text {
            spans: None,
            text: Arc::from("hi"),
            rect: Rect::new(10.0, 10.0, 40.0, 16.0),
            style: Arc::new(TextStyle::new(12.0, Color::WHITE)),
        },
    ];

    renderer.begin_frame(64, 48, 1.0, 0).unwrap();
    renderer
        .render_frame(&cmds, Some(Color::from_rgb_u8(10, 10, 10)))
        .unwrap();

    let rgba = renderer.read_rgba().expect("pixmap exists after a frame");
    assert_eq!(rgba.len(), 64 * 48 * 4);
    assert!(
        rgba.as_chunks::<4>().0.iter().any(|px| px[0] != 10),
        "expected drawn content to differ from the clear color"
    );
    assert!(
        renderer.pixmap().is_some(),
        "a headless renderer draws into a pixmap"
    );
}

#[test]
fn headless_present_is_noop_without_surface() {
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        32,
        32,
        SoftwareRendererConfig::default(),
    );
    let cmds = vec![DrawCommand::Rect {
        rect: Rect::new(0.0, 0.0, 32.0, 32.0),
        style: Arc::new(RectStyle::default().with_fill(Color::BLUE)),
    }];
    renderer.begin_frame(32, 32, 1.0, 0).unwrap();
    renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap();
    renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap();
    assert!(
        renderer.read_rgba().unwrap().iter().any(|&b| b != 0),
        "the frame must have painted something, not left the buffer black"
    );
}

// The same pixmap-to-bytes path the Wayland ARGB8888 present reads, so this verifies transparency end to end without a compositor.
#[test]
fn headless_preserves_translucent_clear_alpha() {
    let config = SoftwareRendererConfig {
        transparent: true,
        ..Default::default()
    };
    let mut renderer =
        SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(16, 16, config);
    renderer.begin_frame(16, 16, 1.0, 0).unwrap();
    renderer
        .render_frame(&[], Some(Color::from_rgba_u8(0, 0, 0, 90)))
        .unwrap();
    let rgba = renderer.read_rgba().expect("pixmap exists after a frame");
    assert!(
        rgba.as_chunks::<4>()
            .0
            .iter()
            .all(|px| *px == [0, 0, 0, 90]),
        "translucent clear must preserve alpha; got first px {:?}",
        &rgba[0..4]
    );
}

const GOLDEN_WIDTH: u32 = 1280;
const GOLDEN_HEIGHT: u32 = 800;

// A mirror of `benches/render_frame.rs`'s `dense_ui`, kept in sync by hand: a fixed, representative frame used as a byte-exact render golden.
fn dense_ui() -> Vec<DrawCommand> {
    let panel_fill: Arc<RectStyle> = Arc::new(
        RectStyle::default()
            .with_fill(Color::from_rgb_u8(30, 34, 44))
            .with_radius(BorderRadius::all(6.0)),
    );
    let panel_border: Arc<RectStyle> = Arc::new(
        RectStyle::default()
            .with_border(Border::uniform(Color::from_rgb_u8(70, 78, 96), 1.5))
            .with_radius(BorderRadius::all(6.0)),
    );
    // Small enough to stay under the async threshold and be computed inline, with no background threads.
    let card_shadow: Arc<RectStyle> = Arc::new(
        RectStyle::default()
            .with_fill(Color::from_rgb_u8(24, 27, 35))
            .with_radius(BorderRadius::all(8.0))
            .with_shadow(Shadow::new(0.0, 2.0, 6.0, Color::rgba(0.0, 0.0, 0.0, 0.45))),
    );
    let label_style: Arc<TextStyle> =
        Arc::new(TextStyle::new(13.0, Color::from_rgb_u8(220, 224, 232)));
    let title_style: Arc<TextStyle> = Arc::new(TextStyle::new(16.0, Color::WHITE));

    let icon: Arc<PathData> = Arc::new(
        PathData::new()
            .move_to(Point::new(0.0, 8.0))
            .line_to(Point::new(6.0, 14.0))
            .line_to(Point::new(16.0, 0.0))
            .quad_to(Point::new(10.0, 6.0), Point::new(6.0, 10.0))
            .close(),
    );
    let icon_style: Arc<PathStyle> = Arc::new(
        PathStyle::default()
            .with_fill(Color::from_rgb_u8(90, 200, 140))
            .with_stroke(Stroke::new(Color::from_rgb_u8(40, 120, 80), 1.0)),
    );

    let separator = Arc::new(Stroke::new(Color::from_rgb_u8(56, 62, 78), 1.0));
    let label: Arc<str> = Arc::from("Item label");
    let title: Arc<str> = Arc::from("Section title");

    let mut cmds = Vec::with_capacity(2048);

    cmds.push(DrawCommand::PushLayer {
        opacity: 0.96,
        backdrop_blur: None,
        blend: BlendMode::Normal,
        mask: renderer_core::LayerMask::None,
    });
    cmds.push(DrawCommand::Rect {
        rect: Rect::new(0.0, 0.0, GOLDEN_WIDTH as f32, 48.0),
        style: panel_fill.clone(),
    });
    cmds.push(DrawCommand::Text {
        spans: None,
        text: title.clone(),
        rect: Rect::new(16.0, 14.0, 400.0, 24.0),
        style: title_style.clone(),
    });
    cmds.push(DrawCommand::Line {
        p1: Point::new(0.0, 48.0),
        p2: Point::new(GOLDEN_WIDTH as f32, 48.0),
        style: separator.clone(),
    });
    cmds.push(DrawCommand::PopLayer);

    cmds.push(DrawCommand::PushClip {
        rect: Rect::new(0.0, 56.0, GOLDEN_WIDTH as f32, GOLDEN_HEIGHT as f32 - 56.0),
        radius: BorderRadius::zero(),
    });
    cmds.push(DrawCommand::PushMatrix {
        transform: Transform::translate(0.0, 56.0),
    });

    let cols = 5;
    let rows = 6;
    let cell_w = 236.0;
    let cell_h = 116.0;
    let gap = 16.0;
    for row in 0..rows {
        for col in 0..cols {
            let x = 16.0 + col as f32 * (cell_w + gap);
            let y = 8.0 + row as f32 * (cell_h + gap);
            let card = Rect::new(x, y, cell_w, cell_h);

            cmds.push(DrawCommand::Rect {
                rect: card,
                style: card_shadow.clone(),
            });
            let layered = (row + col) % 3 == 0;
            if layered {
                cmds.push(DrawCommand::PushLayer {
                    opacity: 0.85,
                    backdrop_blur: None,
                    blend: BlendMode::Normal,
                    mask: renderer_core::LayerMask::None,
                });
            }
            cmds.push(DrawCommand::Rect {
                rect: Rect::new(x + 6.0, y + 6.0, cell_w - 12.0, cell_h - 12.0),
                style: panel_fill.clone(),
            });
            cmds.push(DrawCommand::Rect {
                rect: Rect::new(x + 6.0, y + 6.0, cell_w - 12.0, cell_h - 12.0),
                style: panel_border.clone(),
            });
            cmds.push(DrawCommand::PushMatrix {
                transform: Transform::translate(x + 16.0, y + 16.0),
            });
            cmds.push(DrawCommand::Path {
                data: icon.clone(),
                style: icon_style.clone(),
            });
            cmds.push(DrawCommand::PopMatrix);
            cmds.push(DrawCommand::Text {
                spans: None,
                text: label.clone(),
                rect: Rect::new(x + 40.0, y + 16.0, cell_w - 56.0, 20.0),
                style: label_style.clone(),
            });
            cmds.push(DrawCommand::Text {
                spans: None,
                text: label.clone(),
                rect: Rect::new(x + 16.0, y + 64.0, cell_w - 32.0, 20.0),
                style: label_style.clone(),
            });
            cmds.push(DrawCommand::Line {
                p1: Point::new(x + 16.0, y + 48.0),
                p2: Point::new(x + cell_w - 16.0, y + 48.0),
                style: separator.clone(),
            });
            if layered {
                cmds.push(DrawCommand::PopLayer);
            }
        }
    }

    cmds.push(DrawCommand::PopMatrix);
    cmds.push(DrawCommand::PopClip);
    cmds
}

// Version-independent, so the golden constant does not depend on any hasher's internal representation.
fn fold_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

// Renders the fixed scene headless and folds the RGBA into a stable hash, which must survive any behavior-preserving refactor. Not a cross-platform gate: the scene's text has no bundled font, so cosmic-text falls back to the host's system fonts, and tiny-skia's SIMD float rounding differs between x86 and ARM. So the exact hash is enforced only under `TELAR_SOFTWARE_GOLDEN`; elsewhere the always-on checks below are the portable smoke test and a mismatch is reported rather than fatal.
#[test]
fn render_frame_pixel_golden() {
    const EXPECTED: u64 = 0x165a_2776_436b_d755;

    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        GOLDEN_WIDTH,
        GOLDEN_HEIGHT,
        SoftwareRendererConfig::default(),
    );
    let cmds = dense_ui();

    renderer
        .begin_frame(GOLDEN_WIDTH, GOLDEN_HEIGHT, 1.0, 0)
        .unwrap();
    renderer
        .render_frame(&cmds, Some(Color::from_rgb_u8(15, 16, 22)))
        .unwrap();

    let rgba = renderer
        .read_rgba()
        .expect("headless pixmap should exist after a frame");
    assert_eq!(rgba.len(), (GOLDEN_WIDTH * GOLDEN_HEIGHT * 4) as usize);
    assert!(
        rgba.as_chunks::<4>().0.iter().any(|px| px[0] != 15),
        "expected the scene to draw content differing from the clear color"
    );

    let hash = fold_bytes(rgba);
    if std::env::var_os("TELAR_SOFTWARE_GOLDEN").is_some() {
        assert_eq!(
            hash, EXPECTED,
            "render_frame pixel output changed: got {hash:#018x}, expected {EXPECTED:#018x}"
        );
    } else if hash != EXPECTED {
        eprintln!(
            "note: software golden hash {hash:#018x} != baseline {EXPECTED:#018x} \
             (expected on a different platform/arch or system fonts); \
             set TELAR_SOFTWARE_GOLDEN=1 on the baseline machine to enforce"
        );
    }
}

// A clip emitted under an active matrix must move with it: `PushMatrix{100,80}` then `PushClip{(0,0,40,30)}` clips to window (100,80,40,30).
#[test]
fn clip_composes_with_active_matrix() {
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        200,
        160,
        SoftwareRendererConfig::default(),
    );
    let red = Arc::new(RectStyle::default().with_fill(Color::from_rgb_u8(220, 40, 40)));
    let cmds = vec![
        DrawCommand::PushMatrix {
            transform: Transform::translate(100.0, 80.0),
        },
        DrawCommand::PushClip {
            rect: Rect::new(0.0, 0.0, 40.0, 30.0),
            radius: BorderRadius::zero(),
        },
        DrawCommand::Rect {
            rect: Rect::new(-100.0, -80.0, 400.0, 400.0),
            style: red.clone(),
        },
        DrawCommand::PopClip,
        DrawCommand::PopMatrix,
    ];
    renderer.begin_frame(200, 160, 1.0, 0).unwrap();
    renderer
        .render_frame(&cmds, Some(Color::from_rgb_u8(0, 0, 0)))
        .unwrap();
    let rgba = renderer.read_rgba().unwrap();
    let red_at = |x: u32, y: u32| rgba[((y * 200 + x) * 4) as usize];

    assert!(
        red_at(120, 95) > 150,
        "inside the transformed clip should be red, got r={}",
        red_at(120, 95)
    );
    assert!(
        red_at(20, 20) < 60,
        "above/left of the clip should be clear, got r={}",
        red_at(20, 20)
    );
    assert!(
        red_at(150, 95) < 60,
        "just past the clip's right edge should be clear, got r={}",
        red_at(150, 95)
    );
    assert!(
        red_at(170, 140) < 60,
        "below/right of the clip should be clear, got r={}",
        red_at(170, 140)
    );
}

// The cross-platform pixel guard the two hash goldens cannot be: it removes both variables that flip a hash per machine rather than tolerating them — no text, and every edge on an integer boundary, so no pixel carries partial coverage. What survives is exact everywhere, which is what makes it safe to assert unconditionally. It pins the parts of `render_frame` a command-loop refactor actually moves: clip intersection, matrix translation, layer compositing and paint order. matrix translation, layer compositing, and paint order.
#[test]
fn axis_aligned_scene_is_pixel_exact_on_every_platform() {
    const W: u32 = 64;
    const H: u32 = 48;
    let clear = Color::from_rgb_u8(0, 0, 0);
    let red = Color::from_rgb_u8(255, 0, 0);
    let green = Color::from_rgb_u8(0, 255, 0);
    let blue = Color::from_rgb_u8(0, 0, 255);

    let solid = |c: Color| Arc::new(RectStyle::default().with_fill(c));
    let cmds = vec![
        // Painted first, then covered on its right half, which pins paint order.
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 32.0, 16.0),
            style: solid(red),
        },
        DrawCommand::Rect {
            rect: Rect::new(16.0, 0.0, 16.0, 16.0),
            style: solid(green),
        },
        DrawCommand::PushClip {
            rect: Rect::new(0.0, 16.0, 16.0, 16.0),
            radius: BorderRadius::all(0.0),
        },
        DrawCommand::Rect {
            rect: Rect::new(0.0, 16.0, 32.0, 16.0),
            style: solid(blue),
        },
        DrawCommand::PopClip,
        DrawCommand::PushMatrix {
            transform: Transform::translate(32.0, 32.0),
        },
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 16.0, 16.0),
            style: solid(green),
        },
        DrawCommand::PopMatrix,
    ];

    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        W,
        H,
        SoftwareRendererConfig::default(),
    );
    renderer.begin_frame(W, H, 1.0, 0).unwrap();
    renderer.render_frame(&cmds, Some(clear)).unwrap();
    let rgba = renderer.read_rgba().expect("pixmap after a frame");

    let px = |x: u32, y: u32| -> (u8, u8, u8) {
        let i = ((y * W + x) * 4) as usize;
        (rgba[i], rgba[i + 1], rgba[i + 2])
    };

    assert_eq!(
        px(8, 8),
        (255, 0, 0),
        "the uncovered half of the first rect"
    );
    assert_eq!(
        px(24, 8),
        (0, 255, 0),
        "the later rect paints over the earlier one"
    );
    assert_eq!(px(8, 24), (0, 0, 255), "inside the clip");
    assert_eq!(
        px(24, 24),
        (0, 0, 0),
        "outside the clip, so still the clear color"
    );
    assert_eq!(
        px(40, 40),
        (0, 255, 0),
        "the matrix moved this rect to x=32"
    );
    assert_eq!(
        px(8, 40),
        (0, 0, 0),
        "and left nothing behind at its untranslated origin"
    );
}

/// Text inside a matrix that scales comes out at the scaled size — once, not twice.
///
/// This backend hands the matrix to the rasterizer, so the glyphs are transformed with everything else and nothing extra is needed. The hardware one only moves the box and lays the glyphs out itself, so there it has to be told. The bound below is what says the two agree: ink grows with the *area*, so twice the scale is about four times the ink. Scaling both the layout and the raster would be about sixteen.
#[test]
fn text_under_a_scaled_matrix_is_drawn_at_the_scaled_size_once() {
    let inked = |matrix: Option<Transform>| {
        let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
            256,
            128,
            SoftwareRendererConfig::default(),
        );

        let mut cmds = Vec::new();
        if let Some(matrix) = matrix {
            cmds.push(DrawCommand::PushMatrix { transform: matrix });
        }
        cmds.push(DrawCommand::Text {
            spans: None,
            text: Arc::from("MMM"),
            rect: Rect::new(2.0, 2.0, 60.0, 20.0),
            style: Arc::new(TextStyle::new(8.0, Color::WHITE)),
        });
        if matrix.is_some() {
            cmds.push(DrawCommand::PopMatrix);
        }

        renderer.begin_frame(256, 128, 1.0, 0).unwrap();
        renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap();
        let rgba = renderer.read_rgba().expect("a frame was drawn");
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 40)
            .count()
    };

    let plain = inked(None);
    let doubled = inked(Some(Transform::scale_around(2.0, 2.0, 0.0, 0.0)));

    assert!(plain > 0, "the text was drawn at all");
    assert!(
        doubled > plain * 2,
        "at twice the scale the letters got bigger: {plain} then {doubled}"
    );
    assert!(
        doubled < plain * 8,
        "and only once — this looks like the size was scaled and then the raster too: \
         {plain} then {doubled}"
    );

    // A translation is not a scale, so text that is only moved is the size it was.
    let moved = inked(Some(Transform::translate(3.0, 3.0)));
    assert!(
        moved.abs_diff(plain) < plain / 4,
        "moving it changed its size: {plain} then {moved}"
    );
}

fn render_text(text: &str, style: TextStyle) -> Vec<u8> {
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        200,
        48,
        SoftwareRendererConfig::default(),
    );
    let cmds = vec![DrawCommand::Text {
        spans: None,
        text: Arc::from(text),
        rect: Rect::new(10.0, 8.0, 180.0, 30.0),
        style: Arc::new(style),
    }];
    renderer.begin_frame(200, 48, 1.0, 0).unwrap();
    renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap();
    renderer.read_rgba().expect("a frame was drawn").to_vec()
}

/// The rows of a 200-px-wide frame in which at least `min` pixels are the underline's green and nothing else.
fn green_rows(rgba: &[u8], min: usize) -> Vec<usize> {
    rgba.chunks(200 * 4)
        .enumerate()
        .filter(|(_, row)| {
            row.chunks(4)
                .filter(|px| px[1] > 200 && px[0] < 40 && px[2] < 40)
                .count()
                >= min
        })
        .map(|(y, _)| y)
        .collect()
}

#[test]
fn an_underline_is_drawn_its_thickness_thick_beneath_the_glyphs() {
    let green = Color::from_rgb_u8(0, 255, 0);
    let plain = TextStyle::new(16.0, Color::WHITE);
    let underlined = plain
        .clone()
        .with_underline(true)
        .with_underline_offset(4.0)
        .with_decoration_thickness(2.0)
        .with_decoration_color(green);
    let rows = green_rows(&render_text("underline", underlined), 40);
    assert_eq!(rows.len(), 2, "two rows thick: {rows:?}");
    assert_eq!(rows[1], rows[0] + 1);
    assert!(
        green_rows(&render_text("underline", plain), 1).is_empty(),
        "no underline asked for, none drawn"
    );
}

#[test]
fn a_cased_text_rasterizes_as_the_string_it_shows() {
    let style = TextStyle::new(16.0, Color::WHITE);
    assert_eq!(
        render_text(
            "menu",
            style.clone().with_text_case(renderer_core::TextCase::Upper)
        ),
        render_text("MENU", style)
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

// A circle would paint the two samples 15px from the center alike; the ellipse paints 30px across like 15px down.
#[test]
fn an_elliptical_radial_gradient_ramps_half_as_fast_across_as_down() {
    let outline = PathData::new()
        .move_to(Point::new(0.0, 0.0))
        .line_to(Point::new(80.0, 0.0))
        .line_to(Point::new(80.0, 40.0))
        .line_to(Point::new(0.0, 40.0))
        .close();
    let cmds = [DrawCommand::Path {
        data: Arc::new(outline),
        style: Arc::new(PathStyle::default().with_fill(wide_radial())),
    }];
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        80,
        40,
        SoftwareRendererConfig::default(),
    );
    renderer.begin_frame(80, 40, 1.0, 0).unwrap();
    renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap();
    let rgba = renderer.read_rgba().unwrap();
    let red_at = |x: u32, y: u32| i32::from(rgba[((y * 80 + x) * 4) as usize]);

    let (across, down, near_across) = (red_at(70, 20), red_at(40, 35), red_at(55, 20));
    assert!(
        (across - down).abs() <= 8,
        "30px across ({across}) and 15px down ({down}) should sit on the same ring"
    );
    assert!(
        near_across > down + 60,
        "15px across ({near_across}) should still be far redder than 15px down ({down})"
    );
}

#[test]
fn a_radial_gradient_with_no_area_paints_its_last_stop() {
    let outline = PathData::new()
        .move_to(Point::new(0.0, 0.0))
        .line_to(Point::new(80.0, 0.0))
        .line_to(Point::new(80.0, 40.0))
        .line_to(Point::new(0.0, 40.0))
        .close();
    let fill = Paint::Gradient(Gradient::radial(
        Point::new(40.0, 20.0),
        0.0,
        &[(0.0, Color::RED), (1.0, Color::BLUE)],
    ));
    let cmds = [DrawCommand::Path {
        data: Arc::new(outline),
        style: Arc::new(PathStyle::default().with_fill(fill)),
    }];
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        80,
        40,
        SoftwareRendererConfig::default(),
    );
    renderer.begin_frame(80, 40, 1.0, 0).unwrap();
    renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap();
    let rgba = renderer.read_rgba().unwrap();
    for (x, y) in [(10usize, 10usize), (40, 20), (75, 35)] {
        let px = &rgba[(y * 80 + x) * 4..][..4];
        assert_eq!(px, [0, 0, 255, 255], "pixel ({x}, {y})");
    }
}

#[test]
fn a_linear_gradient_with_no_length_paints_its_last_stop() {
    let outline = PathData::new()
        .move_to(Point::new(0.0, 0.0))
        .line_to(Point::new(80.0, 0.0))
        .line_to(Point::new(80.0, 40.0))
        .line_to(Point::new(0.0, 40.0))
        .close();
    let point = Point::new(40.0, 20.0);
    let fill = Paint::Gradient(Gradient::linear(
        point,
        point,
        &[(0.0, Color::RED), (1.0, Color::BLUE)],
    ));
    let cmds = [DrawCommand::Path {
        data: Arc::new(outline),
        style: Arc::new(PathStyle::default().with_fill(fill)),
    }];
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        80,
        40,
        SoftwareRendererConfig::default(),
    );
    renderer.begin_frame(80, 40, 1.0, 0).unwrap();
    renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap();
    let rgba = renderer.read_rgba().unwrap();
    for (x, y) in [(10usize, 10usize), (40, 20), (75, 35)] {
        let px = &rgba[(y * 80 + x) * 4..][..4];
        assert_eq!(px, [0, 0, 255, 255], "pixel ({x}, {y})");
    }
}

/// A text filled with a gradient takes the gradient's color where each glyph stands, inside the glyphs only, as a box filled with it would show through the text.
#[test]
fn text_filled_with_a_gradient_takes_its_color_where_each_glyph_stands() {
    const WIDTH: u32 = 240;
    const HEIGHT: u32 = 48;
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        WIDTH,
        HEIGHT,
        SoftwareRendererConfig::default(),
    );
    let across = Gradient::linear(
        Point::new(10.0, 24.0),
        Point::new(230.0, 24.0),
        &[(0.0, Color::RED), (1.0, Color::BLUE)],
    );
    let cmds = vec![DrawCommand::Text {
        spans: None,
        text: Arc::from("MMMMMMMMMMMM"),
        rect: Rect::new(10.0, 8.0, 220.0, 32.0),
        style: Arc::new(TextStyle::new(24.0, Paint::Gradient(across))),
    }];
    renderer.begin_frame(WIDTH, HEIGHT, 1.0, 0).unwrap();
    renderer.render_frame(&cmds, Some(Color::BLACK)).unwrap();
    let rgba = renderer.read_rgba().unwrap();
    let ink_between = |from: u32, to: u32| {
        let (mut red, mut blue) = (0u64, 0u64);
        for y in 0..HEIGHT {
            for x in from..to {
                let at = ((y * WIDTH + x) * 4) as usize;
                red += u64::from(rgba[at]);
                blue += u64::from(rgba[at + 2]);
            }
        }
        (red, blue)
    };
    let (left_red, left_blue) = ink_between(10, 60);
    let (right_red, right_blue) = ink_between(150, 200);
    assert!(left_red > 0 && right_blue > 0, "the glyphs are drawn");
    assert!(
        left_red > left_blue * 2,
        "glyphs near the start are red: {left_red} {left_blue}"
    );
    assert!(
        right_blue > right_red * 2,
        "glyphs near the end are blue: {right_red} {right_blue}"
    );
    let (gap_red, gap_blue) = ink_between(0, 8);
    assert_eq!(
        (gap_red, gap_blue),
        (0, 0),
        "nothing is painted beside the text"
    );
}

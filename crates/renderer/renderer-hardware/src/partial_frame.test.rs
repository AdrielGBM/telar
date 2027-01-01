//! What a frame drawn over the one before it owes each kind of drawing, one case at a time: the law over generated frames says that it holds, these say why it once did not.

use std::sync::Arc;

use geometry_core::{Point, Rect, Transform};
use platform_headless::HeadlessWindow;
use renderer_core::{
    BackdropBlur, BlendMode, BorderRadius, Color, DebugSettings, DrawCommand, LayerMask, PathData,
    PathStyle, RectStyle, RenderBackend, Shadow, ShapeStyle, Stroke, TextShadow, TextStyle,
};
use renderer_software::{SoftwareRenderer, SoftwareRendererConfig};
use renderer_text::TextShaperConfig;
use telar_renderer_hardware::HardwareRenderer;
use telar_renderer_hardware::testing::skip_without_gpu;
use test_frames::{SURFACE, differing};

type Frame = Vec<DrawCommand>;

const INK: Color = Color::BLACK;

/// What is shown after each of `frames`, drawn one over another with `scale` pixels to a unit, or `None` on a machine with no adapter.
fn shown_after_each(scale: f32, frames: &[&Frame]) -> Option<Vec<Vec<u8>>> {
    let (width, height) = SURFACE;
    let opened = pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
        width,
        height,
        None,
        false,
        TextShaperConfig::default(),
        DebugSettings::default(),
    ));
    let mut renderer = match opened {
        Ok(renderer) => renderer,
        Err(error) => {
            skip_without_gpu("partial frame test", error);
            return None;
        }
    };
    let shown = (1..).zip(frames).map(|(generation, frame)| {
        renderer
            .begin_frame(width, height, scale, generation)
            .expect("begin");
        renderer
            .render_frame(frame, Some(Color::WHITE))
            .expect("render");
        renderer.read_rgba().expect("read")
    });
    Some(shown.collect())
}

fn shown(scale: f32, frame: &Frame) -> Option<Vec<u8>> {
    shown_after_each(scale, &[frame])?.pop()
}

fn shown_in_software(frame: &Frame) -> Vec<u8> {
    let (width, height) = SURFACE;
    let config = SoftwareRendererConfig {
        synchronous_shadows: true,
        ..SoftwareRendererConfig::default()
    };
    let mut renderer: SoftwareRenderer<HeadlessWindow, HeadlessWindow> =
        SoftwareRenderer::new_headless(width, height, config);
    renderer.begin_frame(width, height, 1.0, 1).expect("begin");
    renderer
        .render_frame(frame, Some(Color::WHITE))
        .expect("render");
    renderer.read_rgba().expect("read").to_vec()
}

#[track_caller]
fn assert_shows_the_same(scale: f32, before: &Frame, after: &Frame) {
    let (Some(over), Some(fresh)) = (
        shown_after_each(scale, &[before, after]),
        shown(scale, after),
    ) else {
        return;
    };
    let stale = differing(&over[1], &fresh);
    assert!(stale.is_empty(), "{} stale: {:?}", stale.len(), stale[0]);
}

/// The columns and rows darkened in a picture, as left, top, right and bottom.
fn inked(picture: &[u8]) -> Option<[u32; 4]> {
    let blank = Color::WHITE.to_rgba8().repeat(picture.len() / 4);
    differing(picture, &blank)
        .into_iter()
        .map(|(x, y)| [x, y, x, y])
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}

#[track_caller]
fn assert_reaches_as_far_as_in_software(frame: &Frame) {
    let Some(shown) = shown(1.0, frame) else {
        return;
    };
    let (gpu, software) = (inked(&shown), inked(&shown_in_software(frame)));
    let near = |(a, b): ([u32; 4], [u32; 4])| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
    assert!(
        gpu.zip(software).is_some_and(near),
        "{gpu:?} on the GPU and {software:?} in software"
    );
}

fn filled(rect: Rect, color: Color) -> DrawCommand {
    DrawCommand::Rect {
        rect,
        style: Arc::new(RectStyle::filled(color, 0.0)),
    }
}

fn text(words: &str, rect: Rect, style: TextStyle) -> DrawCommand {
    DrawCommand::Text {
        text: words.into(),
        spans: None,
        rect,
        style: Arc::new(style),
    }
}

fn layer(opacity: f32, blend: BlendMode) -> DrawCommand {
    DrawCommand::PushLayer {
        opacity,
        backdrop_blur: None,
        blend,
        mask: LayerMask::None,
    }
}

fn under(transform: Transform, content: Frame) -> Frame {
    let mut frame = vec![DrawCommand::PushMatrix { transform }];
    frame.extend(content);
    frame.push(DrawCommand::PopMatrix);
    frame
}

fn arrow(shadow: Shadow) -> DrawCommand {
    let path = PathData::new()
        .move_to(Point::new(40.0, 20.0))
        .line_to(Point::new(64.0, 20.0))
        .line_to(Point::new(40.0, 36.0))
        .close();
    DrawCommand::Path {
        data: Arc::new(path),
        style: Arc::new(PathStyle {
            shadow: Some(shadow),
            ..PathStyle::default().with_fill(Color::from_rgb_u8(200, 60, 60))
        }),
    }
}

/// A lamp that changes color over a text in a layer: drawing the lamp again draws again the part of the layer under it and no more.
#[test]
fn a_layer_stays_in_place_however_little_of_it_is_drawn_again() {
    for blend in [BlendMode::Normal, BlendMode::Multiply] {
        let frame = |lamp| {
            vec![
                layer(0.8, blend),
                text(
                    "A layer of words",
                    Rect::new(3.3, 5.3, 70.0, 40.0),
                    TextStyle::new(11.0, INK),
                ),
                DrawCommand::PopLayer,
                filled(Rect::new(21.3, 9.7, 5.1, 3.3), lamp),
            ]
        };
        let (off, on) = (
            Color::from_rgba_u8(0, 200, 0, 90),
            Color::from_rgba_u8(220, 0, 0, 90),
        );
        for scale in [1.0, 1.25, 1.5] {
            assert_shows_the_same(scale, &frame(off), &frame(on));
        }
    }
}

/// Spikes of every slant from `x` to `right`, whose sides pass by some sample of a pixel as close as a cut anywhere along them moves them.
fn spikes(x: f32, right: f32) -> DrawCommand {
    let path = (0..14u8).fold(PathData::new(), |path, at| {
        let at = f32::from(at);
        let y = 2.3 + 4.1 * at;
        path.move_to(Point::new(x, y))
            .line_to(Point::new(right, y + 0.37 * at))
            .line_to(Point::new(x, y + 2.2))
            .close()
    });
    DrawCommand::Path {
        data: Arc::new(path),
        style: Arc::new(PathStyle::default().with_fill(INK)),
    }
}

#[test]
fn a_path_in_a_layer_keeps_its_edges_where_only_part_of_it_is_drawn_again() {
    for left in 5..45u8 {
        let frame = |lamp| {
            vec![
                layer(1.0, BlendMode::Multiply),
                spikes(3.7, 91.2),
                filled(Rect::new(f32::from(left), 0.0, 40.0, 64.0), lamp),
                DrawCommand::PopLayer,
            ]
        };
        assert_shows_the_same(
            1.0,
            &frame(Color::from_rgba_u8(0, 200, 0, 20)),
            &frame(Color::from_rgba_u8(0, 0, 200, 20)),
        );
    }
}

#[test]
fn a_path_running_off_the_surface_keeps_its_edges_when_its_layer_grows() {
    let frame = |beside: f32| {
        vec![
            layer(1.0, BlendMode::Multiply),
            filled(Rect::new(beside, 2.0, 5.0, 60.0), INK),
            spikes(40.3, 171.9),
            DrawCommand::PopLayer,
        ]
    };
    for beside in [1.0, 9.0, 17.0, 26.0] {
        assert_shows_the_same(1.0, &frame(33.0), &frame(beside));
    }
}

/// Squares whose corners lie halfway between two of the positions a GPU tells apart, where the least error takes them to one or the other.
#[test]
fn a_path_in_a_layer_keeps_its_edges_wherever_its_layer_starts() {
    let between = 0.125 + 1.0 / 512.0;
    let squares = (0..16u8)
        .flat_map(|column| (0..14u8).map(move |row| (column, row)))
        .fold(PathData::new(), |path, (column, row)| {
            let (x, y) = (
                30.0 + 4.0 * f32::from(column) + between,
                5.0 + 4.0 * f32::from(row) + between,
            );
            path.move_to(Point::new(x, y))
                .line_to(Point::new(x + 2.0, y))
                .line_to(Point::new(x + 2.0, y + 2.0))
                .line_to(Point::new(x, y + 2.0))
                .close()
        });
    let squares = DrawCommand::Path {
        data: Arc::new(squares),
        style: Arc::new(PathStyle::default().with_fill(INK)),
    };
    let frame = |beside: f32| {
        vec![
            layer(1.0, BlendMode::Multiply),
            filled(Rect::new(beside, beside / 8.0, 3.0, 3.0), INK),
            squares.clone(),
            DrawCommand::PopLayer,
        ]
    };
    for beside in [1.0, 9.0, 11.0, 19.0] {
        assert_shows_the_same(1.0, &frame(25.0), &frame(beside));
    }
}

#[test]
fn a_layer_moved_by_less_than_a_pixel_is_drawn_where_it_is() {
    let at = |x| {
        let content = vec![
            layer(1.0, BlendMode::Normal),
            filled(Rect::new(10.0, 10.0, 20.0, 20.0), INK),
            DrawCommand::PopLayer,
        ];
        under(Transform::translate(x, 0.0), content)
    };
    assert_shows_the_same(1.0, &at(0.05), &at(0.95));
}

#[test]
fn a_layer_around_one_that_blurs_what_is_behind_it_follows_what_changes_there() {
    let area = Rect::new(20.0, 10.0, 40.0, 40.0);
    let over = |ground| {
        vec![
            filled(Rect::new(0.0, 0.0, 96.0, 64.0), ground),
            layer(0.9, BlendMode::Normal),
            DrawCommand::PushLayer {
                opacity: 1.0,
                backdrop_blur: Some(BackdropBlur { radius: 4.0, area }),
                blend: BlendMode::Normal,
                mask: LayerMask::None,
            },
            DrawCommand::PopLayer,
            DrawCommand::PopLayer,
        ]
    };
    assert_shows_the_same(1.0, &over(INK), &over(Color::from_rgb_u8(240, 220, 40)));
}

/// A masked layer whose mask lies away from what changes shows nothing there, and what surrounds it is still the layer it was.
#[test]
fn a_layer_keeps_its_place_when_what_masks_a_layer_in_it_is_not_drawn_again() {
    let masked = |mask| DrawCommand::PushLayer {
        opacity: 1.0,
        backdrop_blur: None,
        blend: BlendMode::Normal,
        mask,
    };
    let corner = Rect::new(4.0, 4.0, 20.0, 20.0);
    let frame = |lamp| {
        vec![
            layer(0.6, BlendMode::Normal),
            filled(Rect::new(50.0, 30.0, 20.0, 20.0), INK),
            masked(LayerMask::Source),
            filled(corner, INK),
            DrawCommand::PopLayer,
            masked(LayerMask::Apply),
            filled(corner, INK),
            DrawCommand::PopLayer,
            DrawCommand::PopLayer,
            filled(Rect::new(66.0, 46.0, 12.0, 12.0), lamp),
        ]
    };
    assert_shows_the_same(
        1.0,
        &frame(Color::from_rgb_u8(0, 200, 0)),
        &frame(Color::from_rgb_u8(220, 0, 0)),
    );
}

#[test]
fn a_text_leaves_nothing_behind_where_it_ran_past_its_box() {
    let label =
        |y, style: TextStyle| vec![text("Overflowing", Rect::new(8.0, y, 9.0, 16.0), style)];
    let wrapped = TextStyle::new(12.0, INK);
    let on_one_line = wrapped
        .clone()
        .with_text_wrap(renderer_core::TextWrap::NoWrap);
    for style in [wrapped, on_one_line] {
        for scale in [1.0, 1.25] {
            assert_shows_the_same(
                scale,
                &label(4.0, style.clone()),
                &label(34.0, style.clone()),
            );
        }
    }
}

#[test]
fn a_box_sharing_a_pixel_with_what_changes_is_drawn_again_with_it() {
    let frame = |lamp| {
        vec![
            filled(Rect::new(10.0, 10.0, 10.45, 20.0), INK),
            filled(Rect::new(20.5, 10.0, 10.0, 20.0), lamp),
        ]
    };
    assert_shows_the_same(
        1.0,
        &frame(Color::from_rgb_u8(0, 200, 0)),
        &frame(Color::from_rgb_u8(220, 0, 0)),
    );
}

#[test]
fn a_clip_away_from_the_one_around_it_shows_nothing() {
    let clip = |rect, radius| DrawCommand::PushClip {
        rect,
        radius: BorderRadius::all(radius),
    };
    for radius in [0.0, 3.0] {
        let scrolled_out_of_view = vec![
            clip(Rect::new(20.0, 20.0, 30.0, 30.0), 0.0),
            clip(Rect::new(60.0, 20.0, 20.0, 20.0), radius),
            filled(Rect::new(10.0, 10.0, 80.0, 50.0), INK),
            DrawCommand::PopClip,
            DrawCommand::PopClip,
        ];
        let Some(shown) = shown(1.0, &scrolled_out_of_view) else {
            return;
        };
        assert_eq!(inked(&shown), None);
    }
}

#[test]
fn a_line_is_as_thick_as_its_matrix_makes_it() {
    let line = |cap| DrawCommand::Line {
        p1: Point::new(30.0, 32.0),
        p2: Point::new(60.0, 32.0),
        style: Arc::new(Stroke::new(INK, 6.0).with_cap(cap)),
    };
    for cap in [renderer_core::LineCap::Butt, renderer_core::LineCap::Square] {
        for scale in [0.5, 1.5, 2.0] {
            let grown = Transform::scale_around(scale, scale, 45.0, 32.0);
            assert_reaches_as_far_as_in_software(&under(grown, vec![line(cap)]));
        }
    }
}

#[test]
fn letters_set_apart_stand_as_far_apart_as_their_matrix_makes_them() {
    let spaced = TextStyle {
        letter_spacing: 8.0,
        ..TextStyle::new(8.0, INK)
    };
    let label = text("iii", Rect::new(4.0, 4.0, 44.0, 14.0), spaced);
    let grown = Transform::scale_around(2.0, 2.0, 4.0, 4.0);
    assert_reaches_as_far_as_in_software(&under(grown, vec![label]));
}

#[test]
fn a_shadow_turns_and_grows_with_what_casts_it() {
    let shadow = Shadow::new(12.0, 0.0, 0.0, INK);
    let card = DrawCommand::Rect {
        rect: Rect::new(40.0, 24.0, 16.0, 16.0),
        style: Arc::new(
            RectStyle::filled(Color::from_rgb_u8(200, 60, 60), 0.0).with_shadow(shadow),
        ),
    };
    for caster in [card, arrow(shadow)] {
        for transform in [
            Transform::rotate_around(90.0, 48.0, 32.0),
            Transform::scale_around(0.5, 0.5, 48.0, 32.0),
            Transform::scale_around(1.5, 1.5, 48.0, 32.0),
        ] {
            assert_reaches_as_far_as_in_software(&under(transform, vec![caster.clone()]));
        }
    }
}

#[test]
fn a_shadow_smaller_than_what_casts_it_leaves_it_whole() {
    let shadow = Shadow {
        spread: -6.0,
        ..Shadow::new(0.0, 0.0, 1.0, INK)
    };
    assert_reaches_as_far_as_in_software(&vec![DrawCommand::Rect {
        rect: Rect::new(30.0, 16.0, 32.0, 32.0),
        style: Arc::new(
            RectStyle::filled(Color::from_rgb_u8(200, 60, 60), 0.0).with_shadow(shadow),
        ),
    }]);
}

#[test]
fn a_path_whose_shadow_changes_color_casts_the_new_one() {
    let casting = |color| vec![arrow(Shadow::new(6.0, 6.0, 1.0, color))];
    let green = Color::from_rgb_u8(40, 200, 80);
    let Some(shown) = shown_after_each(1.0, &[&casting(INK), &casting(green)]) else {
        return;
    };
    let in_the_shadow = |picture: &[u8]| {
        let at = ((36 * SURFACE.0 + 48) * 4) as usize;
        [picture[at], picture[at + 1], picture[at + 2]]
    };
    assert_ne!(in_the_shadow(&shown[0]), in_the_shadow(&shown[1]));
    let [red, lit, blue] = in_the_shadow(&shown[1]);
    assert!(lit > red && lit > blue, "{:?}", [red, lit, blue]);
}

#[test]
fn a_text_with_nothing_to_draw_casts_no_shadow() {
    let shadow = Shadow::new(2.0, 2.0, 2.0, INK);
    let empty = text(
        "",
        Rect::new(4.0, 4.0, 20.0, 12.0),
        TextStyle {
            text_shadow: TextShadow::Cast(shadow),
            ..TextStyle::new(12.0, INK)
        },
    );
    let with = shown(1.0, &vec![empty, arrow(shadow)]);
    assert_eq!(with, shown(1.0, &vec![arrow(shadow)]));
}

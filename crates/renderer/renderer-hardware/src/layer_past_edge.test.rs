//! What is drawn offscreen and composited back, a fading layer or a rounded clip inside another, lands at the size it was drawn at even when it reaches past the window's edge. Skips when no GPU adapter is available, unless `TELAR_REQUIRE_GPU` says one was expected.

use telar_renderer_hardware::testing::skip_without_gpu;

use std::sync::Arc;

use geometry_core::Rect;
use platform_headless::HeadlessWindow;
use renderer_core::{
    BlendMode, BorderRadius, Color, DrawCommand, LayerMask, RectStyle, RenderBackend,
};
use renderer_text::TextShaperConfig;
use telar_renderer_hardware::HardwareRenderer;

const WIDTH: u32 = 200;
const HEIGHT: u32 = 100;
const RED: [u8; 3] = [220, 40, 40];
const GREEN: [u8; 3] = [40, 200, 60];
const BLACK: [u8; 3] = [0, 0, 0];

struct Frame(Vec<u8>);

impl Frame {
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * WIDTH + x) * 4) as usize;
        [self.0[i], self.0[i + 1], self.0[i + 2]]
    }

    fn shows(&self, x: u32, y: u32, color: [u8; 3]) -> bool {
        self.at(x, y)
            .iter()
            .zip(color)
            .all(|(&seen, wanted)| seen.abs_diff(wanted) <= 8)
    }
}

fn gpu(commands: &[DrawCommand], what: &str) -> Option<Frame> {
    let mut renderer = match pollster::block_on(HardwareRenderer::<HeadlessWindow>::new_headless(
        WIDTH,
        HEIGHT,
        None,
        false,
        TextShaperConfig::default(),
        renderer_core::DebugSettings::default(),
    )) {
        Ok(renderer) => renderer,
        Err(e) => {
            skip_without_gpu(what, e);
            return None;
        }
    };
    renderer
        .begin_frame(WIDTH, HEIGHT, 1.0, 1)
        .expect("begin_frame");
    renderer
        .render_frame(commands, Some(Color::BLACK))
        .expect("render_frame");
    Some(Frame(renderer.read_rgba().expect("read_rgba")))
}

fn filled(rect: Rect, [r, g, b]: [u8; 3]) -> DrawCommand {
    DrawCommand::Rect {
        rect,
        style: Arc::new(RectStyle::filled(Color::from_rgb_u8(r, g, b), 0.0)),
    }
}

fn layer() -> DrawCommand {
    DrawCommand::PushLayer {
        opacity: 1.0,
        backdrop_blur: None,
        blend: BlendMode::Normal,
        mask: LayerMask::None,
    }
}

fn rounded_clip(rect: Rect, radius: f32) -> DrawCommand {
    DrawCommand::PushClip {
        rect,
        radius: BorderRadius::all(radius),
    }
}

/// A band near the top, and a box from the middle on down far past the bottom edge, as a page taller than the window is.
fn band_over_a_tall_box() -> [DrawCommand; 2] {
    [
        filled(Rect::new(20.0, 20.0, 160.0, 20.0), RED),
        filled(Rect::new(20.0, 60.0, 160.0, 900.0), GREEN),
    ]
}

#[test]
fn a_fading_page_taller_than_the_window_is_drawn_at_its_own_size() {
    let mut commands = vec![layer()];
    commands.extend(band_over_a_tall_box());
    commands.push(DrawCommand::PopLayer);
    let Some(frame) = gpu(&commands, "a layer past the bottom edge") else {
        return;
    };
    assert!(frame.shows(100, 30, RED), "the band is drawn where it is");
    assert!(
        frame.shows(100, 50, BLACK),
        "the band stops where it ends, not stretched down over the gap: {:?}",
        frame.at(100, 50)
    );
    assert!(
        frame.shows(100, 80, GREEN),
        "the tall box starts below the gap"
    );
}

#[test]
fn a_rounded_clip_inside_another_reaching_past_the_window_keeps_its_size_and_square_edge() {
    let mut commands = vec![
        rounded_clip(Rect::new(0.0, 0.0, 200.0, 400.0), 4.0),
        rounded_clip(Rect::new(20.0, 10.0, 160.0, 900.0), 8.0),
    ];
    commands.extend(band_over_a_tall_box());
    commands.extend([DrawCommand::PopClip, DrawCommand::PopClip]);
    let Some(frame) = gpu(&commands, "a nested rounded clip past the bottom edge") else {
        return;
    };
    assert!(frame.shows(100, 30, RED), "the band is drawn where it is");
    assert!(
        frame.shows(100, 50, BLACK),
        "the band stops where it ends, not stretched down over the gap: {:?}",
        frame.at(100, 50)
    );
    assert!(
        frame.shows(20, HEIGHT - 1, GREEN),
        "the clip's corners lie past the window, so where the window cuts it the edge is square: {:?}",
        frame.at(20, HEIGHT - 1)
    );
}

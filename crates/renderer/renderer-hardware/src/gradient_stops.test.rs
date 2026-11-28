//! Gradients carrying every stop a core gradient can, on the GPU, checked against the software backend drawing the same frame. Skips when no GPU adapter is available, unless `TELAR_REQUIRE_GPU` says one was expected.

use telar_renderer_hardware::testing::skip_without_gpu;

use std::sync::Arc;

use geometry_core::{Point, Rect};
use platform_headless::HeadlessWindow;
use renderer_core::{Color, DrawCommand, Gradient, Paint, RectStyle, RenderBackend};
use renderer_software::{SoftwareRenderer, SoftwareRendererConfig};
use renderer_text::TextShaperConfig;
use telar_renderer_hardware::HardwareRenderer;

const WIDTH: u32 = 160;
const HEIGHT: u32 = 20;

/// The seven stops of a hue track, more than a rect once had slots for.
fn rainbow() -> Vec<(f32, Color)> {
    [
        Color::rgb(1.0, 0.0, 0.0),
        Color::rgb(1.0, 1.0, 0.0),
        Color::rgb(0.0, 1.0, 0.0),
        Color::rgb(0.0, 1.0, 1.0),
        Color::rgb(0.0, 0.0, 1.0),
        Color::rgb(1.0, 0.0, 1.0),
        Color::rgb(1.0, 0.0, 0.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, color)| (i as f32 / 6.0, color))
    .collect()
}

fn frame() -> Vec<DrawCommand> {
    let gradient = Gradient::linear(
        Point::new(0.0, 0.0),
        Point::new(WIDTH as f32, 0.0),
        &rainbow(),
    );
    vec![DrawCommand::Rect {
        rect: Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        style: Arc::new(RectStyle {
            fill: Some(Paint::Gradient(gradient)),
            ..RectStyle::default()
        }),
    }]
}

fn gpu(commands: &[DrawCommand]) -> Option<Vec<u8>> {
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
            skip_without_gpu("a seven-stop gradient", e);
            return None;
        }
    };
    renderer
        .begin_frame(WIDTH, HEIGHT, 1.0, 1)
        .expect("begin_frame");
    renderer
        .render_frame(commands, Some(Color::BLACK))
        .expect("render_frame");
    Some(renderer.read_rgba().expect("read_rgba"))
}

fn cpu(commands: &[DrawCommand]) -> Vec<u8> {
    let mut renderer: SoftwareRenderer<HeadlessWindow, HeadlessWindow> =
        SoftwareRenderer::new_headless(WIDTH, HEIGHT, SoftwareRendererConfig::default());
    renderer
        .begin_frame(WIDTH, HEIGHT, 1.0, 0)
        .expect("begin_frame");
    renderer
        .render_frame(commands, Some(Color::BLACK))
        .expect("render_frame");
    renderer.read_rgba().expect("read_rgba").to_vec()
}

fn pixel(rgba: &[u8], x: u32) -> [u8; 3] {
    let at = ((HEIGHT / 2 * WIDTH + x) * 4) as usize;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

/// A rect draws every stop of its gradient, as the software backend does, rather than refusing the frame or stopping at its fourth.
#[test]
fn a_rect_draws_every_stop_of_a_seven_stop_gradient() {
    let commands = frame();
    let Some(drawn) = gpu(&commands) else { return };
    let expected = cpu(&commands);
    for (i, _) in rainbow().iter().enumerate() {
        let x = ((i as f32 / 6.0) * (WIDTH - 1) as f32) as u32;
        let (got, want) = (pixel(&drawn, x), pixel(&expected, x));
        for channel in 0..3 {
            assert!(
                got[channel].abs_diff(want[channel]) <= 24,
                "stop {i} at x {x}: GPU {got:?}, software {want:?}"
            );
        }
    }
}

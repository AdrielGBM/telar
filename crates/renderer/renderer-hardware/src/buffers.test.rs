//! How much GPU memory a surface holds while what it draws changes. Skips when no GPU adapter is available, unless `TELAR_REQUIRE_GPU` says one was expected, and on a backend whose allocations the device cannot count.
//!
//! Its own test binary because every renderer of a process allocates from one device, and one test because so would two.

use std::sync::Arc;

use geometry_core::Rect;
use platform_headless::HeadlessWindow;
use renderer_core::{
    BackdropBlur, BlendMode, Color, DrawCommand, LayerMask, RectStyle, RenderBackend,
};
use renderer_text::TextShaperConfig;
use telar_renderer_hardware::testing::skip_without_gpu;
use telar_renderer_hardware::{HardwareRenderer, gpu};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
const SURFACE: u64 = WIDTH as u64 * HEIGHT as u64 * 4;

struct Screen {
    renderer: HardwareRenderer<HeadlessWindow>,
    generation: u64,
}

impl Screen {
    fn draw(&mut self, commands: &[DrawCommand]) {
        self.generation += 1;
        self.renderer
            .begin_frame(WIDTH, HEIGHT, 1.0, self.generation)
            .expect("begin_frame");
        self.renderer
            .render_frame(commands, Some(Color::BLACK))
            .expect("render_frame");
    }

    fn held(&self) -> u64 {
        self.renderer.wait_idle().expect("the GPU finishes");
        gpu::shared()
            .expect("the renderer opened it")
            .device
            .generate_allocator_report()
            .expect("a backend that counts its allocations")
            .total_allocated_bytes
    }
}

fn filled(rect: Rect, color: Color) -> DrawCommand {
    DrawCommand::Rect {
        rect,
        style: Arc::new(RectStyle::filled(color, 0.0)),
    }
}

fn layer(
    mask: LayerMask,
    backdrop_blur: Option<BackdropBlur>,
    content: DrawCommand,
) -> [DrawCommand; 3] {
    [
        DrawCommand::PushLayer {
            opacity: 1.0,
            backdrop_blur,
            blend: BlendMode::Normal,
            mask,
        },
        content,
        DrawCommand::PopLayer,
    ]
}

/// A list with faded edges over a blurred backdrop, `side` pixels to a side.
fn panel(side: f32) -> Vec<DrawCommand> {
    let area = Rect::new(0.0, 0.0, side, side);
    let blur = BackdropBlur { area, radius: 16.0 };
    let glass = filled(area, Color::rgba(1.0, 1.0, 1.0, 0.2));
    [
        layer(LayerMask::None, Some(blur), glass.clone()),
        layer(LayerMask::Source, None, glass.clone()),
        layer(LayerMask::Apply, None, glass),
    ]
    .concat()
}

fn clock(tick: u32) -> [DrawCommand; 1] {
    let shade = if tick.is_multiple_of(2) { 0.2 } else { 0.8 };
    [filled(
        Rect::new(760.0, 560.0, 10.0, 10.0),
        Color::rgb(shade, shade, shade),
    )]
}

#[test]
fn a_surface_holds_only_what_its_last_few_frames_were_drawn_through() {
    let renderer = match pollster::block_on(HardwareRenderer::new_headless(
        WIDTH,
        HEIGHT,
        None,
        false,
        TextShaperConfig::default(),
        renderer_core::DebugSettings::default(),
    )) {
        Ok(renderer) => renderer,
        Err(e) => return skip_without_gpu("the GPU memory test", e),
    };
    let device = gpu::shared().expect("the renderer opened it").device;
    if device.generate_allocator_report().is_none() {
        eprintln!("skipping: this backend does not count its allocations");
        return;
    }
    let mut screen = Screen {
        renderer,
        generation: 0,
    };

    for tick in 0..6 {
        screen.draw(&clock(tick));
    }
    let without = screen.held();

    for _ in 0..4 {
        screen.draw(&panel(560.0));
    }
    let open = screen.held();
    assert!(
        open > without + SURFACE,
        "the panel is drawn through layers"
    );
    for _ in 0..20 {
        screen.draw(&panel(560.0));
    }
    assert_eq!(screen.held(), open, "the same frame drawn again");

    for side in 100..500 {
        screen.draw(&panel(side as f32));
    }
    let resized = screen.held();
    assert!(
        resized <= open + SURFACE,
        "{open} bytes held for one size, {resized} after 400"
    );

    for tick in 0..6 {
        screen.draw(&clock(tick));
    }
    let closed = screen.held();
    assert!(
        closed <= without,
        "{without} bytes before the panel opened, {closed} after it closed"
    );

    screen.draw(&panel(560.0));
    let shown = screen.renderer.read_rgba().expect("read_rgba");
    screen.renderer.release_idle_buffers();
    let idle = screen.held();
    assert!(
        idle < without,
        "{without} bytes to draw a clock, {idle} with nothing to draw"
    );
    screen.draw(&panel(560.0));
    assert!(
        shown == screen.renderer.read_rgba().expect("read_rgba"),
        "a frame drawn after an idle release is the one drawn before it"
    );

    let mut fade = |steps: std::ops::Range<u32>| {
        for step in steps {
            let whole = Rect::new(0.0, 0.0, 560.0, 560.0);
            let mut fading = layer(LayerMask::None, None, filled(whole, Color::WHITE));
            let DrawCommand::PushLayer { opacity, .. } = &mut fading[0] else {
                unreachable!("a layer opens first");
            };
            *opacity = 0.2 + step as f32 * 0.005;
            screen.draw(&fading);
        }
        screen.held()
    };
    let started = fade(0..6);
    assert_eq!(fade(6..100), started, "a panel that fades");
}

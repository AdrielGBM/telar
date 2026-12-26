//! What the buffers a frame is drawn through cost: how many are made for a frame drawn before, and how much is held while what is drawn changes.
//!
//! Its own test binary because a counting global allocator is process-wide.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

use geometry_core::Rect;
use platform_headless::HeadlessWindow;
use renderer_core::{
    BackdropBlur, BlendMode, Color, DrawCommand, LayerMask, RectStyle, RenderBackend,
};
use telar_renderer_software::{SoftwareRenderer, SoftwareRendererConfig};

// Under every buffer these frames draw through, and over anything else a frame allocates.
const BUFFER: usize = 16 * 1024;
const WIDTH: u32 = 400;
const HEIGHT: u32 = 300;
const SURFACE: usize = WIDTH as usize * HEIGHT as usize * 4;

thread_local! {
    static MADE: Cell<usize> = const { Cell::new(0) };
    static HELD: Cell<usize> = const { Cell::new(0) };
}

struct CountingBuffers;

unsafe impl GlobalAlloc for CountingBuffers {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() >= BUFFER {
            let _ = MADE.try_with(|made| made.set(made.get() + 1));
            let _ = HELD.try_with(|held| held.set(held.get() + layout.size()));
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if layout.size() >= BUFFER {
            let _ = HELD.try_with(|held| held.set(held.get().wrapping_sub(layout.size())));
        }
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: CountingBuffers = CountingBuffers;

type Renderer = SoftwareRenderer<HeadlessWindow, HeadlessWindow>;

fn renderer() -> Renderer {
    Renderer::new_headless(WIDTH, HEIGHT, SoftwareRendererConfig::default())
}

fn draw(renderer: &mut Renderer, commands: &[DrawCommand]) {
    renderer
        .begin_frame(WIDTH, HEIGHT, 1.0, 0)
        .expect("begin_frame");
    renderer
        .render_frame(commands, Some(Color::BLACK))
        .expect("render_frame");
}

fn draw_whole(renderer: &mut Renderer, commands: &[DrawCommand]) {
    renderer.redraw_in_full();
    draw(renderer, commands);
}

fn filled(rect: Rect, color: Color) -> DrawCommand {
    DrawCommand::Rect {
        rect,
        style: Arc::new(RectStyle::filled(color, 0.0)),
    }
}

fn layer(opacity: f32, mask: LayerMask, content: Vec<DrawCommand>) -> Vec<DrawCommand> {
    std::iter::once(DrawCommand::PushLayer {
        opacity,
        backdrop_blur: None,
        blend: BlendMode::Normal,
        mask,
    })
    .chain(content)
    .chain([DrawCommand::PopLayer])
    .collect()
}

fn translucent(rect: Rect) -> Vec<DrawCommand> {
    layer(0.5, LayerMask::None, vec![filled(rect, Color::WHITE)])
}

/// A list with faded edges, the size of the surface, and a translucent control in it.
fn masked_list() -> Vec<DrawCommand> {
    let whole = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    let edges = vec![filled(whole, Color::rgba(1.0, 1.0, 1.0, 0.5))];
    let mut content = vec![filled(whole, Color::rgb(0.2, 0.3, 0.4))];
    content.extend(translucent(Rect::new(40.0, 40.0, 120.0, 80.0)));
    let mut frame = layer(1.0, LayerMask::Source, edges);
    frame.extend(layer(1.0, LayerMask::Apply, content));
    frame
}

fn clock(tick: u32) -> DrawCommand {
    let shade = if tick.is_multiple_of(2) { 0.2 } else { 0.8 };
    filled(
        Rect::new(380.0, 280.0, 10.0, 10.0),
        Color::rgb(shade, shade, shade),
    )
}

fn made_by(frames: impl FnOnce()) -> usize {
    let before = MADE.with(Cell::get);
    frames();
    MADE.with(Cell::get) - before
}

fn held() -> usize {
    HELD.with(Cell::get)
}

#[test]
fn a_masked_frame_drawn_again_makes_no_buffer() {
    let mut renderer = renderer();
    let frame = masked_list();
    for _ in 0..3 {
        draw_whole(&mut renderer, &frame);
    }
    let made = made_by(|| {
        for _ in 0..12 {
            draw_whole(&mut renderer, &frame);
        }
    });
    assert_eq!(made, 0, "buffers made by 12 frames drawn before");
}

#[test]
fn a_blurred_backdrop_drawn_again_makes_no_buffer() {
    let mut renderer = renderer();
    let area = Rect::new(60.0, 40.0, 200.0, 160.0);
    let frame = [
        filled(Rect::new(0.0, 0.0, 200.0, 300.0), Color::rgb(0.9, 0.2, 0.1)),
        DrawCommand::PushLayer {
            opacity: 1.0,
            backdrop_blur: Some(BackdropBlur { area, radius: 12.0 }),
            blend: BlendMode::Normal,
            mask: LayerMask::None,
        },
        filled(area, Color::rgba(1.0, 1.0, 1.0, 0.2)),
        DrawCommand::PopLayer,
    ];
    for _ in 0..3 {
        draw_whole(&mut renderer, &frame);
    }
    let made = made_by(|| {
        for _ in 0..12 {
            draw_whole(&mut renderer, &frame);
        }
    });
    assert_eq!(made, 0, "buffers made by 12 frames drawn before");
}

#[test]
fn a_small_repaint_between_two_whole_ones_makes_no_buffer() {
    let mut renderer = renderer();
    let mut frame = masked_list();
    frame.push(clock(0));
    for _ in 0..3 {
        draw_whole(&mut renderer, &frame);
    }
    let made = made_by(|| {
        for tick in 1..13 {
            *frame.last_mut().expect("the clock is last") = clock(tick);
            draw(&mut renderer, &frame);
            draw_whole(&mut renderer, &frame);
        }
    });
    assert_eq!(made, 0, "buffers made by 12 pairs of frames");
}

#[test]
fn a_layer_that_changes_size_on_every_frame_holds_no_more_as_it_goes() {
    let mut renderer = renderer();
    let mut grow = |sizes: std::ops::Range<u32>| {
        for size in sizes {
            let side = 100.0 + size as f32;
            draw_whole(&mut renderer, &translucent(Rect::new(0.0, 0.0, side, side)));
        }
        held()
    };
    let early = grow(0..20);
    let late = grow(20..120);
    assert!(
        late < early + SURFACE,
        "{early} bytes held after 20 sizes, {late} after 120"
    );
}

#[test]
fn a_panel_that_closed_gives_its_buffers_back_while_the_surface_goes_on_drawing() {
    let mut renderer = renderer();
    for tick in 0..4 {
        draw(&mut renderer, &[clock(tick)]);
    }
    let without = held();
    let mut open = masked_list();
    open.push(clock(0));
    for _ in 0..4 {
        draw_whole(&mut renderer, &open);
    }
    assert!(
        held() > without + SURFACE,
        "the panel is drawn through layers"
    );
    draw_whole(&mut renderer, &[clock(0)]);
    for tick in 1..8 {
        draw(&mut renderer, &[clock(tick)]);
    }
    assert_eq!(held(), without);
}

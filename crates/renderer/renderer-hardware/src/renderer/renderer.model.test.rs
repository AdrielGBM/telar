//! Holds a frame drawn over the ones before it to the same frame drawn from scratch, over generated frames.

use std::cell::RefCell;

use platform_headless::HeadlessWindow;
use renderer_core::{Color, DebugSettings, DrawCommand, RenderBackend};
use renderer_text::TextShaperConfig;
use test_frames::{SURFACE, differing, frames};
use test_generated::law;

use super::HardwareRenderer;
use crate::testing::skip_without_gpu;

const CASES: u32 = 1_000;

struct Gpu {
    renderer: HardwareRenderer<HeadlessWindow>,
    scale: f32,
    generation: u64,
}

impl Gpu {
    fn open(scale: f32) -> Option<Self> {
        let (width, height) = SURFACE;
        let opened = pollster::block_on(HardwareRenderer::new_headless(
            width,
            height,
            None,
            false,
            TextShaperConfig::default(),
            DebugSettings::default(),
        ));
        match opened {
            Ok(renderer) => Some(Self {
                renderer,
                scale,
                generation: 0,
            }),
            Err(error) => {
                skip_without_gpu("partial frame test", error);
                None
            }
        }
    }

    fn draw(&mut self, frame: &[DrawCommand]) {
        let (width, height) = SURFACE;
        self.generation += 1;
        self.renderer
            .begin_frame(width, height, self.scale, self.generation)
            .expect("begin");
        self.renderer
            .render_frame(frame, Some(Color::WHITE))
            .expect("render");
    }

    /// What is shown once `frames` are drawn one over another, the first over nothing.
    fn shown(&mut self, frames: &[Vec<DrawCommand>]) -> Vec<u8> {
        self.renderer.forget_frames();
        self.renderer.layer_resolved_cache.clear();
        frames.iter().for_each(|frame| self.draw(frame));
        self.renderer.read_rgba().expect("read")
    }
}

fn holds_at(scale: f32) {
    let (Some(over), Some(fresh)) = (Gpu::open(scale), Gpu::open(scale)) else {
        return;
    };
    let (over, fresh) = (RefCell::new(over), RefCell::new(fresh));
    law(CASES, frames(), |frames| {
        let frames = frames.drawn();
        let shown = over.borrow_mut().shown(&frames);
        let expected = fresh.borrow_mut().shown(&frames[frames.len() - 1..]);
        let stale = differing(&shown, &expected);
        assert!(
            stale.is_empty(),
            "{} pixels are stale, the first of them {:?}",
            stale.len(),
            stale[0]
        );
    });
}

#[test]
fn a_frame_drawn_over_the_ones_before_it_is_the_one_drawn_from_scratch() {
    holds_at(1.0);
}

#[test]
fn it_is_where_a_pixel_is_less_than_a_whole_unit() {
    holds_at(1.25);
}

#[test]
fn it_is_where_a_pixel_is_half_a_unit() {
    holds_at(2.0);
}

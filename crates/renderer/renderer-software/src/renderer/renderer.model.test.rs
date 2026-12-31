use std::cell::Cell;

use renderer_core::dirty::FrameDiff;
use renderer_core::{DrawCommand, FontMetrics};
use test_frames::{SURFACE, differing, frames};
use test_generated::law;

use super::present::FrameOp;
use super::tests::draw;

const CASES: u32 = 1_000;

fn from_scratch(frame: &[DrawCommand]) -> Vec<u8> {
    draw(SURFACE, &[frame], false).pixels
}

/// Whether what is presented of the frame reaches the pixel.
fn declares(op: &FrameOp, (x, y): (u32, u32)) -> bool {
    match op {
        FrameOp::NoChange => false,
        FrameOp::Full => true,
        FrameOp::Regions(regions) => regions.iter().any(|region| {
            let (x, y) = (x as f32, y as f32);
            region.x < x + 1.0
                && region.y < y + 1.0
                && region.x + region.width > x
                && region.y + region.height > y
        }),
    }
}

#[test]
fn a_frame_drawn_over_the_ones_before_it_is_the_one_drawn_from_scratch() {
    law(CASES, frames(), |frames| {
        let frames = frames.drawn();
        let slices: Vec<&[DrawCommand]> = frames.iter().map(Vec::as_slice).collect();
        let [.., before, last] = slices[..] else {
            unreachable!("two frames at least")
        };
        let shown = draw(SURFACE, &slices, false);
        let fresh = from_scratch(last);
        let stale = differing(&shown.pixels, &fresh);
        assert!(stale.is_empty(), "stale: {:?}", stale.first());

        let changed = differing(&from_scratch(before), &fresh);
        let unsaid = changed.iter().find(|&&at| !declares(&shown.frame_op, at));
        assert_eq!(
            unsaid, None,
            "not in what is presented: {:?}",
            shown.frame_op
        );
    });
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_model_that_forgets_the_last_change_is_refuted() {
    law(CASES, frames(), |frames| {
        let frames = frames.drawn();
        let slices: Vec<&[DrawCommand]> = frames.iter().map(Vec::as_slice).collect();
        let shown = draw(SURFACE, &slices, false).pixels;
        assert_eq!(shown, from_scratch(slices[slices.len() - 2]));
    });
}

#[test]
fn the_frames_generated_scroll_and_repaint_a_part_of_the_surface() {
    let (scrolled, partial) = (Cell::new(0), Cell::new(0));
    law(CASES, frames(), |frames| {
        let frames = frames.drawn();
        for pair in frames.windows(2) {
            let change =
                FrameDiff::default().compare(&pair[1], &pair[0], None, |command, matrix| {
                    let metrics = FontMetrics::default();
                    renderer_core::culling::command_visual_rect(command, matrix, &metrics)
                });
            scrolled.set(scrolled.get() + u32::from(change.scroll.is_some()));
            partial.set(partial.get() + u32::from(!change.damage.is_empty()));
        }
    });
    assert!(scrolled.get() > 0, "no frame scrolled");
    assert!(partial.get() > CASES / 2, "{} repainted", partial.get());
}

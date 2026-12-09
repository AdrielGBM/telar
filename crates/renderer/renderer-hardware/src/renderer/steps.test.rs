use super::*;

fn batch(start: u32, area: Rect) -> Batch {
    Batch {
        start,
        end: start + 1,
        area,
    }
}

fn row(i: u32) -> Rect {
    Rect::new(0.0, i as f32 * 40.0, 200.0, 40.0)
}

fn label(i: u32) -> Rect {
    Rect::new(12.0, i as f32 * 40.0 + 12.0, 80.0, 16.0)
}

fn draws(steps: &[DrawStep]) -> Vec<(&'static str, Range<u32>)> {
    steps
        .iter()
        .map(|step| match step {
            DrawStep::RectBatch(batch) => ("rect", batch.instances()),
            DrawStep::TextBatch(batch) => ("text", batch.instances()),
            DrawStep::LineBatch(batch) => ("line", batch.instances()),
            DrawStep::ImageBatch { batch, .. } => ("image", batch.instances()),
            _ => ("other", 0..0),
        })
        .collect()
}

fn merged(mut steps: Vec<DrawStep>) -> Vec<(&'static str, Range<u32>)> {
    let mut scratch = Vec::new();
    merge_batches(&mut steps, &mut scratch);
    draws(&steps)
}

#[test]
fn rows_that_do_not_overlap_draw_in_one_call_per_kind() {
    let steps = (0..20)
        .flat_map(|i| {
            [
                DrawStep::RectBatch(batch(i, row(i))),
                DrawStep::TextBatch(batch(i, label(i))),
            ]
        })
        .collect();

    assert_eq!(merged(steps), vec![("rect", 0..20), ("text", 0..20)]);
}

#[test]
fn a_rect_painted_over_text_still_draws_after_it() {
    let button = Rect::new(10.0, 10.0, 80.0, 30.0);
    let caption = Rect::new(20.0, 18.0, 40.0, 14.0);
    let panel = Rect::new(0.0, 0.0, 160.0, 200.0);
    let item = Rect::new(12.0, 60.0, 60.0, 14.0);
    let steps = vec![
        DrawStep::RectBatch(batch(0, button)),
        DrawStep::TextBatch(batch(0, caption)),
        DrawStep::RectBatch(batch(1, panel)),
        DrawStep::TextBatch(batch(1, item)),
    ];

    assert_eq!(
        merged(steps),
        vec![
            ("rect", 0..1),
            ("text", 0..1),
            ("rect", 1..2),
            ("text", 1..2)
        ]
    );
}

#[test]
fn a_panel_opened_over_a_caption_is_drawn_after_it() {
    let caption = Rect::new(139.0, 64.0, 30.0, 16.0);
    let panel = Rect::new(156.0, 40.0, 182.0, 161.0);
    let steps = vec![
        DrawStep::TextBatch(batch(0, caption)),
        DrawStep::RectBatch(batch(0, panel)),
    ];

    assert_eq!(merged(steps), vec![("text", 0..1), ("rect", 0..1)]);
}

#[test]
fn a_batch_moves_back_only_as_far_as_the_first_draw_it_overlaps() {
    let card = Rect::new(0.0, 0.0, 100.0, 100.0);
    let badge = Rect::new(80.0, 0.0, 40.0, 40.0);
    let steps = vec![
        DrawStep::TextBatch(batch(0, label(0))),
        DrawStep::RectBatch(batch(0, card)),
        DrawStep::LineBatch(batch(0, Rect::new(0.0, 100.0, 100.0, 2.0))),
        DrawStep::TextBatch(batch(1, label(3))),
        DrawStep::RectBatch(batch(1, badge)),
    ];

    assert_eq!(
        merged(steps),
        vec![("text", 0..2), ("rect", 0..2), ("line", 0..1)],
        "the second label passes the line and the card, which it does not overlap; the badge joins the card, passing only the line"
    );
}

#[test]
fn a_batch_never_moves_past_a_draw_it_touches_within_a_pixel() {
    let text = Rect::new(0.0, 50.0, 50.0, 10.0);
    let half_a_pixel_below = Rect::new(0.0, 60.5, 200.0, 40.0);
    let steps = vec![
        DrawStep::RectBatch(batch(0, row(0))),
        DrawStep::TextBatch(batch(0, text)),
        DrawStep::RectBatch(batch(1, half_a_pixel_below)),
    ];

    assert_eq!(
        merged(steps),
        vec![("rect", 0..1), ("text", 0..1), ("rect", 1..2)]
    );
}

#[test]
fn any_other_step_ends_the_run_batches_move_within() {
    let steps = vec![
        DrawStep::RectBatch(batch(0, row(0))),
        DrawStep::TextBatch(batch(0, label(0))),
        DrawStep::SetScissor { rect: None },
        DrawStep::RectBatch(batch(1, row(1))),
        DrawStep::TextBatch(batch(1, label(1))),
    ];

    assert_eq!(
        merged(steps),
        vec![
            ("rect", 0..1),
            ("text", 0..1),
            ("other", 0..0),
            ("rect", 1..2),
            ("text", 1..2)
        ]
    );
}

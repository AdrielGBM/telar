use std::num::NonZeroU16;

use geometry_core::{Color, Rect};
use renderer_core::{TextStyle, TextWrap};

use super::super::{TextShaper, effective_line_height, make_buffer};

const LONG: &str = "Exported frames for the spring campaign";

fn unbroken(lines: u16, ellipsis: bool) -> TextStyle {
    TextStyle::new(16.0, Color::BLACK)
        .with_text_wrap(TextWrap::NoWrap)
        .with_clamp(NonZeroU16::new(lines).unwrap(), ellipsis)
}

fn boxed(width: f32) -> Rect {
    Rect::new(0.0, 0.0, width, 10_000.0)
}

/// Each line drawn of `text` in a box `width` wide, with how wide it is drawn.
fn drawn(text: &str, width: f32, style: &TextStyle) -> Vec<(String, f32)> {
    let mut shaper = TextShaper::new();
    let laid = make_buffer(
        &mut shaper.font_system,
        &mut shaper.family_availability,
        text,
        None,
        boxed(width),
        style,
    );
    laid.buffer
        .layout_runs()
        .map(|run| (run.text.to_string(), run.line_w))
        .collect()
}

fn cut_from(line: &str, whole: &str) -> bool {
    line.strip_suffix('\u{2026}')
        .is_some_and(|kept| !kept.is_empty() && whole.starts_with(kept))
}

#[test]
fn a_line_too_long_for_its_box_is_cut_short_to_end_in_an_ellipsis_inside_it() {
    let lines = drawn(LONG, 120.0, &unbroken(1, true));
    assert_eq!(lines.len(), 1, "{lines:?}");
    let (line, width) = &lines[0];
    assert!(cut_from(line, LONG), "{line:?}");
    assert!(*width <= 120.0, "{line:?} is drawn {width} wide");
}

#[test]
fn a_line_that_fits_its_box_is_drawn_whole() {
    let lines = drawn("Assets", 120.0, &unbroken(1, true));
    assert_eq!(lines[0].0, "Assets");
}

#[test]
fn every_line_kept_that_runs_past_its_box_is_cut_and_the_last_kept_marks_those_dropped() {
    let text = format!("{LONG}\nAssets\n{LONG}, again\nIcons");
    let lines: Vec<String> = drawn(&text, 120.0, &unbroken(3, true))
        .into_iter()
        .map(|(line, _)| line)
        .collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(cut_from(&lines[0], LONG), "{lines:?}");
    assert_eq!(lines[1], "Assets");
    assert!(cut_from(&lines[2], LONG), "{lines:?}");
}

#[test]
fn the_last_line_kept_ends_in_an_ellipsis_where_lines_were_dropped_though_it_fits() {
    let lines = drawn("Assets\nIcons", 120.0, &unbroken(1, true));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].0, "Assets\u{2026}");
}

#[test]
fn without_an_ellipsis_a_line_too_long_is_left_as_it_was_written() {
    let lines = drawn(LONG, 120.0, &unbroken(1, false));
    assert_eq!(lines[0].0, LONG);
}

#[test]
fn measured_it_takes_its_whole_width_though_it_is_drawn_cut_short() {
    let mut shaper = TextShaper::new();
    let style = unbroken(1, true);
    let (whole, _) = shaper.measure_text(LONG, None, f32::INFINITY, &style);
    let (offered, _) = shaper.measure_text(LONG, None, 120.0, &style);
    assert!(whole > 120.0, "the line is wider than the box: {whole}");
    assert_eq!(offered, whole);
}

#[test]
fn a_press_on_a_line_after_one_cut_short_lands_in_the_bytes_it_was_written_in() {
    let mut shaper = TextShaper::new();
    let style = unbroken(2, true);
    let text = format!("{LONG}\nAssets");
    let below = effective_line_height(&style) * 1.5;
    let at = shaper.index_at(&text, None, 120.0, &style, (1.0, below));
    assert_eq!(at, Some(LONG.len() + 1));
}

use super::*;
use geometry_core::CellSize;
use renderer_core::{Clamp, Color};
use std::num::NonZeroU16;

fn style() -> TextStyle {
    TextStyle::new(14.0, renderer_core::Paint::Solid(Color::WHITE))
}

fn metrics() -> CellMetrics {
    CellMetrics::new(CellSize::default())
}

fn line_starts(text: &str, max_width: f32, style: &TextStyle) -> Vec<usize> {
    metrics()
        .laid_lines(text, None, max_width, style)
        .into_iter()
        .map(|line| line.range.start)
        .collect()
}

#[test]
fn a_measured_box_lands_on_cell_boundaries() {
    let (w, h) = metrics().measure("hello", None, 1000.0, &style());
    assert_eq!(w, 5.0 * 8.0);
    assert_eq!(h, 16.0);
}

#[test]
fn wrapping_reports_the_extra_lines() {
    let (_, h) = metrics().measure("the quick brown fox", None, 10.0 * 8.0, &style());
    assert_eq!(h, 2.0 * 16.0);
}

#[test]
fn an_unbounded_probe_does_not_wrap() {
    let (w, h) = metrics().measure("the quick brown fox", None, 1.0e6, &style());
    assert_eq!(h, 16.0);
    assert_eq!(w, 19.0 * 8.0);
}

#[test]
fn a_clamp_caps_the_height() {
    let mut s = style();
    s.clamp = Some(Clamp {
        max: NonZeroU16::MIN,
        ellipsis: true,
    });
    let (_, h) = metrics().measure("the quick brown fox", None, 10.0 * 8.0, &s);
    assert_eq!(h, 16.0);
}

#[test]
fn a_line_that_never_breaks_measures_whole_though_it_is_drawn_cut_short() {
    let mut s = style().with_text_wrap(TextWrap::NoWrap);
    s.clamp = Some(Clamp {
        max: NonZeroU16::MIN,
        ellipsis: true,
    });
    let (w, _) = metrics().measure("the quick brown fox", None, 10.0 * 8.0, &s);
    assert_eq!(w, 19.0 * 8.0);
}

#[test]
fn line_height_ignores_font_size() {
    assert_eq!(metrics().line_height(48.0), 16.0);
}

#[test]
fn min_content_is_the_widest_word_never_a_piece_of_one() {
    let (w, h) = metrics().min_content("go pricing now", None, &style());
    assert_eq!(w, 7.0 * 8.0);
    assert_eq!(h, 3.0 * 16.0);
}

#[test]
fn ink_starts_at_the_top_and_spans_the_rows_drawn() {
    assert_eq!(metrics().ink_bounds("hello", 1000.0, &style()), (0.0, 16.0));
    assert_eq!(
        metrics().ink_bounds("the quick brown fox", 10.0 * 8.0, &style()),
        (0.0, 32.0)
    );
}

#[test]
fn ink_skips_the_lines_a_clamp_hides() {
    let mut s = style();
    s.clamp = Some(Clamp {
        max: NonZeroU16::MIN,
        ellipsis: true,
    });
    assert_eq!(
        metrics().ink_bounds("the quick brown fox", 10.0 * 8.0, &s),
        (0.0, 16.0)
    );
}

#[test]
fn a_paragraph_that_draws_nothing_has_no_ink() {
    assert_eq!(metrics().ink_bounds("", 1000.0, &style()), (0.0, 0.0));
    assert_eq!(metrics().ink_bounds("\n\n", 1000.0, &style()), (0.0, 0.0));
}

#[test]
fn laid_lines_begin_where_the_painter_breaks_each_line() {
    let text = "the quick brown fox";
    assert_eq!(line_starts(text, 10.0 * 8.0, &style()), vec![0, 10]);
    assert_eq!(line_starts("abcdefgh", 3.0 * 8.0, &style()), vec![0, 3, 6]);
    assert_eq!(line_starts("ab\ncd", 1.0e6, &style()), vec![0, 3]);
}

#[test]
fn laid_lines_ignore_the_clamp() {
    let mut s = style();
    s.clamp = Some(Clamp {
        max: NonZeroU16::MIN,
        ellipsis: true,
    });
    assert_eq!(
        line_starts("the quick brown fox", 10.0 * 8.0, &s),
        vec![0, 10]
    );
}

#[test]
fn a_laid_line_steps_by_cluster_in_written_order_and_a_wide_one_takes_two_cells() {
    let text = "a\u{65e5}e\u{301}\u{1f1ea}\u{1f1f8}";
    let lines = metrics().laid_lines(text, None, 1.0e6, &style());
    assert_eq!(lines.len(), 1);
    let clusters = &lines[0].clusters;
    let written: Vec<&str> = clusters.iter().map(|c| &text[c.bytes.clone()]).collect();
    assert_eq!(
        written,
        vec!["a", "\u{65e5}", "e\u{301}", "\u{1f1ea}\u{1f1f8}"]
    );
    assert_eq!(
        clusters[1].width,
        2.0 * 8.0,
        "an ideograph is two cells wide"
    );
    assert_eq!(clusters[2].x, 3.0 * 8.0);
    assert!(clusters.iter().all(|c| !c.is_rtl()));
}

#[test]
fn a_terminal_draws_hebrew_in_the_order_it_is_written() {
    let text = "\u{5d0}\u{5d1}";
    let line = metrics().laid_lines(text, None, 1.0e6, &style()).remove(0);
    assert!(!line.rtl);
    assert_eq!(line.clusters[0].bytes, 0..2);
    assert!(line.clusters[0].x < line.clusters[1].x);
}

#[test]
fn a_line_read_right_to_left_starts_at_the_right_edge_and_ends_at_the_left() {
    let start_x = |align: TextAlign| {
        let style = style()
            .with_direction(semantics_core::Direction::Rtl)
            .with_text_align(align);
        metrics().laid_lines("ab", None, 10.0 * 8.0, &style)[0].start_x
    };
    assert_eq!(start_x(TextAlign::Start), 8.0 * 8.0);
    assert_eq!(start_x(TextAlign::End), 0.0);
}

#[test]
fn laid_lines_are_placed_as_the_painter_aligns_them_and_a_final_break_opens_a_line() {
    let centered = style().with_text_align(TextAlign::Center);
    let lines = metrics().laid_lines("ab\n", None, 10.0 * 8.0, &centered);
    let ranges: Vec<_> = lines.iter().map(|line| line.range.clone()).collect();
    assert_eq!(ranges, vec![0..2, 3..3]);
    assert_eq!(lines[0].start_x, 4.0 * 8.0);
    assert!(lines[1].clusters.is_empty());
}

#[test]
fn the_default_config_uses_the_shared_default_cell() {
    assert_eq!(crate::TuiConfig::default().cell, CellSize::default());
}

#[test]
fn a_cluster_wider_than_the_box_overflows_its_line_whole() {
    let family = "\u{1f469}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    let text = format!("a{family}b");
    let lines = metrics().laid_lines(&text, None, 8.0, &style());
    let ranges: Vec<&str> = lines.iter().map(|line| &text[line.range.clone()]).collect();
    assert_eq!(ranges, vec!["a", family, "b"]);
    assert_eq!(lines[1].clusters.len(), 1);
    assert!(
        lines[1].clusters[0].width > 8.0,
        "the cluster is wider than the box it overflows"
    );
}

fn reading(range: std::ops::Range<u32>, reading: &str) -> Span {
    Span::new(range, renderer_core::Declared::default()).with_ruby(reading)
}

#[test]
fn a_reading_takes_the_cells_it_is_written_in_after_its_base() {
    let spans = [reading(0..6, "かんじ")];
    let (w, h) = metrics().measure("漢字を", Some(&spans), 1000.0, &style());
    assert_eq!(w, f32::from(line_cols("漢字(かんじ)を")) * 8.0);
    assert_eq!(h, 16.0, "a terminal grows no line for it");
}

#[test]
fn a_press_on_a_written_reading_answers_with_its_base() {
    let spans = [reading(0..6, "かんじ")];
    let reading_col = f32::from(line_cols("漢字(")) * 8.0;
    let at = metrics().index_at(
        "漢字を",
        Some(&spans),
        1000.0,
        &style(),
        (reading_col + 1.0, 1.0),
    );
    assert_eq!(at, Some(0));
    let after = f32::from(line_cols("漢字(かんじ)")) * 8.0;
    let at = metrics().index_at("漢字を", Some(&spans), 1000.0, &style(), (after + 1.0, 1.0));
    assert_eq!(at, Some(6));
}

/// `before`, a box `cols` cells wide and `rows` tall standing on its bottom edge, then `after`.
fn holding(before: &str, after: &str, cols: f32, rows: f32) -> (String, Vec<Span>) {
    let at = before.len() as u32;
    let held = renderer_core::InlineBox::new(cols * 8.0, rows * 16.0, rows * 16.0);
    let span = Span::new(at..at + 3, renderer_core::Declared::default()).holding(held);
    (format!("{before}\u{FFFC}{after}"), vec![span])
}

#[test]
fn a_box_among_the_words_takes_as_many_columns_as_it_is_cells_wide() {
    let (text, spans) = holding("go ", " now", 4.0, 1.0);
    let (w, h) = metrics().measure(&text, Some(&spans), 1000.0, &style());
    assert_eq!(w, (3.0 + 4.0 + 4.0) * 8.0);
    assert_eq!(h, 16.0);
}

#[test]
fn a_box_that_does_not_fit_moves_to_the_next_line_whole() {
    let (text, spans) = holding("go ", " now", 4.0, 1.0);
    let placement = metrics().placement(&text, Some(&spans), 5.0 * 8.0, &style());
    assert_eq!(placement.boxes, vec![Some((0.0, 16.0))]);
}

#[test]
fn a_box_taller_than_a_row_grows_its_line_upward_and_stands_on_its_baseline() {
    let (text, spans) = holding("go ", " now", 4.0, 2.0);
    let (_, h) = metrics().measure(&text, Some(&spans), 1000.0, &style());
    let placement = metrics().placement(&text, Some(&spans), 1000.0, &style());
    assert_eq!(h, 2.0 * 16.0);
    assert_eq!(placement.baseline, 2.0 * 16.0);
    assert_eq!(placement.boxes, vec![Some((3.0 * 8.0, 0.0))]);
}

#[test]
fn a_press_on_a_box_answers_with_the_box() {
    let (text, spans) = holding("go ", " now", 4.0, 1.0);
    let at = metrics().index_at(&text, Some(&spans), 1000.0, &style(), (5.0 * 8.0, 4.0));
    assert_eq!(at, Some(3));
}

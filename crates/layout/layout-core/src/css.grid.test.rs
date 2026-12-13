use super::*;
use crate::style::AlignItems;
use crate::track::TemplateTrack;

fn css(style: LayoutStyle) -> String {
    style
        .to_css(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
        .into_string()
}

#[test]
fn a_grid_says_its_columns() {
    let out = css(LayoutStyle::new()
        .display_grid()
        .grid_template_columns(vec![TemplateTrack::fr(1.0), TemplateTrack::px(200.0)]));
    assert!(out.contains("display:grid;"), "got {out}");
    assert!(
        out.contains("grid-template-columns:1fr 200px;"),
        "got {out}"
    );
}

#[test]
fn a_grid_says_its_rows() {
    let out = css(LayoutStyle::new()
        .display_grid()
        .grid_template_rows(vec![TemplateTrack::px(80.0), TemplateTrack::px(120.0)]));
    assert!(out.contains("grid-template-rows:80px 120px;"), "got {out}");
}

#[test]
fn a_grid_says_its_implicit_track_sizes() {
    let out = css(LayoutStyle::new()
        .display_grid()
        .grid_auto_rows(vec![TemplateTrack::px(90.0)])
        .grid_auto_columns(vec![TemplateTrack::fr(1.0)]));
    assert!(out.contains("grid-auto-rows:90px;"), "got {out}");
    assert!(out.contains("grid-auto-columns:1fr;"), "got {out}");
}

/// What `grid cols:"fit 150"` means, and the case that made the sandbox stack: a grid with no track list is one implicit column, so every card came out full width.
#[test]
fn an_auto_fitting_repeat_keeps_its_keyword() {
    let out = css(LayoutStyle::new()
        .display_grid()
        .grid_template_columns(vec![TemplateTrack::fit(TemplateTrack::minmax(
            TemplateTrack::px(150.0),
            TemplateTrack::fr(1.0),
        ))]));
    assert!(
        out.contains("grid-template-columns:repeat(auto-fit,minmax(150px,1fr));"),
        "got {out}"
    );
}

#[test]
fn a_filling_repeat_says_auto_fill() {
    let out = css(LayoutStyle::new()
        .display_grid()
        .grid_template_columns(vec![TemplateTrack::fill(TemplateTrack::px(100.0))]));
    assert!(
        out.contains("grid-template-columns:repeat(auto-fill,100px);"),
        "got {out}"
    );
}

#[test]
fn a_counted_repeat_says_the_count() {
    let out = css(LayoutStyle::new()
        .display_grid()
        .grid_template_columns(vec![TemplateTrack::repeat(3, TemplateTrack::fr(1.0))]));
    assert!(
        out.contains("grid-template-columns:repeat(3,1fr);"),
        "got {out}"
    );
}

#[test]
fn a_span_is_stated_and_a_single_track_is_not() {
    assert!(
        css(LayoutStyle::new().grid_column_span(2)).contains("grid-column:span 2;"),
        "{}",
        css(LayoutStyle::new().grid_column_span(2))
    );
    assert!(
        !css(LayoutStyle::new().grid_column_span(1)).contains("grid-column"),
        "a single-track span is the default, so it needs no declaration: {}",
        css(LayoutStyle::new().grid_column_span(1))
    );
}

#[test]
fn an_explicit_placement_says_its_line_and_span() {
    let out = css(LayoutStyle::new().grid_column(2, 1).grid_row(3, 2));
    assert!(out.contains("grid-column:2 / span 1;"), "got {out}");
    assert!(out.contains("grid-row:3 / span 2;"), "got {out}");
}

/// A negative line counts from the end of the explicit grid, as CSS defines, so the dump must keep the sign rather than treat it as a track count.
#[test]
fn an_explicit_placement_keeps_a_negative_line() {
    let out = css(LayoutStyle::new().grid_column(-1, 1));
    assert!(out.contains("grid-column:-1 / span 1;"), "got {out}");
}

/// A track list only means anything on a grid, and saying it elsewhere is noise the browser parses.
#[test]
fn a_flex_box_does_not_describe_tracks() {
    let out = css(LayoutStyle::new()
        .flex_row()
        .grid_template_columns(vec![TemplateTrack::fr(1.0)]));
    assert!(!out.contains("grid-template-columns"), "got {out}");
}

#[test]
fn a_grid_says_how_its_items_sit_across_their_cells() {
    let out = css(LayoutStyle::new()
        .display_grid()
        .justify_items(AlignItems::CENTER));
    assert!(out.contains("justify-items:center;"), "got {out}");
}

#[test]
fn even_columns_say_equal_shares() {
    let out = css(LayoutStyle::new().display_grid().grid_even_columns(7));
    assert!(
        out.contains("grid-template-columns:repeat(7,1fr);"),
        "got {out}"
    );
}

#[test]
fn a_box_taking_no_part_in_layout_says_only_so() {
    let out = css(LayoutStyle::row().contents().gap(4.0).width(20.0));
    assert_eq!(out, "display:contents;");
}

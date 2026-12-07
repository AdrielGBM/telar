use super::*;
use crate::style::{AlignItems, JustifyContent, SizeDimension};

pub(crate) fn css(style: LayoutStyle) -> String {
    style
        .to_css(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
        .into_string()
}

/// Every property CSS already starts where taffy does is left unsaid, so what reaches the browser is what the app actually asked for.
#[test]
fn a_plain_style_says_only_what_it_is() {
    assert_eq!(
        css(LayoutStyle::new()),
        "display:block;box-sizing:border-box;position:relative;"
    );
}

#[test]
fn a_row_becomes_a_flex_row() {
    assert!(
        css(LayoutStyle::new().flex_row()).starts_with(
            "display:flex;box-sizing:border-box;position:relative;flex-direction:row;"
        ),
        "{}",
        css(LayoutStyle::new().flex_row())
    );
}

#[test]
fn a_row_under_rtl_is_a_row_told_the_direction() {
    let style = LayoutStyle::new().flex_row();
    let written = style
        .to_css(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT)
        .into_string();
    assert!(
        written.contains("direction:rtl;flex-direction:row;"),
        "got {written}"
    );
}

/// The browser resolves a column's cross axis against `direction` just as taffy does, so the two only agree if it is written down.
#[test]
fn rtl_is_written_on_every_box_and_ltr_is_left_to_the_default() {
    let column = LayoutStyle::new().flex_column();
    assert!(
        column
            .to_css(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT)
            .as_str()
            .contains(";direction:rtl;")
    );
    assert!(!css(column).contains(";direction:"));
}

/// A box with a direction of its own says it even where it is left to right, so a document does not hand it the right to left around it.
#[test]
fn a_box_with_its_own_left_to_right_direction_says_so() {
    let mut engine = crate::LayoutEngine::new();
    engine.set_direction(Direction::Rtl);
    let island = engine.new_leaf(LayoutStyle::new()).unwrap();
    engine.set_own_direction(island, Some(Direction::Ltr));
    let declared = engine.declared_style(island).unwrap();
    assert!(
        declared
            .to_css(engine.direction_at(island), Size::ZERO, LayoutGrid::UNIT)
            .as_str()
            .contains(";direction:ltr;")
    );
}

#[test]
fn sizes_carry_their_unit() {
    let out = css(LayoutStyle::new()
        .width(SizeDimension::Px(300.0))
        .height(SizeDimension::Percent(0.5)));
    assert!(out.contains("width:300px;"), "got {out}");
    assert!(out.contains("height:50%;"), "got {out}");
}

/// A browser that lays the box out has to be told the size is its content's, or it stretches it as it would an `auto` one.
#[test]
fn a_content_size_is_the_content_s_size_to_a_browser_too() {
    let out = css(LayoutStyle::new()
        .width(SizeDimension::Content)
        .height(SizeDimension::Content)
        .flex_basis(SizeDimension::Content));
    assert!(out.contains("width:max-content;"), "got {out}");
    assert!(out.contains("height:max-content;"), "got {out}");
    assert!(out.contains("flex-basis:max-content;"), "got {out}");
}

#[test]
fn equal_edges_collapse_to_one_value() {
    let out = css(LayoutStyle::new().padding_all(24.0));
    assert!(out.contains("padding:24px;"), "got {out}");
}

#[test]
fn a_vertical_and_horizontal_pair_collapses_to_two() {
    let out = css(LayoutStyle::new()
        .padding_vertical(8.0)
        .padding_horizontal(16.0));
    assert!(out.contains("padding:8px 16px;"), "got {out}");
}

#[test]
fn four_different_edges_stay_four() {
    let out = css(LayoutStyle::new()
        .padding_top(1.0)
        .padding_right(2.0)
        .padding_bottom(3.0)
        .padding_left(4.0));
    assert!(out.contains("padding:1px 2px 3px 4px;"), "got {out}");
}

#[test]
fn zero_padding_is_left_unsaid() {
    assert!(
        !css(LayoutStyle::new().padding_all(0.0)).contains("padding"),
        "a zero padding is the default, so it needs no declaration: {}",
        css(LayoutStyle::new().padding_all(0.0))
    );
}

#[test]
fn a_gap_is_row_then_column() {
    let out = css(LayoutStyle::new().flex_row().gap_y(4.0).gap_x(12.0));
    assert!(out.contains("gap:4px 12px;"), "got {out}");
}

#[test]
fn a_shrink_that_is_not_the_default_is_stated() {
    assert!(
        css(LayoutStyle::new().flex_shrink(0.0)).contains("flex-shrink:0;"),
        "{}",
        css(LayoutStyle::new().flex_shrink(0.0))
    );
    assert!(
        !css(LayoutStyle::new()).contains("flex-shrink"),
        "the default shrink needs no declaration: {}",
        css(LayoutStyle::new())
    );
}

#[test]
fn a_grown_item_says_so() {
    assert!(
        css(LayoutStyle::new().flex_grow(1.0)).contains("flex-grow:1;"),
        "{}",
        css(LayoutStyle::new().flex_grow(1.0))
    );
}

#[test]
fn a_hidden_box_says_nothing_else() {
    assert_eq!(
        css(LayoutStyle::new()
            .flex_row()
            .padding_all(8.0)
            .display_none()),
        "display:none;"
    );
}

#[test]
fn an_absolute_fill_pins_every_edge() {
    let out = css(LayoutStyle::new().absolute_fill());
    assert!(out.contains("position:absolute;"), "got {out}");
    for edge in ["top:0px", "right:0px", "bottom:0px", "left:0px"] {
        assert!(out.contains(edge), "{edge} missing from {out}");
    }
}

/// A replaced element — the `<svg>` a canvas becomes, an `<img>`, a control — is not stretched between its insets by a browser, so the size Taffy gives it is written down.
#[test]
fn an_absolute_fill_says_it_covers_the_whole_box() {
    let out = css(LayoutStyle::new().absolute_fill());
    assert!(out.contains("width:100%;height:100%;"), "got {out}");
}

#[test]
fn a_pinned_side_leaves_out_its_insets_and_margins() {
    let out = css(LayoutStyle::new()
        .absolute()
        .inset_top(10.0)
        .inset_bottom(SizeDimension::Percent(0.1))
        .inset_start(SizeDimension::Px(30.0))
        .inset_end(SizeDimension::Px(40.0))
        .margin_inline_start(SizeDimension::Px(5.0))
        .margin_block_end(SizeDimension::Px(6.0)));
    assert!(
        out.contains("width:calc(100% - 30px - 40px - 5px);"),
        "got {out}"
    );
    assert!(
        out.contains("height:calc(100% - 10px - 10% - 6px);"),
        "got {out}"
    );
}

#[test]
fn a_side_pinned_at_one_edge_only_is_left_to_its_content() {
    let out = css(LayoutStyle::new()
        .absolute()
        .inset_top(0.0)
        .inset_start(SizeDimension::Px(0.0)));
    assert!(!out.contains("width:"), "got {out}");
    assert!(!out.contains("height:"), "got {out}");
}

#[test]
fn a_size_the_style_gives_wins_over_its_insets() {
    let out = css(LayoutStyle::new()
        .absolute_fill()
        .width(SizeDimension::Px(120.0)));
    assert!(out.contains("width:120px;height:100%;"), "got {out}");
}

/// Taffy fills the width from the insets and lets a ratio answer for the height before reading the height's own insets.
#[test]
fn a_ratio_answers_for_the_height_of_a_pinned_box() {
    let out = css(LayoutStyle::new().absolute_fill().aspect_ratio(2.0));
    assert!(out.contains("width:100%;"), "got {out}");
    assert!(!out.contains("height:"), "got {out}");
}

/// `100%` in a height is the containing block's height, and a percentage margin is of its width.
#[test]
fn a_percentage_margin_on_the_block_axis_is_left_to_the_browser() {
    let out = css(LayoutStyle::new()
        .absolute_fill()
        .margin_block_start(SizeDimension::Percent(0.05)));
    assert!(out.contains("width:100%;"), "got {out}");
    assert!(!out.contains("height:"), "got {out}");
}

#[test]
fn only_an_absolute_box_is_sized_by_its_insets() {
    let out = css(LayoutStyle::new().inset_top(0.0).inset_bottom(0.0));
    assert!(!out.contains("height:"), "got {out}");
    let out = css(LayoutStyle::new().absolute_fill().sticky());
    assert!(!out.contains("width:"), "got {out}");
}

#[test]
fn an_unpinned_absolute_box_leaves_its_edges_alone() {
    let out = css(LayoutStyle::new().absolute());
    assert!(out.contains("position:absolute;"), "got {out}");
    assert!(
        !out.contains("top:"),
        "an auto inset is not a declaration: {out}"
    );
}

#[test]
fn alignment_keeps_its_css_spelling() {
    let out = css(LayoutStyle::new()
        .flex_row()
        .align_items(AlignItems::CENTER)
        .justify_content(JustifyContent::SPACE_BETWEEN));
    assert!(out.contains("align-items:center;"), "got {out}");
    assert!(out.contains("justify-content:space-between;"), "got {out}");
}

#[test]
fn an_aspect_ratio_needs_no_unit() {
    assert!(
        css(LayoutStyle::new().aspect_ratio(1.5)).contains("aspect-ratio:1.5;"),
        "{}",
        css(LayoutStyle::new().aspect_ratio(1.5))
    );
}

/// A logical edge has to land on the physical one the direction chose, and land on the *same* one Taffy resolved it to — the whole point of going through `resolve` rather than reading the logical fields.
#[test]
fn a_logical_edge_follows_the_direction() {
    let style = LayoutStyle::new().padding_start(SizeDimension::Px(20.0));
    assert!(
        style
            .to_css(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
            .as_str()
            .contains("padding:0 0 0 20px;"),
        "ltr: {}",
        style.to_css(Direction::Ltr, Size::ZERO, LayoutGrid::UNIT)
    );
    assert!(
        style
            .to_css(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT)
            .as_str()
            .contains("padding:0 20px 0 0;"),
        "rtl: {}",
        style.to_css(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT)
    );
}

#[test]
fn a_sticky_box_is_sticky_by_its_insets_and_nothing_else() {
    let written = css(LayoutStyle::new().sticky().inset_top(12.0));
    assert!(
        written.contains("position:sticky;top:12px;"),
        "got {written}"
    );
    assert_eq!(written.matches("top:").count(), 1, "said once: {written}");
}

/// A percentage stays one, so the browser resolves it against the scrollport exactly as the engine resolves it against the view.
#[test]
fn a_sticky_percentage_is_left_for_the_scrollport() {
    let written = css(LayoutStyle::new()
        .sticky()
        .inset_bottom(SizeDimension::Percent(0.1)));
    assert!(written.contains("bottom:10%;"), "got {written}");
}

#[test]
fn a_sticky_start_inset_follows_the_writing_direction() {
    let style = LayoutStyle::new()
        .sticky()
        .inset_start(SizeDimension::Px(8.0));
    assert!(css(style.clone()).contains("left:8px;"));
    assert!(
        style
            .to_css(Direction::Rtl, Size::ZERO, LayoutGrid::UNIT)
            .as_str()
            .contains("right:8px;")
    );
}

#[test]
fn the_last_position_given_is_the_one_written() {
    let written = css(LayoutStyle::new().sticky().absolute().inset_top(4.0));
    assert!(
        written.contains("position:absolute;top:4px;"),
        "got {written}"
    );
    let written = css(LayoutStyle::new().absolute_fill().sticky());
    assert!(written.contains("position:sticky;"), "got {written}");
}

/// What `position: static` is for a box with insets: a browser that still read them would offset it where Telar does not.
#[test]
fn a_sticky_box_switched_off_says_nothing_of_its_insets() {
    let written = css(LayoutStyle::new().sticky_when(false).inset_top(12.0));
    assert!(written.contains("position:relative;"), "got {written}");
    assert!(!written.contains("top:"), "got {written}");
}

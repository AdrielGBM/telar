use geometry_core::Size;
use layout_core::{LayoutStyle, SizeDimension};
use reactive_core::signal;
use renderer_core::{Color, TextStyle, TextWrap};
use ui_tree::Component;

use super::*;
use crate::canvas::Canvas;
use crate::container::Container;
use crate::context::{
    relayout_if_dirty, reset_layout_runtime, set_safe_area_insets, set_surface_size,
};
use crate::input::Input;
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_page::ScrollPage;
use crate::{EnterKey, Lines, TabKey};

const SCREEN: Size = Size {
    width: 300.0,
    height: 600.0,
};
const KEYBOARD: f32 = 250.0;

fn block(height: f32) -> Box<dyn LayoutItem> {
    box_item(
        Canvas::new(
            LayoutStyle::new()
                .width(SizeDimension::Percent(1.0))
                .height(height),
            |_| ui_tree::RenderNode::Empty,
        )
        .unwrap(),
    )
}

fn field(text: &str, lines: Lines, height: f32) -> Input {
    Input::new(
        signal(text.to_string()),
        lines,
        LayoutStyle::new().width(200.0).height(height),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap()
}

/// Builds the content of a page, `above` over the field `build` makes and two screens of content under it, with that field focused as a tap leaves it and the keyboard still down.
fn content_with(above: f32, build: impl FnOnce() -> Input) -> Box<dyn LayoutItem> {
    reset_layout_runtime();
    focus::clear();
    set_surface_size(SCREEN);
    keyboard_takes(0.0);
    let input = build();
    focus::request_from_pointer(input.focus_id());
    let content = Container::new(
        LayoutStyle::new().flex_column(),
        vec![block(above), box_item(input), block(2.0 * SCREEN.height)],
    )
    .unwrap();
    box_item(content)
}

/// A page kept to the safe area, drawn with what [`content_with`] builds.
fn page_with(above: f32, build: impl FnOnce() -> Input) -> ScrollPage {
    let content = content_with(above, build);
    let mut page = ScrollPage::new(content).unwrap().keep_to_safe_area();
    draw(&mut page);
    page
}

fn draw(page: &mut ScrollPage) {
    page.relayout(SCREEN.width, SCREEN.height);
    relayout_if_dirty();
    page.view();
}

fn keyboard_takes(height: f32) {
    set_safe_area_insets(Insets::new(0.0, 0.0, height, 0.0));
}

fn keyboard_comes_up(page: &mut ScrollPage) {
    keyboard_takes(KEYBOARD);
    draw(page);
    page.view();
}

/// Whether the caret of the focused field is where the keyboard leaves the screen free.
fn caret_is_clear_of_the_keyboard() -> bool {
    let caret = crate::peek_ime_target().expect("a field takes text").caret;
    caret.y >= 0.0 && caret.y + caret.height <= SCREEN.height - KEYBOARD
}

fn one_line() -> Input {
    field("words", Lines::One, 20.0)
}

#[test]
fn a_field_the_keyboard_comes_up_over_is_brought_above_it() {
    let mut page = page_with(500.0, one_line);
    assert!(
        !caret_is_clear_of_the_keyboard(),
        "precondition: the field stands where the keyboard comes up"
    );
    keyboard_comes_up(&mut page);
    assert!(caret_is_clear_of_the_keyboard());
}

#[test]
fn a_field_already_above_the_keyboard_stays_where_it_is() {
    let mut page = page_with(100.0, one_line);
    keyboard_comes_up(&mut page);
    assert_eq!(page.viewport().peek_offset(), (0.0, 0.0));
}

/// What the person scrolled away from is not what they are looking at, so the keyboard coming up takes them nowhere.
#[test]
fn a_field_scrolled_out_of_view_is_left_there() {
    let mut page = page_with(100.0, one_line);
    page.viewport().scroll_to(0.0, 400.0);
    draw(&mut page);
    keyboard_comes_up(&mut page);
    assert_eq!(page.viewport().peek_offset(), (0.0, 400.0));
}

/// The page is given its room back as the keyboard goes, and moves nowhere for it.
#[test]
fn the_page_stays_put_as_the_keyboard_goes_away() {
    let mut page = page_with(500.0, one_line);
    keyboard_comes_up(&mut page);
    let scrolled = page.viewport().peek_offset();
    assert_ne!(scrolled, (0.0, 0.0), "precondition: it was brought up");

    keyboard_takes(0.0);
    draw(&mut page);
    assert_eq!(page.viewport().peek_offset(), scrolled);
}

/// An editor taller than the room the keyboard leaves cannot be shown whole: the line being written is what has to be seen.
#[test]
fn an_editor_too_tall_for_the_room_left_keeps_its_caret_in_view() {
    let wrapped = Lines::Several {
        wrap: TextWrap::Wrap,
        tab_key: TabKey::MovesFocus,
        enter_key: EnterKey::BreaksLine,
    };
    let mut page = page_with(0.0, || field(&"line\n".repeat(25), wrapped, 550.0));
    assert!(
        !caret_is_clear_of_the_keyboard(),
        "precondition: the last line stands where the keyboard comes up"
    );
    keyboard_comes_up(&mut page);
    assert!(caret_is_clear_of_the_keyboard());
}

/// A page drawn to the edges of the screen keeps its whole view under the keyboard, and still shows what is typed above it.
#[test]
fn a_page_drawn_to_the_edges_shows_the_field_above_the_keyboard_too() {
    let mut page = ScrollPage::new(content_with(500.0, one_line)).unwrap();
    draw(&mut page);
    keyboard_comes_up(&mut page);
    assert!(caret_is_clear_of_the_keyboard());
}

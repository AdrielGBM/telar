use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{
    AccessAction, AccessId, Delivery, Event, Ime, PointerButton, PointerSource, ScrollDelta,
};
use reactive_core::signal;
use renderer_core::{Color, TextKind, TextStyle};
use ui_tree::Component;

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::input::Input;
use crate::layout_item::LayoutItem;
use crate::scroll_area::LayoutScrollArea;
use crate::{EnterKey, Lines, TabKey, focus};
use renderer_core::TextWrap;

fn style() -> TextStyle {
    TextStyle::new(14.0, Color::BLACK)
}

fn field(initial: &str) -> Input {
    Input::new(
        signal(initial.to_string()),
        Lines::One,
        LayoutStyle::new().width(200.0).height(20.0),
        style,
    )
    .unwrap()
}

fn spacer(height: f32) -> Box<dyn LayoutItem> {
    Box::new(Container::new(LayoutStyle::new().width(200.0).height(height), vec![]).unwrap())
}

/// How far below the top of its box a 20px field of [`style`] draws its line.
fn line_top() -> f32 {
    fn top_of(node: &ui_tree::RenderNode) -> Option<f32> {
        match node {
            ui_tree::RenderNode::Primitive(renderer_core::DrawCommand::Text { rect, .. }) => {
                Some(rect.y)
            }
            ui_tree::RenderNode::Transform { matrix, children } => {
                children.iter().find_map(top_of).map(|y| y + matrix.f)
            }
            ui_tree::RenderNode::Group { children }
            | ui_tree::RenderNode::Element { children, .. }
            | ui_tree::RenderNode::Clip { children, .. }
            | ui_tree::RenderNode::Layer { children, .. } => children.iter().find_map(top_of),
            _ => None,
        }
    }
    let input = field("hello");
    lay_out(&input);
    top_of(&input.view()).expect("the field draws its line")
}

fn lay_out(root: &impl LayoutItem) {
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
}

#[test]
fn no_field_holding_the_keyboard_reports_nothing() {
    reset_layout_runtime();
    let input = field("hello");
    let root = Container::new(LayoutStyle::new().width(400.0), vec![Box::new(input)]).unwrap();
    lay_out(&root);
    root.view();
    assert_eq!(peek_ime_target(), None);
}

#[test]
fn the_focused_field_reports_its_caret_where_the_surface_draws_it() {
    reset_layout_runtime();
    let input = field("hello");
    let id = input.focus_id();
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0),
        vec![spacer(30.0), Box::new(input)],
    )
    .unwrap();
    lay_out(&root);
    focus::request(id);
    root.view();
    let reported = peek_ime_target().expect("a field holds the keyboard");
    assert_eq!(reported.caret.y, 30.0 + line_top());
    assert!(reported.caret.x > 0.0, "after the word: {reported:?}");
    assert!(!reported.secret);

    focus::clear();
    root.view();
    assert_eq!(
        peek_ime_target(),
        None,
        "a field that let the keyboard go says nothing"
    );
}

#[test]
fn a_masked_field_asks_for_a_secret_entry() {
    reset_layout_runtime();
    let input = field("pin").secret();
    let id = input.focus_id();
    let root = Container::new(LayoutStyle::new().width(400.0), vec![Box::new(input)]).unwrap();
    lay_out(&root);
    focus::request(id);
    root.view();
    assert!(peek_ime_target().expect("focused").secret);
}

#[test]
fn a_scroll_moves_the_reported_caret_without_the_field_drawing_again() {
    reset_layout_runtime();
    let offset = (signal(0.0f32), signal(0.0f32));
    let input = field("");
    let id = input.focus_id();
    let rows: Vec<Box<dyn LayoutItem>> = vec![spacer(150.0), Box::new(input)];
    let scroll = LayoutScrollArea::new_keeping(
        LayoutStyle::new().width(300.0).height(200.0),
        offset,
        move |_| {
            Ok(
                Box::new(Container::new(LayoutStyle::new().flex_column(), rows)?)
                    as Box<dyn LayoutItem>,
            )
        },
    )
    .unwrap();
    lay_out(&scroll);
    focus::request(id);
    scroll.view();
    let top = line_top();
    assert_eq!(peek_ime_target().expect("focused").caret.y, 150.0 + top);
    offset.1.set(100.0);
    assert_eq!(peek_ime_target().expect("focused").caret.y, 50.0 + top);
}

fn finger(at: f32, down: bool) -> Event {
    let (x, y) = (20.0, f64::from(at));
    let (button, source) = (PointerButton::Primary, PointerSource::Touch { id: 1 });
    match down {
        true => Event::PointerPressed {
            x,
            y,
            button,
            source,
            count: None,
        },
        false => Event::PointerReleased {
            x,
            y,
            button,
            source,
            delivery: Delivery::Direct,
        },
    }
}

/// Hands `event` over as a runner does, redrawing what it changed once the widgets are done with it.
fn hand(page: &mut LayoutScrollArea, event: Event) {
    reactive_core::batch(|| page.on_event(&event));
}

fn asks_of(view: &impl Component) -> u32 {
    view.view();
    peek_ime_target().expect("a field holds the keyboard").asks
}

/// A tap on the field that already takes text asks for the on-screen keyboard, which the person may have put away; the finger that scrolls the page from that field asks for nothing.
#[test]
fn a_tap_on_the_field_that_holds_the_keyboard_asks_for_it_again_and_a_scroll_does_not() {
    reset_layout_runtime();
    let input = field("hello");
    let id = input.focus_id();
    let content = Container::new(
        LayoutStyle::new().flex_column(),
        vec![Box::new(input), spacer(900.0)],
    )
    .unwrap();
    let mut page = LayoutScrollArea::new(
        LayoutStyle::new().width(300.0).height(200.0),
        Box::new(content),
    )
    .unwrap();
    lay_out(&page);
    focus::request(id);
    let before = asks_of(&page);

    hand(&mut page, finger(10.0, true));
    assert_eq!(asks_of(&page), before, "the press may yet be a scroll");
    hand(
        &mut page,
        Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -40.0 },
            x: 20.0,
            y: 10.0,
            delivery: Delivery::Direct,
        },
    );
    hand(&mut page, finger(10.0, false));
    assert_eq!(asks_of(&page), before, "a scroll is no tap on the field");

    hand(
        &mut page,
        Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: 400.0 },
            x: 20.0,
            y: 10.0,
            delivery: Delivery::Direct,
        },
    );
    hand(&mut page, finger(10.0, true));
    hand(&mut page, finger(10.0, false));
    assert_ne!(asks_of(&page), before, "a tap asks");
}

/// A reader has no finger to tap the field with: activating it is how its person asks.
#[test]
fn a_reader_activating_the_field_that_holds_the_keyboard_asks_for_it_again() {
    reset_layout_runtime();
    let input = field("hello");
    let id = input.focus_id();
    lay_out(&input);
    focus::request(id);
    let before = asks_of(&input);
    crate::accessibility::perform_action(AccessId::own(id), AccessAction::Activate, |_| {});
    assert_ne!(asks_of(&input), before);
}

#[test]
fn a_wrapped_area_reports_the_row_its_caret_is_on() {
    reset_layout_runtime();
    let area = Input::new(
        signal("one two three four five six seven".to_string()),
        Lines::Several {
            wrap: TextWrap::Wrap,
            tab_key: TabKey::MovesFocus,
            enter_key: EnterKey::BreaksLine,
        },
        LayoutStyle::new().width(60.0),
        style,
    )
    .unwrap();
    let id = area.focus_id();
    let root = Container::new(LayoutStyle::new().width(60.0), vec![Box::new(area)]).unwrap();
    lay_out(&root);
    focus::request(id);
    root.view();
    let line = crate::text_metrics::line_box(&style());
    let caret = peek_ime_target().expect("focused").caret;
    assert!(
        caret.y >= line,
        "the end of the text is below the first row: {caret:?}"
    );
    assert_eq!(caret.height, line);
}

/// The platform is told what kind of text the field that holds the keyboard takes, whether it is secret and whether it holds several lines, so it raises the keyboard that fits and lets its Enter break a line.
#[test]
fn the_platform_is_told_the_kind_of_text_and_the_lines_a_field_takes() {
    reset_layout_runtime();
    let input = field("").text_kind(TextKind::Phone).secret();
    let id = input.focus_id();
    lay_out(&input);
    focus::request(id);
    input.view();
    let told = peek_ime_target().expect("focused");
    assert_eq!(
        (told.kind, told.secret, told.multiline),
        (TextKind::Phone, true, false)
    );
}

#[test]
fn the_platform_is_told_an_area_holds_several_lines() {
    reset_layout_runtime();
    let area = Input::new(
        signal(String::new()),
        Lines::Several {
            wrap: TextWrap::Wrap,
            tab_key: TabKey::MovesFocus,
            enter_key: EnterKey::Submits,
        },
        LayoutStyle::new().width(200.0),
        style,
    )
    .unwrap();
    let id = area.focus_id();
    lay_out(&area);
    focus::request(id);
    area.view();
    let told = peek_ime_target().expect("focused");
    assert_eq!((told.kind, told.multiline), (TextKind::Text, true));
}

#[test]
fn the_reported_caret_follows_the_composition() {
    reset_layout_runtime();
    let mut input = field("ab");
    let id = input.focus_id();
    lay_out(&input);
    focus::request(id);
    input.view();
    let before = peek_ime_target().expect("focused").caret.x;
    input.on_event(&Event::Ime(Ime::preedit("かな", Some((6, 6)))));
    input.view();
    let after = peek_ime_target().expect("focused").caret.x;
    assert!(after > before, "{after} after {before}");
}

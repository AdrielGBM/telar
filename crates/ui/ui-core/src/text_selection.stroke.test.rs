use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use layout_core::{LayoutStyle, NodeId};
use platform_core::{
    Delivery, DocumentSelection, Event, Key, NamedKey, PointerButton, PointerSource, TextPlace,
};
use reactive_core::{advance_clock, fire_timers, signal};
use renderer_core::{Color, ElementId, RectStyle, Role};
use theme_core::use_theme_tokens;

use super::Selectable;
use super::tests::{
    FINGER, Page, block, column, end_of, first_word_of, fresh, paragraph, start_of, style,
};
use crate::container::Container;
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::LayoutScrollArea;
use crate::styled_container::StyledContainer;
use crate::text::Text;
use crate::{Press, focus};

const MOUSE: PointerSource = PointerSource::Mouse;
const PAD: f32 = 20.0;

/// What a box around selectable text was told of the strokes on it.
#[derive(Clone, Default)]
struct Heard {
    presses: Rc<Cell<u32>>,
    drags: Rc<Cell<u32>>,
    ends: Rc<Cell<u32>>,
}

fn count(cell: &Rc<Cell<u32>>) -> impl Fn() + 'static {
    let cell = Rc::clone(cell);
    move || cell.set(cell.get() + 1)
}

impl Heard {
    fn pressed(&self) -> impl Fn(Press) + 'static {
        let count = count(&self.presses);
        move |_| count()
    }

    fn dragged(&self) -> impl Fn(f32, f32) + 'static {
        let count = count(&self.drags);
        move |_, _| count()
    }
}

/// A box with room round `children`.
fn padded(children: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    let layout = LayoutStyle::new().flex_column().width(300.0).pad(PAD);
    StyledContainer::new(layout, |_| RectStyle::default(), children).unwrap()
}

/// A page of one selectable paragraph, `words`, in a box `answering` strokes.
fn page_around(
    words: &'static str,
    answering: impl FnOnce(StyledContainer) -> StyledContainer,
) -> (Page, NodeId) {
    fresh();
    let (words, node) = paragraph(words);
    let around = answering(padded(vec![box_item(block(vec![words]))]));
    (Page::new(column(vec![box_item(around)])), node)
}

/// A card that is pressed as a whole and says so in `heard`, holding one selectable paragraph.
fn card(words: &'static str) -> (Page, NodeId, Heard) {
    let heard = Heard::default();
    let (page, node) = page_around(words, |around| around.on_press(heard.pressed()));
    (page, node, heard)
}

/// A box that is dragged once a stroke travels `threshold`, and says so in `heard`, holding one selectable paragraph.
fn draggable(words: &'static str, threshold: f32) -> (Page, NodeId, Heard) {
    let heard = Heard::default();
    let (page, node) = page_around(words, |around| {
        let ended = count(&heard.ends);
        around
            .drag_threshold(threshold)
            .on_drag(heard.dragged())
            .on_drag_end(move |_, _| ended())
    });
    (page, node, heard)
}

/// Long enough that the next press is no second one of a double press.
fn pause() {
    advance_clock(Duration::from_secs(2));
}

fn right_of((x, y): (f32, f32), by: f32) -> (f32, f32) {
    (x + by, y)
}

#[test]
fn a_mouse_stroke_on_the_text_of_a_draggable_box_selects_and_drags_nothing() {
    let (mut page, node, heard) = draggable("Some words here", 4.0);

    page.drag(start_of(node), end_of(node));

    assert_eq!(page.copied().as_deref(), Some("Some words here"));
    assert_eq!(heard.drags.get(), 0);
    assert_eq!(heard.ends.get(), 0);
}

#[test]
fn a_mouse_press_on_text_does_not_begin_the_drag_of_a_box_dragged_from_the_press() {
    let (mut page, node, heard) = draggable("Some words here", 0.0);

    page.drag(start_of(node), end_of(node));

    assert_eq!(page.copied().as_deref(), Some("Some words here"));
    assert_eq!(heard.drags.get(), 0);
    assert_eq!(heard.ends.get(), 0);
}

#[test]
fn a_mouse_stroke_from_outside_the_text_drags_the_box_and_selects_nothing() {
    let (mut page, node, heard) = draggable("Some words here", 4.0);
    let (x, y) = start_of(node);
    let beside = (x - PAD / 2.0, y);

    page.drag(beside, end_of(node));

    assert!(heard.drags.get() > 0);
    assert_eq!(heard.ends.get(), 1);
    assert_eq!(page.copied(), None);
}

#[test]
fn a_mouse_stroke_on_selectable_text_does_not_scroll_an_area_the_mouse_drags() {
    fresh();
    let (words, node) = paragraph("Some words here");
    let (below, _) = paragraph("Far below");
    let tall = StyledContainer::new(
        LayoutStyle::new().flex_column().width(900.0).height(900.0),
        |_| RectStyle::default(),
        vec![box_item(block(vec![words, below]))],
    )
    .unwrap();
    let area = LayoutScrollArea::new(
        LayoutStyle::new().width(300.0).height(100.0),
        box_item(tall),
    )
    .unwrap()
    .drag_scrolls();
    let mut page = Page::new(area);
    let before = start_of(node);

    let clear_of_the_bar = right_of(end_of(node), -PAD);
    page.drag(clear_of_the_bar, before);

    assert_eq!(page.copied().as_deref(), Some("Some words here"));
    assert_eq!(start_of(node), before);
}

#[test]
fn a_stroke_that_selects_a_letter_or_two_presses_nothing() {
    let (mut page, node, heard) = card("Some words here");
    let from = start_of(node);

    page.drag(from, right_of(from, platform_core::TAP_SLOP - 1.0));

    assert!(page.copied().is_some());
    assert_eq!(heard.presses.get(), 0);
}

#[test]
fn a_click_that_selects_nothing_is_the_press_of_the_box() {
    let (mut page, node, heard) = card("Some words here");

    page.click(first_word_of(node));

    assert_eq!(heard.presses.get(), 1);
    assert_eq!(page.copied(), None);
}

#[test]
fn the_second_click_of_two_selects_a_word_and_is_no_press_and_no_double_press() {
    let heard = Heard::default();
    let doubled = Rc::new(Cell::new(0));
    let (mut page, node) = page_around("Selectable words", |around| {
        around
            .on_press(heard.pressed())
            .on_double_press(count(&doubled))
    });

    page.clicks(first_word_of(node), 2);

    assert_eq!(page.copied().as_deref(), Some("Selectable"));
    assert_eq!(
        heard.presses.get(),
        1,
        "the first click, which selected nothing"
    );
    assert_eq!(doubled.get(), 0);
}

#[test]
fn a_click_that_lets_go_of_what_was_selected_in_that_text_does_only_that() {
    let (mut page, node, heard) = card("Some words here");
    page.drag(start_of(node), end_of(node));

    pause();
    page.click(first_word_of(node));
    assert_eq!(page.copied(), None);
    assert_eq!(heard.presses.get(), 0);

    pause();
    page.click(first_word_of(node));
    assert_eq!(heard.presses.get(), 1, "with nothing left to let go of");
}

#[test]
fn a_click_on_text_presses_its_box_whatever_is_selected_in_another_block() {
    fresh();
    let heard = Heard::default();
    let (above, above_node) = paragraph("Above it");
    let (words, node) = paragraph("Some words");
    let card = padded(vec![box_item(block(vec![words]))]).on_press(heard.pressed());
    let mut page = Page::new(column(vec![box_item(block(vec![above])), box_item(card)]));
    page.drag(start_of(above_node), end_of(above_node));
    assert_eq!(page.copied().as_deref(), Some("Above it"));

    page.click(first_word_of(node));

    assert_eq!(heard.presses.get(), 1);
    assert_eq!(page.copied(), None);
}

#[test]
fn a_shift_click_that_stretches_the_selection_presses_nothing() {
    let (mut page, node, heard) = card("Some words here");
    page.click(start_of(node));
    assert_eq!(heard.presses.get(), 1);

    page.shift_click(end_of(node));

    assert_eq!(page.copied().as_deref(), Some("Some words here"));
    assert_eq!(heard.presses.get(), 1);
}

#[test]
fn a_box_is_drawn_pressed_only_until_the_stroke_on_it_selects() {
    let pressed_fill = Color::from_rgb_u8(200, 0, 0);
    let (mut page, node) = page_around("Some words here", |around| {
        around
            .on_press(|_| {})
            .active_style(move |_| RectStyle::filled(pressed_fill, 0.0))
    });

    page.press(start_of(node), MOUSE);
    assert_eq!(page.filled_with(pressed_fill), 1);

    page.move_to(end_of(node));
    assert_eq!(page.filled_with(pressed_fill), 0);
}

#[test]
fn a_finger_drags_the_box_by_its_text_until_a_long_press_selects() {
    let (mut page, node, heard) = draggable("Some words here", 4.0);
    let at = first_word_of(node);

    page.press(at, FINGER);
    page.move_finger(right_of(at, 30.0));
    page.release(right_of(at, 30.0), FINGER);
    assert!(heard.drags.get() > 0);
    assert_eq!(page.copied(), None);

    let before = heard.drags.get();
    page.press(at, FINGER);
    advance_clock(use_theme_tokens().motion_long_press());
    fire_timers();
    page.move_finger(right_of(at, 30.0));
    page.release(right_of(at, 30.0), FINGER);
    assert_eq!(
        heard.drags.get(),
        before,
        "the finger that selected drags nothing"
    );
    assert_eq!(page.copied().as_deref(), Some("Some"));
}

#[test]
fn a_box_already_dragged_from_the_press_is_let_go_as_the_finger_held_on_it_selects() {
    let (mut page, node, heard) = draggable("Some words here", 0.0);
    let at = first_word_of(node);

    page.press(at, FINGER);
    let begun = heard.drags.get();
    advance_clock(use_theme_tokens().motion_long_press());
    fire_timers();
    page.move_finger(right_of(at, 30.0));
    page.release(right_of(at, 30.0), FINGER);

    assert_eq!(heard.drags.get(), begun);
    assert_eq!(heard.ends.get(), 1);
}

#[test]
fn a_tap_that_lets_go_of_what_was_selected_in_that_text_does_only_that() {
    let (mut page, node, heard) = card("Hold here please");
    let at = first_word_of(node);
    page.hold_finger(at);
    assert_eq!(page.copied().as_deref(), Some("Hold"));
    assert_eq!(heard.presses.get(), 0);

    page.press(at, FINGER);
    page.release(at, FINGER);
    assert_eq!(page.copied(), None);
    assert_eq!(heard.presses.get(), 0);

    page.press(at, FINGER);
    page.release(at, FINGER);
    assert_eq!(heard.presses.get(), 1);
}

#[test]
fn a_finger_drags_the_box_by_its_text_though_some_of_it_is_selected() {
    let (mut page, node, heard) = draggable("Hold here please", 4.0);
    let at = first_word_of(node);
    page.hold_finger(at);

    page.press(at, FINGER);
    page.move_finger(right_of(at, 30.0));
    page.release(right_of(at, 30.0), FINGER);

    assert!(heard.drags.get() > 0);
}

#[test]
fn the_keyboard_presses_a_box_whose_text_is_selected() {
    let heard = Heard::default();
    let id = signal(None);
    let (mut page, node) = page_around("Some words here", |around| {
        let around = around.stop(focus::Role::Button).on_press(heard.pressed());
        id.set(around.focus_id());
        around
    });
    page.drag(start_of(node), end_of(node));
    focus::request(id.get().expect("the card is a stop"));

    page.key(Key::Named(NamedKey::Enter), Default::default());

    assert_eq!(heard.presses.get(), 1);
    assert_eq!(page.copied().as_deref(), Some("Some words here"));
}

#[test]
fn another_button_drags_the_box_after_a_stroke_that_selected() {
    let heard = Heard::default();
    let (mut page, node) = page_around("Some words here", |around| {
        around
            .on_drag(heard.dragged())
            .drag_button(PointerButton::Secondary)
    });
    page.drag(start_of(node), end_of(node));
    assert_eq!(heard.drags.get(), 0);

    let (x, y) = first_word_of(node);
    page.send(Event::PointerPressed {
        x: x.into(),
        y: y.into(),
        button: PointerButton::Secondary,
        source: MOUSE,
        count: None,
    });
    page.move_to(right_of((x, y), 30.0));

    assert!(heard.drags.get() > 1, "a stroke of its own");
}

struct Restore(bool);

impl Drop for Restore {
    fn drop(&mut self) {
        ui_tree::set_element_capture(self.0);
    }
}

/// Runs `act` as on a surface whose document selects its text itself.
fn in_a_document(act: impl FnOnce()) {
    let _restore = Restore(ui_tree::set_element_capture(true));
    act();
}

/// The document reporting that it selected the first `bytes` of the paragraph on `node`, or nothing for none.
fn document_selected(node: NodeId, bytes: usize) {
    let place = |byte| TextPlace {
        box_id: ElementId(node.into()),
        byte: Some(byte),
    };
    let selection = (bytes > 0).then(|| DocumentSelection {
        start: place(0),
        end: place(bytes),
    });
    crate::follow_box_event(&Event::DocumentSelected { selection }, |_| {});
}

fn release_in_a_document(page: &mut Page, (x, y): (f32, f32)) {
    page.send(Event::PointerReleased {
        x: x.into(),
        y: y.into(),
        button: PointerButton::Primary,
        source: MOUSE,
        delivery: Delivery::Document,
    });
}

#[test]
fn a_stroke_a_document_selects_with_drags_and_presses_nothing() {
    in_a_document(|| {
        let heard = Heard::default();
        let (mut page, node) = page_around("Some words here", |around| {
            around.on_press(heard.pressed()).on_drag(heard.dragged())
        });
        let from = start_of(node);
        let to = right_of(from, platform_core::TAP_SLOP - 1.0);

        page.press(from, MOUSE);
        page.move_to(to);
        document_selected(node, 1);
        release_in_a_document(&mut page, to);

        assert_eq!(heard.drags.get(), 0);
        assert_eq!(heard.presses.get(), 0);
    });
}

#[test]
fn a_click_in_a_document_presses_the_box_unless_it_lets_a_selection_go_or_takes_a_word() {
    in_a_document(|| {
        let (mut page, node, heard) = card("Some words here");
        let at = first_word_of(node);
        let click = |page: &mut Page| {
            page.press(at, MOUSE);
            release_in_a_document(page, at);
        };

        document_selected(node, 4);
        click(&mut page);
        document_selected(node, 0);
        assert_eq!(heard.presses.get(), 0, "it let the selection go");

        pause();
        click(&mut page);
        assert_eq!(heard.presses.get(), 1);

        click(&mut page);
        assert_eq!(heard.presses.get(), 1, "the second of two selects a word");
    });
}

#[test]
fn a_finger_a_document_selects_a_word_under_drags_and_presses_nothing() {
    in_a_document(|| {
        let heard = Heard::default();
        let (mut page, node) = page_around("Some words here", |around| {
            around
                .on_press(heard.pressed())
                .drag_threshold(4.0)
                .on_drag(heard.dragged())
        });
        let at = first_word_of(node);

        page.press(at, FINGER);
        document_selected(node, 4);
        page.move_finger(right_of(at, 30.0));
        page.release(at, FINGER);

        assert_eq!(heard.drags.get(), 0);
        assert_eq!(heard.presses.get(), 0);
    });
}

#[test]
fn a_selection_a_document_holds_already_leaves_a_box_dragged_by_its_text() {
    in_a_document(|| {
        let (mut page, node, heard) = draggable("Some words here", 4.0);
        document_selected(node, 4);
        let at = first_word_of(node);

        page.press(at, FINGER);
        page.move_finger(right_of(at, 30.0));
        document_selected(node, 4);
        page.move_finger(right_of(at, 40.0));

        assert_eq!(heard.drags.get(), 2);
        assert_eq!(heard.ends.get(), 0);
    });
}

/// How many presses the box `around` makes of the text it is given hears of a stroke that selects a letter of that text, marked selectable by itself, then of the click that lets go of it.
fn strokes_on_a_text_marked_by_itself(
    around: impl FnOnce(Box<dyn LayoutItem>, &Heard) -> Box<dyn LayoutItem>,
    selects: impl Fn(NodeId, usize),
) -> u32 {
    fresh();
    let heard = Heard::default();
    let words = Text::new(|| "Some words here".to_string(), LayoutStyle::new(), style)
        .unwrap()
        .selectable(|| true);
    let node = words.layout_node();
    let card = around(box_item(words), &heard);
    let mut page = Page::new(column(vec![card]));
    let from = start_of(node);

    page.press(from, MOUSE);
    page.move_to(right_of(from, 9.0));
    selects(node, 1);
    page.release(right_of(from, 9.0), MOUSE);
    pause();
    page.click(first_word_of(node));
    heard.presses.get()
}

fn in_a_plain_box(words: Box<dyn LayoutItem>, heard: &Heard) -> Box<dyn LayoutItem> {
    let plain = Container::column(vec![words]).unwrap();
    box_item(plain.on_press(heard.pressed()))
}

fn in_a_button(words: Box<dyn LayoutItem>, heard: &Heard) -> Box<dyn LayoutItem> {
    let button = padded(vec![words]).on_press(heard.pressed());
    box_item(button.stop(Role::Button))
}

#[test]
fn a_text_in_a_plain_box_takes_the_strokes_that_select_it_and_let_go_of_it() {
    let presses = strokes_on_a_text_marked_by_itself(in_a_plain_box, |_, _| {});
    assert_eq!(presses, 0);
}

#[test]
fn a_text_in_a_button_takes_the_strokes_that_select_it_and_let_go_of_it() {
    let presses = strokes_on_a_text_marked_by_itself(in_a_button, |_, _| {});
    assert_eq!(presses, 0);
}

#[test]
fn a_text_in_a_plain_box_takes_its_strokes_where_a_document_selects_it() {
    in_a_document(|| {
        let presses = strokes_on_a_text_marked_by_itself(in_a_plain_box, document_selected);
        assert_eq!(presses, 0);
    });
}

#[test]
fn a_text_in_a_button_takes_its_strokes_where_a_document_selects_it() {
    in_a_document(|| {
        let presses = strokes_on_a_text_marked_by_itself(in_a_button, document_selected);
        assert_eq!(presses, 0);
    });
}

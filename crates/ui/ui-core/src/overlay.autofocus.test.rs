use layout_core::LayoutStyle;
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use reactive_core::signal;
use renderer_core::{Color, RectStyle, TextStyle};

use super::*;
use crate::context::reset_layout_runtime;
use crate::focus::{self, FocusId, Role};
use crate::{Accessible, Input, LayoutItem, Lines, StyledContainer};

fn stop() -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {})
}

fn around(children: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    StyledContainer::new(LayoutStyle::new(), |_r| RectStyle::default(), children).unwrap()
}

fn field() -> Input {
    Input::new(
        signal(String::new()),
        Lines::One,
        LayoutStyle::new().width(100.0).height(20.0),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap()
}

/// A modal overlay holding `children`, which hands the keyboard in as it opens.
fn opened(children: Vec<Box<dyn LayoutItem>>) -> Overlay {
    Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modal,
        PressAway::DismissesOnRelease,
        || Ok(children),
    )
    .unwrap()
}

fn id(item: &StyledContainer) -> FocusId {
    item.focus_id().expect("a stop")
}

/// A control marked to take the keyboard is where it lands, over the start a box around the others marks, as a deletion's Cancel is.
#[test]
fn a_box_marked_to_take_the_keyboard_wins_over_the_marked_start() {
    reset_layout_runtime();
    let delete = stop();
    let cancel = stop();
    let cancel_id = id(&cancel);
    let footer =
        around(vec![Box::new(delete), Box::new(cancel.autofocus(|| true))]).autofocus_fallback();
    let _overlay = opened(vec![Box::new(stop()), Box::new(footer)]);

    assert_eq!(focus::current(), Some(cancel_id));
}

/// A mark that reads false is passed over, and the keyboard lands where it would without it.
#[test]
fn a_mark_that_reads_false_is_passed_over() {
    reset_layout_runtime();
    let first = stop();
    let first_id = id(&first);
    let body = around(vec![Box::new(first)]).autofocus_fallback();
    let later = stop().autofocus(|| false);
    let _overlay = opened(vec![Box::new(body), Box::new(later)]);

    assert_eq!(focus::current(), Some(first_id));
}

/// The lower-ranked start is marked on any widget, as on the item a component returns, and the keyboard starts on the first control inside it over the ones before it.
#[test]
fn a_start_marked_on_a_plain_container_takes_the_keyboard_over_the_controls_before_it() {
    reset_layout_runtime();
    let later = stop();
    let later_id = id(&later);
    let body = crate::Container::new(LayoutStyle::new(), vec![Box::new(later)])
        .unwrap()
        .autofocus_fallback();
    let _overlay = opened(vec![Box::new(stop()), Box::new(body)]);

    assert_eq!(focus::current(), Some(later_id));
}

/// A box that takes focus itself, marked to take the keyboard, takes it, over the start marked inside it.
#[test]
fn a_marked_box_that_takes_focus_lands_the_keyboard_on_itself() {
    reset_layout_runtime();
    let body = around(vec![Box::new(stop())]).autofocus_fallback();
    let dialog = around(vec![Box::new(stop()), Box::new(body)]).takes_focus(Role::Dialog);
    let dialog_id = id(&dialog);
    let _overlay = opened(vec![Box::new(dialog.autofocus(|| true))]);

    assert_eq!(focus::current(), Some(dialog_id));
}

/// A control marked inside a box that is marked too wins over it, wherever it reads.
#[test]
fn a_mark_inside_another_wins_over_it() {
    reset_layout_runtime();
    let answer = stop();
    let answer_id = id(&answer);
    let footer = around(vec![Box::new(answer.autofocus(|| true))]);
    let dialog = around(vec![Box::new(stop()), Box::new(footer)]).takes_focus(Role::Dialog);
    let _overlay = opened(vec![Box::new(dialog.autofocus(|| true))]);

    assert_eq!(focus::current(), Some(answer_id));
}

/// Inside a marked box the keyboard lands as it would in the layer: on the first stop of a start marked within it, not on the first stop it holds.
#[test]
fn a_marked_box_lands_the_keyboard_where_it_starts_it() {
    reset_layout_runtime();
    let day = stop();
    let day_id = id(&day);
    let days = around(vec![Box::new(day)]).autofocus_fallback();
    let picker = around(vec![Box::new(stop()), Box::new(days)]);
    let _overlay = opened(vec![Box::new(stop()), Box::new(picker.autofocus(|| true))]);

    assert_eq!(focus::current(), Some(day_id));
}

fn tap() {
    let source = PointerSource::Touch { id: 1 };
    for event in [
        Event::PointerPressed {
            x: 0.0,
            y: 0.0,
            button: PointerButton::Primary,
            source: source.clone(),
            count: None,
        },
        Event::PointerReleased {
            x: 0.0,
            y: 0.0,
            button: PointerButton::Primary,
            source: source.clone(),
            delivery: Delivery::Direct,
        },
    ] {
        crate::observe_pointer(&event);
        crate::dispatch_overlays(&event);
    }
}

/// Opened by a finger, a layer that would start the keyboard on a text field gives it to the box that takes focus instead, so the on-screen keyboard does not rise unasked.
#[test]
fn a_finger_opening_a_dialog_lands_on_the_dialog_rather_than_on_its_field() {
    reset_layout_runtime();
    tap();
    let body = around(vec![Box::new(field())]).autofocus_fallback();
    let dialog = around(vec![Box::new(stop()), Box::new(body)]).takes_focus(Role::Dialog);
    let dialog_id = id(&dialog);
    let _overlay = opened(vec![Box::new(dialog)]);

    assert_eq!(focus::current(), Some(dialog_id));
}

/// A key pressed since the last tap is the keyboard's: the field takes it.
#[test]
fn a_dialog_opened_from_the_keyboard_after_a_tap_lands_on_its_field() {
    reset_layout_runtime();
    tap();
    focus::keyboard_took_over(&platform_core::Key::Named(platform_core::NamedKey::Enter));
    let typed = field();
    let field_id = typed.focus_id();
    let body = around(vec![Box::new(typed)]).autofocus_fallback();
    let dialog = around(vec![Box::new(stop()), Box::new(body)]).takes_focus(Role::Dialog);
    let _overlay = opened(vec![Box::new(dialog)]);
    assert_eq!(focus::current(), Some(field_id));
}

/// A field marked to take the keyboard takes it even opened by a finger: whoever marked it asked for the on-screen keyboard.
#[test]
fn a_marked_field_takes_the_keyboard_whatever_opened_it() {
    reset_layout_runtime();
    tap();
    let typed = field();
    let field_id = typed.focus_id();
    let dialog =
        around(vec![Box::new(Accessible::autofocus(typed, || true))]).takes_focus(Role::Dialog);
    let _overlay = opened(vec![Box::new(dialog)]);

    assert_eq!(focus::current(), Some(field_id));
}

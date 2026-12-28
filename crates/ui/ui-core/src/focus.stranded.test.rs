use std::cell::Cell;
use std::rc::Rc;

use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Delivery, Event, Key, ModifiersState, NamedKey};
use reactive_core::{RwSignal, batch, signal};
use renderer_core::{Color, RectStyle, TextStyle};
use ui_tree::ComponentList;

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::{Input, Lines};

fn stop() -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
}

fn id(control: &StyledContainer) -> FocusId {
    control.focus_id().expect("a stop")
}

fn page(children: Vec<Box<dyn LayoutItem>>) -> ComponentList {
    let page = Container::new(LayoutStyle::new().flex_column(), children).unwrap();
    compute_layout(
        page.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(800.0),
    )
    .unwrap();
    ComponentList::new(page)
}

/// Three buttons in a column, the middle one disabled while `off` reads true and holding the keyboard, with the ids of all three.
fn middle_of_three(off: RwSignal<bool>) -> (ComponentList, [FocusId; 3]) {
    reset_layout_runtime();
    clear();
    let (first, middle, last) = (stop(), stop().disabled(move || off.get()), stop());
    let ids = [id(&first), id(&middle), id(&last)];
    let tree = page(vec![box_item(first), box_item(middle), box_item(last)]);
    request(ids[1]);
    assert_eq!(current(), Some(ids[1]));
    (tree, ids)
}

fn press(key: Key) -> Event {
    Event::KeyPressed {
        key,
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

#[test]
fn a_control_disabled_under_the_keyboard_hears_no_more_keys() {
    reset_layout_runtime();
    clear();
    let off = signal(false);
    let heard = Rc::new(Cell::new(0));
    let keys = {
        let heard = Rc::clone(&heard);
        move |_: &Key| {
            heard.set(heard.get() + 1);
            true
        }
    };
    let control = stop().on_key(keys).disabled(move || off.get());
    let control_id = id(&control);
    let mut tree = page(vec![box_item(control)]);
    request(control_id);
    tree.on_event(&press(Key::Named(NamedKey::Enter)));
    assert_eq!(heard.get(), 1);

    off.set(true);
    tree.on_event(&press(Key::Named(NamedKey::Enter)));

    assert_eq!(heard.get(), 1);
    assert_eq!(current(), None);
}

#[test]
fn a_field_in_a_form_disabled_while_typing_takes_no_more_text() {
    reset_layout_runtime();
    clear();
    let (off, value) = (signal(false), signal(String::new()));
    let field = Input::new(
        value,
        Lines::One,
        LayoutStyle::new().width(100.0).height(20.0),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap();
    let form = StyledContainer::new(
        LayoutStyle::new(),
        |_| RectStyle::default(),
        vec![box_item(field)],
    )
    .unwrap()
    .disabled(move || off.get());
    let mut tree = page(vec![box_item(form)]);
    focus_next();
    tree.on_event(&press(Key::Char('a')));
    assert_eq!(value.peek(), "a");

    off.set(true);
    tree.on_event(&press(Key::Char('b')));

    assert_eq!(value.peek(), "a");
    assert_eq!(current(), None);
    assert!(
        !text_entry_focused(),
        "a shortcut on a letter is heard again"
    );
}

#[test]
fn a_reader_hears_a_control_disabled_under_the_keyboard_as_disabled_and_not_focused() {
    let off = signal(false);
    let (tree, [_, middle, _]) = middle_of_three(off);
    let heard = || {
        let nodes = crate::accessibility::snapshot(&tree.commands());
        let node = nodes
            .into_iter()
            .find(|node| node.id == Some(platform_core::AccessId::own(middle)));
        let node = node.expect("a disabled control is still there");
        (node.focused, node.enabled)
    };
    assert_eq!(heard(), (true, true));

    off.set(true);

    assert_eq!(heard(), (false, false));
}

#[test]
fn tab_goes_on_from_where_a_control_disabled_under_the_keyboard_stands() {
    let off = signal(false);
    let (_tree, [_, _, last]) = middle_of_three(off);

    off.set(true);
    focus_next();

    assert_eq!(current(), Some(last));
}

#[test]
fn shift_tab_goes_back_from_where_a_control_disabled_under_the_keyboard_stands() {
    let off = signal(false);
    let (_tree, [first, _, _]) = middle_of_three(off);

    off.set(true);
    focus_previous();

    assert_eq!(current(), Some(first));
}

#[test]
fn tab_goes_on_from_a_control_enabled_again_since() {
    let off = signal(false);
    let (_tree, [_, _, last]) = middle_of_three(off);

    off.set(true);
    off.set(false);
    assert_eq!(
        current(),
        None,
        "what let the keyboard go does not take it back"
    );
    focus_next();

    assert_eq!(current(), Some(last));
}

#[test]
fn a_press_on_nothing_starts_tab_over_from_the_top() {
    let off = signal(false);
    let (_tree, [first, _, _]) = middle_of_three(off);

    off.set(true);
    clear();
    focus_next();

    assert_eq!(current(), Some(first));
}

#[test]
fn a_disabled_control_is_given_no_focus_and_takes_it_from_no_other() {
    let off = signal(false);
    let (_tree, [first, middle, _]) = middle_of_three(off);
    request(first);
    off.set(true);

    request(middle);

    assert_eq!(current(), Some(first));
}

#[test]
fn a_control_asked_to_take_the_keyboard_as_it_is_enabled_takes_it() {
    let off = signal(false);
    let (_tree, [_, middle, _]) = middle_of_three(off);
    off.set(true);

    batch(|| {
        request(middle);
        off.set(false);
    });

    assert_eq!(current(), Some(middle));
}

#[test]
fn an_owner_that_moves_the_keyboard_on_as_the_control_is_disabled_has_the_last_word() {
    let off = signal(false);
    let (_tree, [first, middle, _]) = middle_of_three(off);
    effect(move || {
        if off.get() && is_focused(middle) {
            pass_to(first);
        }
    });

    off.set(true);

    assert_eq!(current(), Some(first));
}

#[test]
fn a_control_disabled_in_a_box_entered_from_around_it_hands_the_keyboard_back() {
    reset_layout_runtime();
    clear();
    let off = signal(false);
    let (around, inside) = (stop(), stop().disabled(move || off.get()));
    let (around_id, inside_id) = (id(&around), id(&inside));
    let entered = Container::new(LayoutStyle::new(), vec![box_item(inside)]).unwrap();
    mark_entered(entered.layout_node(), move || request(around_id));
    let _tree = page(vec![box_item(around), box_item(entered)]);
    request(inside_id);
    assert_eq!(current(), Some(inside_id));

    off.set(true);

    assert_eq!(current(), Some(around_id));
}

#[test]
fn tab_goes_on_from_where_a_control_hidden_under_the_keyboard_stands() {
    reset_layout_runtime();
    clear();
    let off = signal(false);
    let (first, middle, last) = (stop(), stop().inert(move || off.get()), stop());
    let (middle_id, last_id) = (id(&middle), id(&last));
    let _tree = page(vec![box_item(first), box_item(middle), box_item(last)]);
    request(middle_id);

    off.set(true);
    focus_next();

    assert_eq!(current(), Some(last_id));
}

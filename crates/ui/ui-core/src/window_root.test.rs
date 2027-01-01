use crate::Lines;
use layout_core::LayoutStyle;
use platform_core::{PointerButton, PointerSource};
use reactive_core::signal;
use renderer_core::{Color, TextStyle};

use super::*;
use crate::Input;
use crate::context::reset_layout_runtime;
use crate::focus;

fn press(at: (f64, f64)) -> Event {
    Event::PointerPressed {
        x: at.0,
        y: at.1,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

/// A field 100x20 in the top-left of a 400x300 window, holding the keyboard.
fn window_with_a_focused_field() -> WindowRoot {
    reset_layout_runtime();
    focus::clear();
    let field = Input::new(
        signal(String::new()),
        Lines::One,
        LayoutStyle::new().width(100.0).height(20.0),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap()
    .focus_when_built();
    let mut root = WindowRoot::new(crate::box_item(field));
    root.on_event(&Event::WindowResized {
        width: 400,
        height: 300,
    });
    assert!(focus::current().is_some(), "the field opens holding it");
    root
}

/// **A press that lands on nothing focusable takes the keyboard away.**
///
/// Focus was only ever *taken* — by a tap on a focusable, by Tab — so clicking away from a form left the field with the caret still in it, still eating the keys, and still answering «somebody is typing» to an application asking whether to run its shortcuts.
#[test]
fn a_press_on_nothing_lets_the_keyboard_go() {
    let mut root = window_with_a_focused_field();

    root.on_event(&press((300.0, 200.0)));

    assert!(focus::current().is_none(), "el clic fuera no soltó el foco");
}

/// A page is scrolled with a finger from wherever it lands, often with a field still being written in: only a finger that lifts where it landed is a tap away from it.
#[test]
fn a_finger_on_nothing_lets_the_keyboard_go_only_as_a_tap() {
    let finger = || PointerSource::Touch { id: 1 };
    let (x, y) = (300.0, 200.0);
    let button = PointerButton::Primary;
    let down = Event::PointerPressed {
        x,
        y,
        button,
        source: finger(),
        count: None,
    };
    let moved_to = |y: f64| Event::PointerMoved {
        x,
        y,
        source: finger(),
    };
    let lifted_at = |y: f64| Event::PointerReleased {
        x,
        y,
        button,
        source: finger(),
        delivery: platform_core::Delivery::Direct,
    };
    let mut root = window_with_a_focused_field();
    let held = focus::current();

    root.on_event(&down);
    root.on_event(&moved_to(y - 80.0));
    root.on_event(&moved_to(y));
    root.on_event(&lifted_at(y));
    assert_eq!(
        focus::current(),
        held,
        "a finger that scrolled and came back"
    );

    root.on_event(&down);
    assert_eq!(focus::current(), held, "one that may yet scroll");
    root.on_event(&lifted_at(y));
    assert!(focus::current().is_none(), "one that tapped");
}

/// And the other half, which is what keeps the rule from being a nuisance: a press that lands *on* the field leaves it exactly where it was.
#[test]
fn a_press_on_the_field_leaves_it_holding_the_keyboard() {
    let mut root = window_with_a_focused_field();
    let held = focus::current();

    root.on_event(&press((50.0, 10.0)));

    assert_eq!(focus::current(), held, "el clic dentro le quitó el foco");
}

fn tab(root: &mut WindowRoot, is_shift: bool) {
    let modifiers = platform_core::ModifiersState {
        is_shift,
        ..Default::default()
    };
    let key = platform_core::Key::Named(platform_core::NamedKey::Tab);
    root.on_event(&Event::KeyPressed(
        platform_core::KeyPress::typed(key).with_modifiers(modifiers),
    ));
}

fn button() -> Box<dyn crate::LayoutItem> {
    let button = crate::StyledContainer::new(
        LayoutStyle::new().width(100.0).height(20.0),
        |_| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(focus::Role::Button);
    crate::box_item(button)
}

/// What scrolls and takes the keyboard while it does, or is a control itself: a list whose rows its own cursor reaches.
fn scroller(control: Option<focus::Role>) -> Box<dyn crate::LayoutItem> {
    let style = LayoutStyle::new().width(100.0).height(40.0);
    let scroller = crate::LayoutScrollArea::new_with(style, |_| {
        let tall = LayoutStyle::new().width(50.0).height(400.0);
        Ok(crate::box_item(crate::Container::new(tall, vec![])?))
    })
    .unwrap();
    crate::box_item(match control {
        Some(role) => scroller.stop(role).on_key(|_: &platform_core::Key| false),
        None => scroller,
    })
}

/// Whatever holds the keyboard gives it up to Tab either way, a scroll area as much as a button: a person who cannot use a pointer is held nowhere.
#[test]
fn tab_leaves_a_scroll_area_as_it_leaves_a_button() {
    for control in [None, Some(focus::Role::Grid)] {
        reset_layout_runtime();
        focus::clear();
        let (mut root, _built) = crate::OwnedBuild::run(|| {
            let column = crate::Container::new(
                LayoutStyle::new().flex_column().width(400.0).height(300.0),
                vec![button(), scroller(control.clone()), button()],
            )
            .unwrap();
            WindowRoot::new(crate::box_item(column))
        });
        root.on_event(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        let mut stops = Vec::new();
        for is_shift in [false, false, false, true, true] {
            tab(&mut root, is_shift);
            stops.push(focus::current().expect("a control holds the keyboard"));
        }
        let [before, scrolled, after, back, first] = stops[..] else {
            unreachable!()
        };
        assert_ne!(scrolled, after, "Tab leaves {control:?}");
        assert_ne!(before, scrolled);
        assert_eq!((back, first), (scrolled, before), "and Shift+Tab goes back");
    }
}

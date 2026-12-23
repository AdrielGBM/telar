use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::testing::{named, play_motion, press, release, route, settle_motion};
use telar::{
    AccessNode, Accessible, Children, ComponentList, DrawCommand, NamedKey, PressAway, Role,
    RwSignal, Side, relayout_if_dirty, signal,
};

use super::drawer_swipe_test::{Hand, Pace, at, opened, swipe};
use crate::test_support::text_body;
use crate::{ButtonProps, DrawerProps, DrawerSnap, InitialFocus, button};

const QUARTER: DrawerSnap = DrawerSnap::Fraction(0.25);
const THREE_QUARTERS: DrawerSnap = DrawerSnap::Fraction(0.75);

fn reading(tree: &ComponentList) -> Vec<AccessNode> {
    relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
}

fn has_close(tree: &ComponentList) -> bool {
    reading(tree)
        .iter()
        .any(|node| node.role == Role::Button && node.name == "Close")
}

/// A press beside a drawer at the start of a 400 px window, on its scrim.
fn press_scrim(tree: &mut ComponentList) {
    route(tree, &press(390.0, 200.0));
    route(tree, &release(390.0, 200.0));
    relayout_if_dirty();
}

fn named_button(label: &'static str) -> Children {
    Children::one(move || button(ButtonProps::props().label(label).build()))
}

fn focused(tree: &ComponentList) -> Option<(Role, String)> {
    reading(tree)
        .into_iter()
        .find(|node| node.focused)
        .map(|node| (node.role, node.name))
}

/// A drawer told to leave its Close out draws none, and Escape and a press on the scrim still close it.
#[test]
fn a_drawer_without_its_close_still_closes_from_escape_and_the_scrim() {
    let open = signal(true);
    let closed = Rc::new(Cell::new(0));
    let mut tree = opened(
        DrawerProps::props().title("Filters").close_button(false).build(),
        text_body("Drawer body"),
        open,
        Rc::clone(&closed),
    );
    assert!(!has_close(&tree), "no Close is drawn");
    assert!(telar::dismiss_top(), "Escape reaches it");
    relayout_if_dirty();
    assert!(!open.get());

    open.set(true);
    relayout_if_dirty();
    settle_motion();
    press_scrim(&mut tree);
    assert!(!open.get(), "a press on the scrim closes it");
    assert_eq!(closed.get(), 2);
}

/// A drawer whose scrim holds stays open when the scrim is pressed, and Escape still closes it.
#[test]
fn a_drawer_whose_scrim_holds_stays_open_when_the_scrim_is_pressed() {
    let open = signal(true);
    let mut tree = opened(
        DrawerProps::props()
            .title("Filters")
            .press_away(PressAway::Holds)
            .build(),
        text_body("Drawer body"),
        open,
        Rc::new(Cell::new(0)),
    );
    assert!(has_close(&tree), "its Close is still drawn");
    press_scrim(&mut tree);
    assert!(open.get(), "the press left it open");
    assert!(telar::dismiss_top());
    relayout_if_dirty();
    assert!(!open.get(), "Escape closes it");
}

/// A drawer takes the keyboard onto the first control of its body, or onto its panel where it is told to.
#[test]
fn a_drawer_lands_the_keyboard_on_its_first_control_or_on_its_panel() {
    let tree = opened(
        DrawerProps::props().title("Filters").build(),
        named_button("Apply"),
        signal(true),
        Rc::new(Cell::new(0)),
    );
    assert_eq!(focused(&tree), Some((Role::Button, "Apply".into())));
    drop(tree);

    let tree = opened(
        DrawerProps::props()
            .title("Filters")
            .initial_focus(InitialFocus::Panel)
            .build(),
        named_button("Apply"),
        signal(true),
        Rc::new(Cell::new(0)),
    );
    assert_eq!(focused(&tree), Some((Role::Dialog, "Filters".into())));
}

/// A control marked `autofocus` takes the keyboard over the first control, and over the panel.
#[test]
fn a_control_marked_autofocus_takes_the_keyboard_as_the_drawer_opens() {
    for initial_focus in [InitialFocus::FirstControl, InitialFocus::Panel] {
        let tree = opened(
            DrawerProps::props()
                .title("Filters")
                .initial_focus(initial_focus)
                .footer(Children::new(|| {
                    Ok(vec![
                        button(ButtonProps::props().label("Reset").build())?,
                        button(ButtonProps::props().label("Done").build())?.autofocus(|| true),
                    ])
                }))
                .build(),
            named_button("Apply"),
            signal(true),
            Rc::new(Cell::new(0)),
        );
        assert_eq!(focused(&tree), Some((Role::Button, "Done".into())));
    }
}

/// `on_opened` runs once per opening, once the panel has crossed in, and not for an opening closed before it got there.
#[test]
fn a_drawer_tells_once_it_has_finished_opening() {
    let open = signal(false);
    let opened_count = Rc::new(Cell::new(0));
    let told = {
        let opened_count = Rc::clone(&opened_count);
        move || opened_count.set(opened_count.get() + 1)
    };
    let tree = opened(
        DrawerProps::props()
            .title("Filters")
            .on_opened(told)
            .build(),
        text_body("Drawer body"),
        open,
        Rc::new(Cell::new(0)),
    );
    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();
    play_motion(Duration::from_millis(16));
    relayout_if_dirty();
    assert_eq!(opened_count.get(), 0, "still crossing in");
    settle_motion();
    relayout_if_dirty();
    assert_eq!(opened_count.get(), 1, "crossed in");

    open.set(false);
    relayout_if_dirty();
    settle_motion();
    open.set(true);
    relayout_if_dirty();
    play_motion(Duration::from_millis(16));
    open.set(false);
    relayout_if_dirty();
    settle_motion();
    assert_eq!(opened_count.get(), 1, "closed before it got there");
}

fn below(
    snapped: RwSignal<usize>,
    on_snapped_change: impl Fn(usize) + 'static,
) -> telar::testing::Scoped<ComponentList> {
    opened(
        DrawerProps::props()
            .title("Layers")
            .side(Side::Below)
            .snaps(vec![QUARTER, THREE_QUARTERS])
            .snapped(snapped)
            .on_snapped_change(on_snapped_change)
            .handle(true)
            .build(),
        text_body("Drawer body"),
        signal(true),
        Rc::new(Cell::new(0)),
    )
}

/// How much of the window the drawer covers, as its handle reads it out of 100.
fn covers(tree: &ComponentList) -> f64 {
    reading(tree)
        .into_iter()
        .find(|node| node.role == Role::Splitter)
        .and_then(|node| node.value)
        .as_ref()
        .and_then(telar::Value::reading)
        .expect("the handle holds a value")
        .now()
}

/// The place a drawer rests at is bound both ways: it opens at the one bound, moves to one written there without telling `on_snapped_change`, and writes the one the person moves it to, telling `on_snapped_change`.
#[test]
fn the_place_a_drawer_rests_at_is_bound_both_ways() {
    let snapped = signal(1);
    let told: Rc<std::cell::RefCell<Vec<usize>>> = Rc::default();
    let mut tree = {
        let told = Rc::clone(&told);
        below(snapped, move |at| told.borrow_mut().push(at))
    };
    assert_eq!(covers(&tree), 75.0, "it opens at the place bound");

    snapped.set(0);
    relayout_if_dirty();
    settle_motion();
    assert_eq!(covers(&tree), 25.0, "it moves to the place written");
    assert!(told.borrow().is_empty(), "which the person did not choose");

    route(&mut tree, &named(NamedKey::Tab));
    route(&mut tree, &named(NamedKey::ArrowUp));
    relayout_if_dirty();
    settle_motion();
    assert_eq!(covers(&tree), 75.0);
    assert_eq!(snapped.get(), 1, "the handle wrote where it rests");
    assert_eq!(*told.borrow(), [1]);

    let from = at(&tree, "Filters");
    swipe(&mut tree, Hand::Mouse, from, (0.0, 150.0), Pace::Slow);
    settle_motion();
    assert_eq!(snapped.get(), 0, "a swipe wrote where it rests");
    assert_eq!(*told.borrow(), [1, 0]);

    snapped.set(9);
    relayout_if_dirty();
    settle_motion();
    assert_eq!(covers(&tree), 75.0, "one past the last is the last");
}

/// How opaque the scrim is drawn, through every layer around it.
fn scrim_opacity(tree: &ComponentList) -> f32 {
    relayout_if_dirty();
    let scrim = Some(crate::shared::overlay().into());
    let mut layers: Vec<f32> = Vec::new();
    for command in tree.commands().iter() {
        match command {
            DrawCommand::PushLayer { opacity, .. } => layers.push(*opacity),
            DrawCommand::PopLayer => {
                layers.pop();
            }
            DrawCommand::Rect { style, .. } if style.fill == scrim => {
                return layers.iter().product();
            }
            _ => {}
        }
    }
    0.0
}

/// The scrim dims the page as far as the panel is open: fully at the place showing the most, less at one showing less, and less again as the panel is dragged toward its edge.
#[test]
fn the_scrim_follows_how_far_the_drawer_is_open() {
    let snapped = signal(1);
    let mut tree = below(snapped, |_| {});
    let fullest = scrim_opacity(&tree);
    assert_eq!(fullest, 1.0, "at the place showing the most");

    snapped.set(0);
    relayout_if_dirty();
    settle_motion();
    let lower = scrim_opacity(&tree);
    assert!(
        lower < fullest && lower > 0.0,
        "lighter at a lower place: {lower}"
    );

    let from = at(&tree, "Filters");
    super::drawer_swipe_test::hold(&mut tree, Hand::Mouse, from, (0.0, 40.0), Pace::Slow);
    let dragged = scrim_opacity(&tree);
    assert!(
        dragged < lower,
        "lighter still as it is dragged away: {dragged}"
    );
}

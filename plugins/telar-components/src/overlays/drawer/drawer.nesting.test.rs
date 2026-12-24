use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{named, press, release, route, settle_motion};
use telar::{
    AccessNode, Children, ComponentList, DrawCommand, NamedKey, Role, RwSignal, Side,
    relayout_if_dirty, signal,
};

use super::drawer_swipe_test::opened;
use crate::{ButtonProps, DrawerProps, button, drawer};

/// A drawer at the start titled "Filters" holding a "More" button that opens a drawer at the end titled "Details", itself holding an "Apply" button, the two bound to `outer` and `inner`.
fn nested(outer: RwSignal<bool>, inner: RwSignal<bool>) -> telar::testing::Scoped<ComponentList> {
    let body = Children::new(move || {
        let more = button(
            ButtonProps::props()
                .label("More")
                .on_press(move |_| inner.set(true))
                .build(),
        )?;
        let apply = Children::one(|| button(ButtonProps::props().label("Apply").build()));
        let details = drawer(
            DrawerProps::props()
                .control(inner)
                .side(Side::End)
                .title("Details")
                .children(apply)
                .build(),
        )?;
        Ok(vec![more, details])
    });
    opened(
        DrawerProps::props()
            .title("Layers")
            .side(Side::Start)
            .build(),
        body,
        outer,
        Rc::new(Cell::new(0)),
    )
}

fn read(tree: &ComponentList) -> Vec<AccessNode> {
    relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
}

fn node<'a>(nodes: &'a [AccessNode], role: Role, name: &str) -> &'a AccessNode {
    nodes
        .iter()
        .find(|node| node.role == role && node.name == name)
        .unwrap_or_else(|| panic!("no {role:?} {name:?}"))
}

/// Where among the drawn commands `text` is drawn first, later meaning on top.
fn drawn_at(tree: &ComponentList, text: &str) -> Option<usize> {
    relayout_if_dirty();
    tree.commands().iter().position(
        |command| matches!(command, DrawCommand::Text { text: drawn, .. } if &**drawn == text),
    )
}

fn key(tree: &mut ComponentList, key: NamedKey) {
    route(tree, &named(key));
    relayout_if_dirty();
    let _ = tree.commands();
}

fn focused_name(tree: &ComponentList) -> Option<String> {
    read(tree)
        .into_iter()
        .find(|node| node.focused)
        .map(|node| node.name)
}

/// Opens the inner drawer from the keyboard, the way someone reaching "More" by Tab does.
fn open_inner(tree: &mut ComponentList, inner: RwSignal<bool>) {
    for _ in 0..4 {
        if focused_name(tree).as_deref() == Some("More") {
            break;
        }
        key(tree, NamedKey::Tab);
    }
    assert_eq!(focused_name(tree).as_deref(), Some("More"));
    key(tree, NamedKey::Enter);
    settle_motion();
    assert!(inner.get(), "More opens the inner drawer");
}

#[test]
fn a_drawer_opened_inside_another_is_drawn_over_it_and_holds_the_keyboard() {
    let (outer, inner) = (signal(true), signal(false));
    let mut tree = nested(outer, inner);
    open_inner(&mut tree, inner);

    let (filters, details) = (drawn_at(&tree, "Filters"), drawn_at(&tree, "Details"));
    assert!(
        filters < details,
        "the inner drawer is drawn after, over, the outer one: {filters:?} {details:?}"
    );
    let nodes = read(&tree);
    let dialog = node(&nodes, Role::Dialog, "Details");
    let focused = nodes.iter().position(|node| node.focused).expect("focus");
    let mut up = Some(focused);
    while let Some(at) = up.filter(|&at| !std::ptr::eq(&nodes[at], dialog)) {
        up = nodes[at].parent;
    }
    assert!(up.is_some(), "the keyboard is inside the inner drawer");

    for _ in 0..6 {
        key(&mut tree, NamedKey::Tab);
        let nodes = read(&tree);
        let focused = nodes.iter().find(|node| node.focused).expect("focus");
        assert_ne!(focused.name, "More", "Tab stays inside the inner drawer");
    }
}

#[test]
fn escape_puts_away_only_the_inner_drawer_and_hands_the_keyboard_back_inside_the_outer() {
    let (outer, inner) = (signal(true), signal(false));
    let mut tree = nested(outer, inner);
    open_inner(&mut tree, inner);

    key(&mut tree, NamedKey::Escape);
    settle_motion();
    assert!(!inner.get(), "the inner drawer is put away");
    assert!(outer.get(), "the outer one stays");
    assert_eq!(drawn_at(&tree, "Details"), None);
    assert_eq!(
        focused_name(&tree).as_deref(),
        Some("More"),
        "back on what opened it"
    );

    key(&mut tree, NamedKey::Escape);
    assert!(!outer.get(), "a second Escape puts the outer one away");
}

#[test]
fn a_press_on_the_inner_drawer_reaches_it_and_not_the_outer_one_below() {
    let (outer, inner) = (signal(true), signal(false));
    let mut tree = nested(outer, inner);
    let filters = node(&read(&tree), Role::Dialog, "Filters").rect;
    open_inner(&mut tree, inner);
    let nodes = read(&tree);
    assert!(
        nodes.iter().all(|node| node.name != "Filters"),
        "a reader is kept to the inner drawer while it is open"
    );
    let apply = node(&nodes, Role::Button, "Apply").rect;
    let (x, y) = (apply.x + apply.width / 2.0, apply.y + apply.height / 2.0);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    relayout_if_dirty();
    assert!(
        inner.get() && outer.get(),
        "a press inside the inner drawer puts nothing away"
    );

    let details = node(&nodes, Role::Dialog, "Details").rect;
    let beside = (details.x - 10.0, y);
    assert!(
        filters.contains(beside.0, beside.1),
        "a point over the outer drawer but beside the inner one"
    );
    route(&mut tree, &press(beside.0, beside.1));
    route(&mut tree, &release(beside.0, beside.1));
    relayout_if_dirty();
    assert!(!inner.get(), "a press beside the inner drawer puts it away");
    assert!(outer.get(), "and only it");
}

use telar::focus::Role;
use telar::testing::{drawn_text, play_motion, settle_motion};
use telar::{
    Children, ComponentList, Container, LayoutItem, LayoutStyle, RwSignal, Text, box_item,
    relayout_if_dirty, signal, use_theme_tokens,
};

use crate::test_support::text_body;
use crate::{ButtonProps, CollapsibleProps, button, collapsible};

/// A collapsible holding "Radius", bound to `open`, above the words "After".
fn mounted(open: RwSignal<bool>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    let trigger = Children::one(|| button(ButtonProps::props().label("More options").build()));
    let item = collapsible(
        CollapsibleProps::props()
            .open(open)
            .trigger(trigger)
            .children(text_body("Radius"))
            .build(),
    )
    .unwrap();
    let after = Text::declaring(
        || "After".to_string(),
        LayoutStyle::new().height(20.0),
        |t| t,
    )
    .unwrap();
    let column = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(item), box_item(after)],
    )
    .unwrap();
    telar::testing::lay_out(column.layout_node(), 300.0, 400.0);
    let tree = ComponentList::new(column);
    settle(&tree);
    tree
}

fn settle(tree: &ComponentList) {
    for _ in 0..2 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// How far down the words after the collapsible are drawn.
fn after(tree: &ComponentList) -> f32 {
    settle(tree);
    drawn_text(tree, "After").expect("drawn").rect.y
}

fn halfway() {
    play_motion(use_theme_tokens().motion_medium() / 2);
}

fn heard(tree: &ComponentList) -> bool {
    telar::inspect::snapshot(&tree.commands())
        .iter()
        .any(|node| node.role == Role::Group)
}

/// LinkOpening, it takes a growing share of its height, so what follows it moves down partway before it settles under it.
#[test]
fn an_opening_collapsible_moves_what_follows_along() {
    let open = signal(false);
    let tree = mounted(open);
    let shut = after(&tree);

    open.set(true);
    settle(&tree);
    halfway();
    let opening = after(&tree);
    settle_motion();
    let opened = after(&tree);

    assert!(opened > shut);
    assert!(
        opening > shut && opening < opened,
        "partway down: {opening} between {shut} and {opened}"
    );
    assert_eq!(
        drawn_text(&tree, "Radius").map(|drawn| drawn.opacity),
        Some(1.0),
        "it does not fade"
    );
}

/// Shutting, what it holds stays drawn, unheard, as its height closes over it, and is gone once it has shut.
#[test]
fn a_shutting_collapsible_keeps_what_it_holds_drawn_until_it_has_shut() {
    let open = signal(true);
    let tree = mounted(open);
    let opened = after(&tree);

    open.set(false);
    settle(&tree);
    halfway();
    let shutting = after(&tree);
    assert!(shutting < opened, "what follows moves up as it shuts");
    assert!(
        drawn_text(&tree, "Radius").is_some(),
        "still drawn as it shuts"
    );
    assert!(!heard(&tree), "but a reader no longer hears it");

    settle_motion();
    let shut = after(&tree);
    assert!(shut < shutting);
    assert_eq!(drawn_text(&tree, "Radius"), None, "gone once it has shut");
}

/// Under reduced motion it opens and shuts at once.
#[test]
fn with_reduced_motion_a_collapsible_opens_at_once() {
    telar::set_reduced_motion_override(Some(true));
    let open = signal(false);
    let tree = mounted(open);
    open.set(true);
    let opened = after(&tree);
    settle_motion();
    let settled = after(&tree);
    telar::set_reduced_motion_override(None);
    assert_eq!(opened, settled);
}

use telar::focus::{self, FocusId, Role};
use telar::{Children, ComponentList, RwSignal, signal};

use crate::test_support::text_body;
use crate::{ButtonProps, CollapsibleProps, button, collapsible};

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
    telar::testing::lay_out(item.layout_node(), 300.0, 400.0);
    let tree = ComponentList::new(item);
    settle(&tree);
    tree
}

fn settle(tree: &ComponentList) {
    telar::relayout_if_dirty();
    let _ = tree.commands();
}

fn exposed(role: Role) -> Option<FocusId> {
    focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == role)
        .map(|exposed| exposed.id)
}

/// A reader is pointed from the trigger at what the collapsible holds while it shows it, and at nothing while it is hidden.
#[test]
fn the_trigger_controls_what_the_collapsible_holds_while_it_is_open() {
    let open = signal(false);
    let tree = mounted(open);
    let trigger = exposed(Role::Button).expect("the trigger is a control");
    assert_eq!(focus::controls_state(trigger), None, "shut");

    open.set(true);
    settle(&tree);
    let held = exposed(Role::Group).expect("what it holds is shown");
    assert_eq!(focus::controls_state(trigger), Some(held));
    assert_eq!(focus::has_popup_state(trigger), None, "it opens no popup");

    open.set(false);
    settle(&tree);
    assert_eq!(focus::controls_state(trigger), None, "shut again");
}

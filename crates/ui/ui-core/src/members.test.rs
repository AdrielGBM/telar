use layout_core::LayoutStyle;
use reactive_core::signal;

use super::*;
use crate::context::{new_container, new_leaf, reset_layout_runtime};
use crate::focus::FocusKind;

#[test]
fn a_member_is_drawn_once_its_control_is_registered_on_a_node_inside_the_group() {
    reset_layout_runtime();
    let (early, _) = new_leaf(LayoutStyle::new()).unwrap();
    let (late, _) = new_leaf(LayoutStyle::new()).unwrap();
    let group = new_container(LayoutStyle::row(), &[early, late]).unwrap();
    let members = Members::<()>::new(move || Some(group));
    let (known, unknown) = (focus::next_id(), focus::next_id());
    focus::register_as(known, FocusKind::Widget);
    let gains_a_node = members.claim(signal(Some(known)), ());
    let registers_later = members.claim(signal(Some(unknown)), ());
    assert_eq!(members.drawn(), Vec::new());

    focus::register_at(known, FocusKind::Widget, late);
    assert_eq!(members.drawn(), vec![gains_a_node], "its id gained a node");
    focus::register_at(unknown, FocusKind::Widget, early);
    assert_eq!(
        members.drawn(),
        vec![registers_later, gains_a_node],
        "its id registered on one"
    );
    focus::unregister(known);
    assert_eq!(
        members.drawn(),
        vec![registers_later],
        "its id left the order"
    );
}

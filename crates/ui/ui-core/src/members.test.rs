use layout_core::LayoutStyle;
use reactive_core::signal;

use super::*;
use crate::context::{new_container, new_leaf, reset_layout_runtime, set_children};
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

#[test]
fn members_are_drawn_in_document_order_through_insertions_and_moves() {
    reset_layout_runtime();
    let leaf = || new_leaf(LayoutStyle::new()).unwrap().0;
    let (first, last, inserted, nested) = (leaf(), leaf(), leaf(), leaf());
    let inner = new_container(LayoutStyle::row(), &[nested]).unwrap();
    let group = new_container(LayoutStyle::row(), &[first, last]).unwrap();
    let members = Members::<()>::new(move || Some(group));
    let member_at = |node| {
        let id = focus::next_id();
        focus::register_at(id, FocusKind::Widget, node);
        members.claim(signal(Some(id)), ())
    };
    let at_last = member_at(last);
    let at_first = member_at(first);
    assert_eq!(
        members.drawn(),
        vec![at_first, at_last],
        "where each is drawn, not when it was claimed"
    );

    let at_inserted = member_at(inserted);
    let at_nested = member_at(nested);
    set_children(group, &[first, inserted, inner, last]).unwrap();
    assert_eq!(
        members.drawn(),
        vec![at_first, at_inserted, at_nested, at_last],
        "inserted in the middle, one of them a level down"
    );

    set_children(group, &[inner, last, first, inserted]).unwrap();
    assert_eq!(
        members.drawn(),
        vec![at_nested, at_last, at_first, at_inserted],
        "moved without being claimed again"
    );
}

#[test]
fn a_box_that_takes_no_focus_is_a_member_where_its_node_is_drawn() {
    reset_layout_runtime();
    let leaf = || new_leaf(LayoutStyle::new()).unwrap().0;
    let (first, second, outside) = (leaf(), leaf(), leaf());
    let group = new_container(LayoutStyle::row(), &[first, second]).unwrap();
    let members = Members::<()>::new(move || Some(group));
    let at_second = signal(Some(second));
    let unbuilt = signal(None);
    let on_second = members.claim_box(at_second, ());
    let on_first = members.claim_box(unbuilt, ());
    assert_eq!(members.drawn(), vec![on_second], "no node built yet");

    unbuilt.set(Some(first));
    assert_eq!(
        members.drawn(),
        vec![on_first, on_second],
        "where each is drawn"
    );
    at_second.set(Some(outside));
    assert_eq!(
        members.drawn(),
        vec![on_first],
        "built again outside the group"
    );
}

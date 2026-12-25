use std::cell::RefCell;
use std::rc::Rc;

use telar::{Container, LayoutStyle, box_item, signal};

use super::*;

/// The member a control built inside `field` and `group`, each if given, finds as it builds.
fn found_within(field: Option<FieldContext>, group: Option<FieldGroupContext>) -> FieldMember {
    let found = Rc::new(RefCell::new(None));
    let control = {
        let found = Rc::clone(&found);
        Children::one(move || {
            *found.borrow_mut() = Some(FieldMember::find());
            Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?))
        })
    };
    let in_field = Children::new(move || match &field {
        Some(field) => control.build_with_membership(field.clone()),
        None => control.build(),
    });
    match group {
        Some(group) => in_field.build_with_membership(group),
        None => in_field.build(),
    }
    .unwrap();
    found.take().expect("the control is built")
}

fn field_saying(description: &str, error: &str, required: bool) -> FieldContext {
    let (description, error) = (description.to_owned(), error.to_owned());
    FieldContext::new(
        Reactive::constant(Some(description)),
        Reactive::constant(vec![error]),
        Reactive::constant(required),
        signal(None),
    )
}

#[test]
fn a_control_standing_alone_is_disabled_only_by_itself_and_never_invalid_or_required() {
    crate::test_support::fresh_layout_runtime();
    let member = found_within(None, None);
    assert!(!member.in_field());
    assert!(!member.disabled(Reactive::constant(false))());
    assert!(member.disabled(Reactive::constant(true))());
    assert!(!member.invalid()());
    assert!(!member.required()());
    assert_eq!(member.description()(), None);
    assert!(member.caption_mark().is_none());
    assert_eq!(member.label_column()(), 0.0);
}

#[test]
fn a_member_of_a_group_is_disabled_while_the_group_is() {
    crate::test_support::fresh_layout_runtime();
    let off = signal(false);
    let group = FieldGroupContext::new(Reactive::of(move || off.get()), None);
    let member = found_within(None, Some(group));
    let disabled = member.disabled(Reactive::constant(false));
    assert!(!disabled());
    off.set(true);
    assert!(disabled());
    assert!(!member.in_field());
}

#[test]
fn a_control_in_a_field_is_described_invalid_and_required_as_the_field_says() {
    crate::test_support::fresh_layout_runtime();
    let field = field_saying(
        "Shown on the export.",
        "Use a name no other preset has.",
        true,
    );
    let member = found_within(Some(field), None);
    assert!(member.in_field());
    assert!(member.invalid()());
    assert!(member.required()());
    assert_eq!(
        member.description()().as_deref(),
        Some("Shown on the export. Use a name no other preset has.")
    );
    assert_eq!(member.caption_mark().map(|mark| mark.get()), Some(true));
}

#[test]
fn a_group_of_controls_says_it_is_required_first_in_what_describes_it() {
    crate::test_support::fresh_layout_runtime();
    let required = found_within(
        Some(field_saying("Shown on the export.", "Too dark.", true)),
        None,
    );
    assert_eq!(
        required.group_description()().as_deref(),
        Some("Required. Shown on the export. Too dark.")
    );
    let optional = found_within(
        Some(field_saying("Shown on the export.", "Too dark.", false)),
        None,
    );
    assert_eq!(
        optional.group_description()().as_deref(),
        Some("Shown on the export. Too dark.")
    );
    assert_eq!(found_within(None, None).group_description()(), None);
}

/// What a control holds in a slot of its own, or the controls it is made of, takes nothing from the field around the control and tells it nothing, while the group around it still disables them.
#[test]
fn what_a_control_holds_in_its_slots_takes_nothing_from_the_field_around_it() {
    crate::test_support::fresh_layout_runtime();
    let found = Rc::new(RefCell::new(None));
    let part = {
        let found = Rc::clone(&found);
        Children::one(move || {
            let member = FieldMember::find();
            member.rejects(|| Some("Too long.".to_string()));
            *found.borrow_mut() = Some(member);
            Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?))
        })
    };
    let control = Children::new(move || FieldMember::slot(&part).build());
    let field = field_saying("Shown on the export.", "Too dark.", true);
    let in_field = {
        let field = field.clone();
        Children::new(move || control.build_with_membership(field.clone()))
    };
    in_field
        .build_with_membership(FieldGroupContext::new(Reactive::constant(true), None))
        .unwrap();
    let part = found.take().expect("the part is built");
    assert!(!part.in_field());
    assert!(!part.invalid()());
    assert!(!part.required()());
    assert_eq!(part.description()(), None);
    assert!(
        part.disabled(Reactive::constant(false))(),
        "the group still disables it"
    );
    assert_eq!(
        field.errors(),
        ["Too dark."],
        "the field hears nothing from it"
    );
}

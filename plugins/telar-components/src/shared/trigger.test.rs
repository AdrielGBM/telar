use std::cell::RefCell;
use std::rc::Rc;

use telar::{Children, CloseRequest, Container, Handler, LayoutStyle, box_item};

use super::*;

/// The member a control built inside `trigger`, if given, finds as it builds.
fn found_within(trigger: Option<TriggerContext>) -> TriggerMember {
    let found = Rc::new(RefCell::new(None));
    let control = {
        let found = Rc::clone(&found);
        Children::one(move || {
            *found.borrow_mut() = Some(TriggerMember::find());
            Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?))
        })
    };
    match trigger {
        Some(trigger) => control.build_with_membership(trigger),
        None => control.build(),
    }
    .unwrap();
    found.take().expect("the control is built")
}

fn draws_a_mark(member: &TriggerMember) -> bool {
    let mark = member.mark(
        Template::default(),
        ControlSize::Regular,
        MarkBeside::Control,
    );
    !mark.build().unwrap().is_empty()
}

#[test]
fn a_control_standing_alone_opens_nothing_and_is_disabled_only_by_itself() {
    crate::test_support::fresh_layout_runtime();
    let member = found_within(None);
    assert!(!member.opens());
    member.press();
    assert!(!member.is_open());
    assert!(!member.disabled(Reactive::constant(false))());
    assert!(member.disabled(Reactive::constant(true))());
    assert!(member.on_key().is_none());
    assert_eq!(member.consumes()(), None);
    assert!(!draws_a_mark(&member));
    assert!(!member.discloses());
}

#[test]
fn a_press_opens_and_shuts_what_the_trigger_shows() {
    crate::test_support::fresh_layout_runtime();
    let open = signal(false);
    let member = found_within(Some(TriggerContext::dialog(
        open,
        Handler::from(move |_: CloseRequest| open.set(false)),
    )));
    assert!(member.opens());
    member.press();
    assert!(open.get());
    assert!(member.is_open());
    member.press();
    assert!(!open.get());
    assert!(member.on_key().is_none());
    assert!(!draws_a_mark(&member));
    assert!(!member.discloses());
}

#[test]
fn a_member_of_a_menu_trigger_hands_it_its_keys_and_draws_a_mark() {
    crate::test_support::fresh_layout_runtime();
    let open = signal(false);
    let trigger = TriggerContext::menu(
        open,
        move |key: &Key| {
            open.set(true);
            matches!(key, Key::Named(telar::NamedKey::ArrowDown))
        },
        || ConsumedKeys::ARROW_DOWN,
    );
    let member = found_within(Some(trigger));
    assert!(draws_a_mark(&member));
    assert!(!member.discloses());
    assert_eq!(member.consumes()(), Some(ConsumedKeys::ARROW_DOWN));
    let keys = member.on_key().expect("a menu takes keys from its trigger");
    assert!(keys(&Key::Named(telar::NamedKey::ArrowDown)));
    assert!(member.is_open());
}

#[test]
fn a_member_of_a_disabled_disclosure_is_disabled_while_it_is() {
    crate::test_support::fresh_layout_runtime();
    let off = signal(false);
    let member = found_within(Some(TriggerContext::disclosure(
        signal(false).into(),
        Reactive::of(move || off.get()),
    )));
    let disabled = member.disabled(Reactive::constant(false));
    assert!(!disabled());
    off.set(true);
    assert!(disabled());
}

#[test]
fn a_claimed_control_is_heard_expanded_while_open_and_pointing_at_what_opens() {
    crate::test_support::fresh_layout_runtime();
    let open = signal(false);
    let trigger =
        TriggerContext::dialog(open, Handler::from(move |_: CloseRequest| open.set(false)));
    let shown = trigger.controls();
    let member = found_within(Some(trigger));
    let (id, panel) = (focus::next_id(), focus::next_id());
    focus::register_as(id, focus::FocusKind::Widget);
    focus::register_as(panel, focus::FocusKind::Widget);
    member.claim(signal(Some(id)));
    shown.set(Some(panel));
    assert_eq!(focus::has_popup_state(id), Some(HasPopup::Dialog));
    assert_eq!(focus::expanded_state(id), Some(false));
    assert_eq!(focus::controls_state(id), None);
    open.set(true);
    assert_eq!(focus::expanded_state(id), Some(true));
    assert_eq!(focus::controls_state(id), Some(panel));
}

#[test]
fn a_member_of_a_disclosure_draws_a_mark_and_is_open_once_it_is_pressed() {
    crate::test_support::fresh_layout_runtime();
    let open = signal(false);
    let member = found_within(Some(TriggerContext::disclosure(
        open.into(),
        Reactive::default(),
    )));
    assert!(member.discloses() && draws_a_mark(&member));
    assert!(member.on_key().is_none());
    member.press();
    assert!(member.is_open());
}

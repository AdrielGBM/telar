use std::cell::{Cell, RefCell};

use super::*;

fn reset() {
    with_stack(|s| s.entries.clear());
    publish_depth();
}

#[test]
fn dismisses_the_most_recently_opened_first() {
    reset();
    let log = Rc::new(RefCell::new(Vec::new()));
    let _open: Vec<DismissRegistration> = ["dialog", "drawer"]
        .into_iter()
        .map(|name| {
            let log = log.clone();
            DismissRegistration::new(move |_: CloseRequest| log.borrow_mut().push(name))
        })
        .collect();
    assert_eq!(peek_dismiss_depth(), 2);

    assert!(
        dismiss_top(CloseCause::Escape),
        "the newest entry is the one that goes first"
    );
    assert_eq!(*log.borrow(), vec!["drawer"], "the last opened goes first");
    assert!(dismiss_top(CloseCause::Escape), "and then the one under it");
    assert_eq!(*log.borrow(), vec!["drawer", "dialog"]);

    assert!(
        !dismiss_top(CloseCause::Escape),
        "an empty stack reports nothing dismissed"
    );
    assert_eq!(peek_dismiss_depth(), 0);
}

#[test]
fn dropping_a_registration_below_the_top_withdraws_only_it() {
    reset();
    let hit = Rc::new(Cell::new(0));
    let first = {
        let hit = hit.clone();
        DismissRegistration::new(move |_: CloseRequest| hit.set(hit.get() + 1))
    };
    let log = Rc::new(RefCell::new(Vec::new()));
    let _top = {
        let log = log.clone();
        DismissRegistration::new(move |_: CloseRequest| log.borrow_mut().push("top"))
    };
    drop(first);
    assert_eq!(peek_dismiss_depth(), 1);

    assert!(
        dismiss_top(CloseCause::Escape),
        "the top entry still dismisses normally"
    );
    assert_eq!(*log.borrow(), vec!["top"]);
    assert_eq!(hit.get(), 0, "the withdrawn entry is never invoked");
    assert!(
        !dismiss_top(CloseCause::Escape),
        "the withdrawn entry is gone, so there is nothing left to dismiss"
    );
}

#[test]
fn escape_dismisses_only_past_a_focused_field() {
    use platform_core::{Delivery, Event, Key, ModifiersState, NamedKey};

    reset();
    crate::focus::clear();
    let closed = Rc::new(Cell::new(false));
    let _dialog = {
        let closed = closed.clone();
        DismissRegistration::new(move |_: CloseRequest| closed.set(true))
    };
    let esc = Event::KeyPressed {
        key: Key::Named(NamedKey::Escape),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    };

    let id = crate::focus::next_id();
    crate::focus::register_as(id, crate::focus::FocusKind::TextEntry);
    crate::focus::request(id);
    assert_eq!(crate::dispatch_overlays(&esc), crate::EventResult::Ignored);
    assert!(!closed.get(), "the focused field consumes the first Escape");

    crate::focus::clear();
    assert_eq!(crate::dispatch_overlays(&esc), crate::EventResult::Handled);
    assert!(
        closed.get(),
        "with nothing holding focus, escape reaches the stack"
    );
    crate::focus::unregister(id);
}

#[test]
fn a_handler_that_drops_its_own_registration_is_safe() {
    reset();
    let held = Rc::new(RefCell::new(None::<DismissRegistration>));
    let inner = held.clone();
    let registration =
        DismissRegistration::new(move |_: CloseRequest| drop(inner.borrow_mut().take()));
    *held.borrow_mut() = Some(registration);
    assert!(
        dismiss_top(CloseCause::Escape),
        "a handler that withdraws its own entry while it runs must not corrupt the stack"
    );
    assert_eq!(peek_dismiss_depth(), 0);
    assert!(held.borrow().is_none());
}

mod transactions {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use layout_core::{AvailableSpace, LayoutStyle};
    use platform_core::{
        Delivery, Event, Key, ModifiersState, NamedKey, PointerButton, PointerSource,
    };
    use reactive_core::{RwSignal, Transaction, dispose_owner, owner_scope, signal};
    use renderer_core::RectStyle;

    use super::super::*;
    use crate::context::{compute_layout, reset_layout_runtime};
    use crate::{Component, EventResult, LayoutItem, StyledContainer, box_item};

    fn key(named: NamedKey) -> Event {
        Event::KeyPressed {
            key: Key::Named(named),
            modifiers: ModifiersState::default(),
            unmodified: None,
            delivery: Delivery::Direct,
        }
    }

    fn click(card: &mut StyledContainer, x: f64, y: f64) {
        for event in [
            Event::PointerPressed {
                x,
                y,
                button: PointerButton::Primary,
                source: PointerSource::Mouse,
                count: None,
            },
            Event::PointerReleased {
                x,
                y,
                button: PointerButton::Primary,
                source: PointerSource::Mouse,
                delivery: Delivery::Direct,
            },
        ] {
            card.on_event(&event);
        }
    }

    struct Popover {
        open: RwSignal<bool>,
        value: RwSignal<i32>,
        tx: Transaction<i32>,
        commits: Rc<RefCell<Vec<(i32, i32)>>>,
        reverts: Rc<RefCell<Vec<i32>>>,
    }

    fn popover() -> Popover {
        super::reset();
        crate::focus::clear();
        let open = signal(false);
        let value = signal(1);
        let commits = Rc::new(RefCell::new(Vec::new()));
        let sink = commits.clone();
        let reverts = Rc::new(RefCell::new(Vec::new()));
        let unchanged = reverts.clone();
        let tx = Transaction::new(value)
            .on_commit(move |b, a| sink.borrow_mut().push((*b, *a)))
            .on_revert(move |b| unchanged.borrow_mut().push(*b));
        dismiss_with_transaction(open, tx);
        Popover {
            open,
            value,
            tx,
            commits,
            reverts,
        }
    }

    /// A full-window backdrop that closes the popover when pressed, around a 20×20 panel that swallows its own presses: the shape every anchored popover in the catalog has.
    fn backdrop(open: RwSignal<bool>) -> StyledContainer {
        reset_layout_runtime();
        let panel = StyledContainer::new(
            LayoutStyle::new().width(20.0).height(20.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .on_press(|_| {});
        let card = StyledContainer::new(
            LayoutStyle::new().flex_column().width(100.0).height(100.0),
            |_r| RectStyle::default(),
            vec![box_item(panel)],
        )
        .unwrap()
        .on_press(move |_| open.set(false));
        compute_layout(
            card.layout_node(),
            AvailableSpace::Definite(100.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
        card
    }

    #[test]
    fn an_outside_click_commits_exactly_once() {
        let p = popover();
        let mut card = backdrop(p.open);
        p.open.set(true);
        p.tx.preview(|v| *v = 7).unwrap();

        click(&mut card, 10.0, 10.0);
        assert!(p.open.get(), "a click on the panel is not outside it");

        click(&mut card, 80.0, 80.0);
        assert!(!p.open.get());
        assert_eq!(*p.commits.borrow(), vec![(1, 7)]);
        assert_eq!(peek_dismiss_depth(), 0);

        click(&mut card, 80.0, 80.0);
        p.open.set(false);
        assert_eq!(
            p.commits.borrow().len(),
            1,
            "a closed popover decides nothing"
        );
        assert_eq!(p.value.get(), 7);
    }

    #[test]
    fn a_popover_closed_with_nothing_changed_ends_with_one_revert_and_no_commit() {
        let p = popover();
        p.open.set(true);
        p.open.set(false);
        assert_eq!(*p.reverts.borrow(), [1]);

        p.open.set(true);
        p.tx.preview(|v| *v = 7).unwrap();
        p.tx.preview(|v| *v = 1).unwrap();
        p.open.set(false);
        assert_eq!(*p.reverts.borrow(), [1, 1]);

        assert!(p.commits.borrow().is_empty());
        assert!(!p.tx.is_open());
    }

    #[test]
    fn escape_reverts_to_the_snapshot_taken_on_open() {
        let p = popover();
        p.value.set(3);
        p.open.set(true);
        p.tx.preview(|v| *v = 40).unwrap();
        p.tx.preview(|v| *v += 2).unwrap();

        assert_eq!(
            crate::dispatch_overlays(&key(NamedKey::Escape)),
            EventResult::Handled
        );
        assert_eq!(p.value.get(), 3);
        assert!(!p.open.get());
        assert!(p.commits.borrow().is_empty());
        assert_eq!(*p.reverts.borrow(), [3]);
        assert!(!p.tx.is_open());
    }

    #[test]
    fn enter_commits() {
        let p = popover();
        p.open.set(true);
        p.tx.preview(|v| *v = 9).unwrap();

        assert_eq!(
            crate::dispatch_overlays(&key(NamedKey::Enter)),
            EventResult::Handled
        );
        assert!(!p.open.get());
        assert_eq!(*p.commits.borrow(), vec![(1, 9)]);
    }

    #[test]
    fn enter_is_left_to_a_focused_control_and_to_a_top_that_takes_no_confirmation() {
        let p = popover();
        p.open.set(true);

        let id = crate::focus::next_id();
        crate::focus::register_as(id, crate::focus::FocusKind::Widget);
        crate::focus::request(id);
        assert_eq!(
            crate::dispatch_overlays(&key(NamedKey::Enter)),
            EventResult::Ignored
        );
        crate::focus::clear();
        crate::focus::unregister(id);

        let dialog = DismissRegistration::new(|_: CloseRequest| {});
        assert_eq!(
            crate::dispatch_overlays(&key(NamedKey::Enter)),
            EventResult::Ignored,
            "a dialog above the popover is what Enter would be about"
        );
        drop(dialog);
        assert!(p.open.get());
        assert!(p.commits.borrow().is_empty());
    }

    #[test]
    fn reopening_takes_a_fresh_snapshot() {
        let p = popover();
        p.open.set(true);
        p.tx.preview(|v| *v = 2).unwrap();
        p.open.set(false);
        p.open.set(true);
        p.tx.preview(|v| *v = 5).unwrap();
        crate::dispatch_overlays(&key(NamedKey::Escape));
        assert_eq!(p.value.get(), 2, "back to where this opening began");
        assert_eq!(*p.commits.borrow(), vec![(1, 2)]);
    }

    #[test]
    fn disposing_the_popover_while_open_reverts() {
        super::reset();
        crate::focus::clear();
        let value = signal(4);
        let commits = Rc::new(Cell::new(0));
        let sink = commits.clone();
        let tx = Transaction::new(value).on_commit(move |_, _| sink.set(sink.get() + 1));
        let scope = owner_scope();
        let open = signal(true);
        dismiss_with_transaction(open, tx);
        let owner = scope.id();
        drop(scope);

        tx.preview(|v| *v = 8).unwrap();
        dispose_owner(owner);

        assert_eq!(value.get(), 4, "nobody confirmed the edit");
        assert_eq!(commits.get(), 0);
        assert_eq!(peek_dismiss_depth(), 0);
        assert!(!tx.is_open());
    }

    #[test]
    fn escape_mid_drag_in_a_popover_cancels_only_the_drag() {
        let p = popover();
        p.open.set(true);
        p.tx.preview(|v| *v = 6).unwrap();

        reset_layout_runtime();
        let offset = signal(0.0f32);
        let drag_tx = Transaction::new(offset);
        let mut handle = StyledContainer::new(
            LayoutStyle::new().width(100.0).height(100.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .on_drag(move |x, _| {
            let _ = drag_tx.preview(|v| *v = x);
        })
        .drag_transaction(drag_tx);
        compute_layout(
            handle.layout_node(),
            AvailableSpace::Definite(100.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
        handle.on_event(&Event::PointerPressed {
            x: 10.0,
            y: 10.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        });
        handle.on_event(&Event::PointerMoved {
            x: 50.0,
            y: 10.0,
            source: PointerSource::Mouse,
        });

        crate::dispatch_overlays(&key(NamedKey::Escape));
        assert_eq!(offset.get(), 0.0, "the drag went back");
        assert!(p.open.get(), "and the popover stayed");
        assert_eq!(p.value.get(), 6);

        crate::dispatch_overlays(&key(NamedKey::Escape));
        assert!(!p.open.get());
        assert_eq!(p.value.get(), 1);
    }
}

/// A control that keeps no Escape of its own does not stand between it and the dialog it sits in — a slider just dragged, a handle — and Enter reaches the dialog past a control with no use for it, but not past one that acts on it.
#[test]
fn escape_and_enter_go_past_a_focused_control_that_does_not_keep_them() {
    use crate::focus::Role;
    use platform_core::{Delivery, Event, Key, ModifiersState, NamedKey};

    let pressed = |named| Event::KeyPressed {
        key: Key::Named(named),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    };
    let (node, _) = crate::new_leaf(layout_core::LayoutStyle::new()).unwrap();

    reset();
    crate::focus::clear();
    let (closed, confirmed) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
    let _registration = {
        let (closed, confirmed) = (closed.clone(), confirmed.clone());
        DismissRegistration::confirmable(
            move |_: CloseRequest| closed.set(true),
            move || confirmed.set(true),
        )
    };
    let button = crate::focus::next_id();
    crate::focus::register_with_role(button, crate::focus::FocusKind::Widget, node, Role::Button);
    crate::focus::request(button);
    assert_eq!(
        crate::dispatch_overlays(&pressed(NamedKey::Enter)),
        crate::EventResult::Ignored,
        "a focused button presses itself on Enter"
    );
    assert!(!confirmed.get());

    let slider = crate::focus::next_id();
    crate::focus::register_with_role(slider, crate::focus::FocusKind::Widget, node, Role::Slider);
    crate::focus::request(slider);
    assert_eq!(
        crate::dispatch_overlays(&pressed(NamedKey::Enter)),
        crate::EventResult::Handled
    );
    assert!(confirmed.get(), "a focused slider has no use for Enter");

    let _again = {
        let closed = closed.clone();
        DismissRegistration::new(move |_: CloseRequest| closed.set(true))
    };
    assert_eq!(
        crate::dispatch_overlays(&pressed(NamedKey::Escape)),
        crate::EventResult::Handled
    );
    assert!(closed.get(), "nor for Escape");
    crate::focus::unregister(button);
    crate::focus::unregister(slider);
}

#[test]
fn an_entry_inside_a_hidden_box_is_skipped_by_dismissal_and_confirmation() {
    use layout_core::LayoutStyle;

    use crate::context::{new_container, reset_layout_runtime, set_display};

    reset_layout_runtime();
    reset();
    let shown = new_container(LayoutStyle::new(), &[]).unwrap();
    let hidden = new_container(LayoutStyle::new(), &[]).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let _below = {
        let log = log.clone();
        DismissRegistration::within(shown, move |_: CloseRequest| log.borrow_mut().push("below"))
    };
    let above = {
        let (dismissed, confirmed) = (log.clone(), log.clone());
        DismissRegistration::confirmable_within(
            hidden,
            move |_: CloseRequest| dismissed.borrow_mut().push("above"),
            move || confirmed.borrow_mut().push("confirm"),
        )
    };
    set_display(hidden, false);
    assert_eq!(peek_dismiss_depth(), 1);

    assert!(
        !confirm_top(),
        "the shown entry takes no confirmation, and the hidden one is not asked"
    );
    assert!(dismiss_top(CloseCause::Escape));
    assert_eq!(*log.borrow(), vec!["below"]);
    assert!(
        !dismiss_top(CloseCause::Escape),
        "only the hidden entry is left, and it stays"
    );
    drop(above);
}

/// A hint raised over a dialog, as a tooltip is by the keyboard reaching a control in it, is put away by Escape like any overlay, but Enter is about the dialog under it.
#[test]
fn enter_looks_past_a_hint_to_the_overlay_under_it() {
    use layout_core::LayoutStyle;

    use crate::context::{new_container, reset_layout_runtime};

    reset_layout_runtime();
    reset();
    let trigger = new_container(LayoutStyle::new(), &[]).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let _dialog = {
        let (dismissed, confirmed) = (log.clone(), log.clone());
        DismissRegistration::confirmable(
            move |_: CloseRequest| dismissed.borrow_mut().push("dialog closed"),
            move || confirmed.borrow_mut().push("dialog confirmed"),
        )
    };
    let _hint = {
        let log = log.clone();
        DismissRegistration::hint_within(trigger, move |_: CloseRequest| {
            log.borrow_mut().push("hint hidden")
        })
    };

    assert!(confirm_top(), "Enter reaches the dialog under the hint");
    assert_eq!(*log.borrow(), vec!["dialog confirmed"]);
    assert!(
        dismiss_top(CloseCause::Escape),
        "Escape still puts the hint away"
    );
    assert_eq!(*log.borrow(), vec!["dialog confirmed", "hint hidden"]);

    let _alone = DismissRegistration::hint_within(trigger, |_: CloseRequest| {});
    assert!(!confirm_top(), "a hint alone takes no confirmation");
}

/// A layer that leaves the page usable, opened over a dialog: Escape pressed on the dialog is the dialog's, and closes it past the layer.
#[test]
fn an_entry_heard_from_inside_is_passed_over_while_the_keyboard_is_elsewhere() {
    use layout_core::LayoutStyle;

    use crate::context::{new_container, reset_layout_runtime};
    use crate::focus::{FocusKind, Role};

    reset_layout_runtime();
    reset();
    crate::focus::clear();
    let dialog_button = new_container(LayoutStyle::new(), &[]).unwrap();
    let layer_button = new_container(LayoutStyle::new(), &[]).unwrap();
    let layer = new_container(LayoutStyle::new(), &[layer_button]).unwrap();
    let on_dialog = crate::focus::next_id();
    crate::focus::register_with_role(on_dialog, FocusKind::Widget, dialog_button, Role::Button);
    let on_layer = crate::focus::next_id();
    crate::focus::register_with_role(on_layer, FocusKind::Widget, layer_button, Role::Button);
    let log = Rc::new(RefCell::new(Vec::new()));
    let _dialog = {
        let log = log.clone();
        DismissRegistration::new(move |_: CloseRequest| log.borrow_mut().push("dialog"))
    };
    let _layer = {
        let log = log.clone();
        DismissRegistration::heard_within(
            layer,
            Heard::FromInside(layer),
            move |_: CloseRequest| log.borrow_mut().push("layer"),
        )
    };

    crate::focus::request(on_layer);
    assert_eq!(peek_dismiss_depth(), 2);
    crate::focus::request(on_dialog);
    assert_eq!(
        peek_dismiss_depth(),
        1,
        "the layer does not hear the dialog's keyboard"
    );

    assert!(dismiss_top(CloseCause::Escape));
    assert_eq!(*log.borrow(), vec!["dialog"]);
    assert!(
        !dismiss_top(CloseCause::Escape),
        "the layer is still left to the keyboard inside it"
    );
    crate::focus::unregister(on_dialog);
    crate::focus::unregister(on_layer);
}

/// A dialog that asks "Discard changes?" stays under the question: each Escape after is the question's until it is answered.
#[test]
fn an_overlay_held_open_keeps_its_place_under_what_its_handler_opened() {
    reset();
    let question: Rc<RefCell<Option<DismissRegistration>>> = Rc::default();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let _dialog = DismissRegistration::new({
        let (question, asked) = (question.clone(), asked.clone());
        move |request: CloseRequest| {
            asked.borrow_mut().push(request.cause());
            request.hold();
            let answer = DismissRegistration::new({
                let question = question.clone();
                move |_: CloseRequest| drop(question.borrow_mut().take())
            });
            question.borrow_mut().replace(answer);
        }
    });

    assert!(dismiss_top(CloseCause::Back), "a held press was answered");
    assert_eq!(peek_dismiss_depth(), 2, "the question over the dialog");
    assert!(dismiss_top(CloseCause::Escape));
    assert!(question.borrow().is_none(), "the question goes first");
    assert_eq!(peek_dismiss_depth(), 1, "and leaves the dialog open");
    assert!(dismiss_top(CloseCause::Escape));
    assert_eq!(*asked.borrow(), [CloseCause::Back, CloseCause::Escape]);
}

#[test]
fn a_handler_that_goes_back_itself_reaches_what_is_under_it() {
    reset();
    let log = Rc::new(RefCell::new(Vec::new()));
    let _under = DismissRegistration::new({
        let log = log.clone();
        move |_: CloseRequest| log.borrow_mut().push("under")
    });
    let _top = DismissRegistration::new({
        let log = log.clone();
        move |_: CloseRequest| {
            log.borrow_mut().push("top");
            dismiss_top(CloseCause::Back);
        }
    });

    assert!(dismiss_top(CloseCause::Escape));
    assert_eq!(*log.borrow(), ["top", "under"]);
}

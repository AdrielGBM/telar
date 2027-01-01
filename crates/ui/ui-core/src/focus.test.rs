use super::*;
use crate::Lines;
use platform_core::KeyPress;

#[test]
fn request_release_and_ids_are_unique() {
    clear();
    let a = next_id();
    let b = next_id();
    assert_ne!(a, b, "ids must be unique");

    assert!(!is_focused(a), "a fresh id holds no focus");
    request(a);
    assert!(
        is_focused(a) && current() == Some(a),
        "requesting focus both marks the id and makes it current"
    );

    request(b);
    assert!(
        is_focused(b) && !is_focused(a),
        "focus moves rather than being shared"
    );

    release(a);
    assert!(
        is_focused(b),
        "releasing an id that never had focus changes nothing"
    );

    release(b);
    assert!(
        current().is_none(),
        "releasing the focused id leaves nobody focused"
    );
}

/// A control the application has disabled is not a Tab stop — in HTML a `disabled` element is skipped outright, and a keyboard user made to walk through controls that do nothing is being told less about the interface than a mouse user, who at least sees them dimmed.
///
/// Rides the same scope mechanism a hidden overlay uses rather than a second one, which is what gives a disabled *wrapper* the `fieldset` reading for the keyboard as well as for the pointer.
#[test]
fn tab_skips_a_disabled_box() {
    use crate::context::{compute_layout, reset_layout_runtime};
    use crate::{LayoutItem, StyledContainer};
    use layout_core::{AvailableSpace, LayoutStyle};

    reset_layout_runtime();
    let base = next_id();
    register_as(base, FocusKind::Widget);

    let below = next_id();
    let off = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {})
    .disabled(|| true);
    let above = next_id();
    compute_layout(
        off.layout_node(),
        AvailableSpace::Definite(50.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();

    request(base);
    focus_next();
    let landed = current().expect("something took focus");
    assert!(
        !(landed > below && landed < above),
        "Tab landed on a box the application had disabled"
    );
}

/// The case that showed an overlay-shaped fix would only ever be half of one: `display:none` hides content without any overlay involved, and left it in the tab order just the same. The two mechanisms leave opposite traces — a hidden overlay keeps its children's rects and stops painting, a `display:none` subtree collapses to zero and keeps its place in the walk — so neither a paint test nor a rect test catches both. Ancestry does.
#[test]
fn tab_skips_a_focusable_taken_out_of_layout_flow() {
    use crate::context::{compute_layout, reset_layout_runtime, set_display};
    use crate::{LayoutItem, StyledContainer};
    use layout_core::{AvailableSpace, LayoutStyle};

    reset_layout_runtime();
    let base = next_id();
    register_as(base, FocusKind::Widget);

    let below = next_id();
    let hidden = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {});
    let node = hidden.layout_node();
    let root = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(100.0),
        |_r| renderer_core::RectStyle::default(),
        vec![Box::new(hidden)],
    )
    .unwrap();
    let above = next_id();

    set_display(node, false);
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    request(base);
    focus_next();
    let landed = current().expect("something took focus");
    assert!(
        !(landed > below && landed < above),
        "Tab landed on a focusable that is out of layout flow"
    );
}

#[test]
fn tab_order_steps_forward_and_back() {
    let (a, b, c) = (next_id(), next_id(), next_id());
    register_as(a, FocusKind::Widget);
    register_as(b, FocusKind::Widget);
    register_as(c, FocusKind::Widget);

    request(a);
    focus_next();
    assert_eq!(current(), Some(b));
    focus_next();
    assert_eq!(current(), Some(c));
    focus_previous();
    assert_eq!(current(), Some(b));

    unregister(b);
    assert!(current().is_none(), "the walk starts with nothing focused");
    unregister(a);
    unregister(c);
}

/// A press handler that shows a hidden field through a signal and focuses it in the same event: the event's batch has not yet run the effect that shows it, so the request is judged once it has.
#[test]
fn a_field_shown_and_focused_in_one_event_gets_the_focus() {
    use layout_core::{AvailableSpace, LayoutStyle};
    use platform_core::{Delivery, Event, PointerButton, PointerSource};
    use reactive_core::signal;
    use renderer_core::{Color, RectStyle, TextStyle};

    use crate::layout_item::{LayoutItem, box_item};
    use crate::{ComponentList, Container, Input, StyledContainer, style_follows};

    crate::context::reset_layout_runtime();
    clear();
    let shown = signal(false);
    let field = Input::new(
        signal(String::new()),
        Lines::One,
        LayoutStyle::new(),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap();
    let field_id = field.focus_id();
    style_follows(field.layout_node(), move || match shown.get() {
        true => LayoutStyle::new().width(100.0).height(20.0),
        false => LayoutStyle::new().display_none(),
    });
    let opener = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(20.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| {
        shown.set(true);
        request(field_id);
    });
    let column = Container::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        vec![box_item(opener), box_item(field)],
    )
    .unwrap();
    crate::context::compute_layout(
        column.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(box_item(column));

    let at = |pressed: bool| {
        let (x, y, button, source) = (10.0, 10.0, PointerButton::Primary, PointerSource::Mouse);
        match pressed {
            true => Event::PointerPressed {
                x,
                y,
                button,
                source,
                count: None,
            },
            false => Event::PointerReleased {
                x,
                y,
                button,
                source,
                delivery: Delivery::Direct,
            },
        }
    };
    tree.on_event(&at(true));
    tree.on_event(&at(false));
    assert!(
        is_focused(field_id),
        "the field was hidden when asked and shown by the end of the event"
    );
}

/// A request judged later still refuses a field that stayed hidden.
#[test]
fn a_field_still_hidden_after_the_event_is_not_focused() {
    use layout_core::LayoutStyle;
    use reactive_core::{batch, signal};
    use renderer_core::{Color, TextStyle};

    use crate::layout_item::LayoutItem;
    use crate::{Input, style_follows};

    crate::context::reset_layout_runtime();
    clear();
    let field = Input::new(
        signal(String::new()),
        Lines::One,
        LayoutStyle::new(),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap();
    let field_id = field.focus_id();
    style_follows(field.layout_node(), || LayoutStyle::new().display_none());
    batch(|| request(field_id));
    assert!(!is_focused(field_id));
}

fn field_shown_by(shown: reactive_core::RwSignal<bool>) -> crate::Input {
    use layout_core::LayoutStyle;
    use renderer_core::{Color, TextStyle};

    use crate::layout_item::LayoutItem;

    let field = crate::Input::new(
        reactive_core::signal(String::new()),
        Lines::One,
        LayoutStyle::new(),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap();
    crate::style_follows(field.layout_node(), move || match shown.get() {
        true => LayoutStyle::new().width(100.0).height(20.0),
        false => LayoutStyle::new().display_none(),
    });
    field
}

/// A hidden field asked for first and shown by the end of the batch must not take focus from a field asked for after it.
#[test]
fn a_deferred_request_loses_to_a_later_one() {
    use reactive_core::{batch, signal};

    crate::context::reset_layout_runtime();
    clear();
    let shown = signal(false);
    let hidden = field_shown_by(shown);
    let visible = field_shown_by(signal(true));

    batch(|| {
        request(hidden.focus_id());
        shown.set(true);
        request(visible.focus_id());
    });

    assert!(is_focused(visible.focus_id()));
}

/// A blur after a request that is still waiting on its batch is the later word.
#[test]
fn a_deferred_request_loses_to_a_later_release_or_clear() {
    use reactive_core::{batch, signal};

    crate::context::reset_layout_runtime();
    clear();
    let shown = signal(false);
    let field = field_shown_by(shown);

    batch(|| {
        request(field.focus_id());
        shown.set(true);
        release(field.focus_id());
    });
    assert_eq!(current(), None, "released");

    shown.set(false);
    batch(|| {
        request(field.focus_id());
        shown.set(true);
        clear();
    });
    assert_eq!(current(), None, "cleared");

    shown.set(false);
    batch(|| {
        request(field.focus_id());
        shown.set(true);
    });
    assert!(
        is_focused(field.focus_id()),
        "and one nothing overrode still lands"
    );
}

/// A request waiting on its batch names an id minted by its own surface; once that surface is gone the same number names a stranger in whichever world is active.
#[test]
fn a_deferred_request_from_a_surface_that_is_gone_does_nothing() {
    use reactive_core::{batch, signal};

    crate::context::reset_layout_runtime();
    clear();
    let bystander = field_shown_by(signal(true));
    let wanted_shown = signal(false);
    let wanted = field_shown_by(wanted_shown);

    batch(|| {
        let surface = crate::Surface::new();
        surface.with_entered(|| {
            let shown = signal(false);
            let field = field_shown_by(shown);
            assert_eq!(
                field.focus_id(),
                bystander.focus_id(),
                "the two surfaces mint the same id"
            );
            request(field.focus_id());
            shown.set(true);
            drop(field);
        });
        drop(surface);
        request(wanted.focus_id());
        wanted_shown.set(true);
    });

    assert!(is_focused(wanted.focus_id()));
}

fn laid_out_box() -> crate::StyledContainer {
    use crate::context::compute_layout;
    use crate::{LayoutItem, StyledContainer};
    use layout_core::{AvailableSpace, LayoutStyle};

    let control = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap();
    compute_layout(
        control.layout_node(),
        AvailableSpace::Definite(50.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();
    control
}

#[test]
fn a_control_keeps_what_its_role_keeps_and_is_a_tab_stop() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let node = laid_out_box().layout_node();
    let id = next_id();
    register_with_role(id, FocusKind::Widget, node, Role::Slider);

    let focusable = focusable_of(id, Role::Slider, None);
    assert!(focusable.tab_stop);
    assert_eq!(focusable.consumes, Role::Slider.consumed_keys());
}

#[test]
fn a_disclosure_says_what_it_shows_as_its_own_state_and_a_button_as_expanded() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let open = reactive_core::signal(true);
    let node = laid_out_box().layout_node();
    let disclosure = next_id();
    register_with_role(disclosure, FocusKind::Widget, node, Role::Disclosure);
    set_expanded(disclosure, move || open.get());
    let button = next_id();
    register_with_role(button, FocusKind::Widget, node, Role::Button);
    set_expanded(button, move || open.get());

    assert_eq!(toggled_state(disclosure), Some(Toggled::On));
    assert_eq!(expanded_state(disclosure), None);
    assert_eq!(
        toggled_state(button),
        None,
        "a button opening something is not pressed"
    );
    assert_eq!(expanded_state(button), Some(true));
    open.set(false);
    assert_eq!(toggled_state(disclosure), Some(Toggled::Off));
    assert_eq!(expanded_state(button), Some(false));
}

#[test]
fn a_declared_set_replaces_the_role_s() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let node = laid_out_box().layout_node();
    let id = next_id();
    register_with_role(id, FocusKind::Widget, node, Role::Button);

    let declared = ConsumedKeys::ARROW_DOWN | ConsumedKeys::ACTIVATION;
    assert_eq!(
        focusable_of(id, Role::Button, Some(declared)).consumes,
        declared
    );
}

#[test]
fn a_control_driven_by_another_keeps_its_keys_without_being_a_stop() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let node = laid_out_box().layout_node();
    let id = next_id();
    register_presented(id, node, Role::MenuItem, || {});

    let focusable = focusable_of(id, Role::MenuItem, None);
    assert!(!focusable.tab_stop);
    assert_eq!(focusable.consumes, Role::MenuItem.consumed_keys());
}

#[test]
fn an_id_nobody_registered_is_no_stop_and_keeps_nothing() {
    assert_eq!(
        focusable_of(next_id(), Role::Slider, None),
        Focusable::default()
    );
}

#[test]
fn inside_a_modal_that_holds_focus_tab_is_kept() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let node = laid_out_box().layout_node();
    let id = next_id();
    register_with_role(id, FocusKind::Widget, node, Role::Button);
    let open = reactive_core::signal(true);
    let scope = register_scope(node, move || open.get(), Walked::Trapped);

    assert!(
        focusable_of(id, Role::Button, None)
            .consumes
            .contains(ConsumedKeys::TAB),
        "stepping inside the trap is Telar's"
    );
    open.set(false);
    let closed = focusable_of(id, Role::Button, None);
    assert!(!closed.consumes.contains(ConsumedKeys::TAB));
    unregister_scope(scope);
}

/// A caller waiting on modal layers hears of one built after it first asked, of it being put away and shown again, and of it going; a layer that holds nothing in is no modal one.
#[test]
fn modal_layer_up_follows_layers_built_shown_and_withdrawn() {
    use crate::LayoutItem;
    use std::cell::RefCell;
    use std::rc::Rc;
    crate::context::reset_layout_runtime();
    clear();
    let heard = Rc::new(RefCell::new(Vec::new()));
    reactive_core::effect({
        let heard = heard.clone();
        move || heard.borrow_mut().push(modal_layer_up())
    });
    let node = laid_out_box().layout_node();
    let tooltip = register_scope(node, || true, Walked::InPlace);
    let open = reactive_core::signal(true);
    let dialog = register_scope(node, move || open.get(), Walked::Trapped);
    open.set(false);
    open.set(true);
    unregister_scope(dialog);
    unregister_scope(tooltip);
    let mut heard = heard.borrow().clone();
    heard.dedup();
    assert_eq!(heard, [false, true, false, true, false]);
}

#[test]
fn a_control_outside_a_modal_is_a_stop_again_once_the_modal_goes() {
    use crate::LayoutItem;
    use std::cell::RefCell;
    use std::rc::Rc;
    crate::context::reset_layout_runtime();
    clear();
    let node = laid_out_box().layout_node();
    let id = next_id();
    register_at(id, FocusKind::Widget, node);
    let heard = Rc::new(RefCell::new(Vec::new()));
    reactive_core::effect({
        let heard = heard.clone();
        move || {
            heard
                .borrow_mut()
                .push(focusable_of(id, Role::Button, None).tab_stop)
        }
    });
    let modal_node = laid_out_box().layout_node();
    let dialog = register_scope(modal_node, || true, Walked::Trapped);
    unregister_scope(dialog);
    let mut heard = heard.borrow().clone();
    heard.dedup();
    assert_eq!(heard, [true, false, true]);
}

#[test]
fn a_host_focus_move_becomes_telar_s() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let node = laid_out_box().layout_node();
    let id = next_id();
    register_at(id, FocusKind::Widget, node);
    clear();

    assert!(follow_box(renderer_core::ElementId(node.into())));
    assert_eq!(current(), Some(id));
    assert!(is_focus_visible(id), "a Tab the host walked shows the ring");
    assert!(
        !follow_box(renderer_core::ElementId(node.into())),
        "the move reported for focus already there changes nothing"
    );
}

#[test]
fn a_host_focus_move_echoing_a_tap_keeps_the_ring_off() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let node = laid_out_box().layout_node();
    let id = next_id();
    register_at(id, FocusKind::Widget, node);

    request_from_pointer(id);
    follow_box(renderer_core::ElementId(node.into()));
    assert!(is_focused(id));
    assert!(!is_focus_visible(id));
}

#[test]
fn a_host_focusing_the_box_pressed_takes_nothing_from_what_the_press_moved_focus_to() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let (button, menu) = (laid_out_box().layout_node(), laid_out_box().layout_node());
    let (button_id, menu_id) = (next_id(), next_id());
    register_at(button_id, FocusKind::Widget, button);
    register_at(menu_id, FocusKind::Widget, menu);
    clear();
    let button_focused = || follow_box(renderer_core::ElementId(button.into()));

    let source = platform_core::PointerSource::Mouse;
    crate::observe_pointer(&platform_core::Event::PointerPressed {
        x: 0.0,
        y: 0.0,
        button: platform_core::PointerButton::Primary,
        source: source.clone(),
        count: None,
    });
    request_from_pointer(button_id);
    request(menu_id);
    assert!(!button_focused());
    assert_eq!(current(), Some(menu_id));

    crate::observe_pointer(&platform_core::Event::PointerReleased {
        x: 0.0,
        y: 0.0,
        button: platform_core::PointerButton::Primary,
        source,
        delivery: platform_core::Delivery::Direct,
    });
    assert!(button_focused(), "once let go, a move is the person's");
    assert_eq!(current(), Some(button_id));
}

#[test]
fn a_host_focus_move_to_no_known_box_changes_nothing() {
    let id = next_id();
    register_as(id, FocusKind::Widget);
    request(id);

    assert!(!follow_box(renderer_core::ElementId(u64::MAX)));
    assert_eq!(current(), Some(id));
}

/// Focus handed on keeps showing as it showed where it came from: a menu opened from a pressed button shows no ring, one opened from a button Tab reached does.
#[test]
fn focus_passed_on_shows_as_the_focus_it_takes_over() {
    clear();
    let opener = next_id();
    register_as(opener, FocusKind::Widget);
    let menu = next_id();
    register_as(menu, FocusKind::Widget);

    request_from_pointer(opener);
    pass_to(menu);
    assert!(is_focused(menu));
    assert!(!is_focus_visible(menu));

    request(opener);
    pass_to(menu);
    assert!(is_focus_visible(menu));

    unregister(opener);
    unregister(menu);
}

/// `:focus-visible` makes the same exception: a tap on a button needs no ring, but a tap on a field is the start of typing, and the caret alone blinks out half the time.
#[test]
fn a_text_entry_shows_focus_however_it_was_reached() {
    clear();
    let button = next_id();
    register_as(button, FocusKind::Widget);
    let field = next_id();
    register_as(field, FocusKind::TextEntry);

    request_from_pointer(button);
    assert!(!is_focus_visible(button));
    request_from_pointer(field);
    assert!(is_focus_visible(field));
    request(field);
    assert!(is_focus_visible(field));

    unregister(button);
    unregister(field);
}

#[test]
fn a_fresh_layout_runtime_forgets_the_focusables_of_the_tree_it_replaced() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    let (old_node, built) = crate::OwnedBuild::run(|| laid_out_box().layout_node());
    let old = next_id();
    register_with_role(old, FocusKind::Widget, old_node, Role::Splitter);
    let scope = register_scope(old_node, || false, Walked::InPlace);
    request(old);
    let token = next_id();
    register_as(token, FocusKind::Widget);

    drop(built);
    crate::context::reset_layout_runtime();
    let (node, _built) = crate::OwnedBuild::run(|| laid_out_box().layout_node());
    assert_eq!(
        node, old_node,
        "the fresh runtime hands the same id out again"
    );
    let id = next_id();
    register_with_role(id, FocusKind::Widget, node, Role::Button);

    let exposed: Vec<FocusId> = exposed().iter().map(|e| e.id).collect();
    assert_eq!(
        exposed,
        vec![id],
        "only the new tree's control is announced"
    );
    assert_eq!(current(), None, "focus left with the tree that held it");
    assert!(
        is_registered(token),
        "an id naming no node is not the tree's"
    );
    unregister_scope(scope);
    unregister(old);
    unregister(token);
    unregister(id);
}

/// What a menu or a dialog gives back as it closes is focus as the last press or key left it, however it was held before: a button Tab reached comes back without its ring after a press inside, one a press focused with it after a key inside.
#[test]
fn remembered_focus_comes_back_as_the_last_press_or_key_left_it() {
    clear();
    let opener = next_id();
    register_as(opener, FocusKind::Widget);
    let inside = next_id();
    register_as(inside, FocusKind::Widget);

    request(opener);
    let back = remember().expect("something is focused");
    request_from_pointer(inside);
    back.restore();
    assert!(is_focused(opener));
    assert!(
        !is_focus_visible(opener),
        "a press was the last word, so no ring"
    );

    request_from_pointer(opener);
    let back = remember().expect("something is focused");
    request(inside);
    back.restore();
    assert!(
        is_focus_visible(opener),
        "a key was the last word, so the ring"
    );

    let back = remember().expect("something is focused");
    unregister(opener);
    request(inside);
    back.restore();
    assert!(
        is_focused(inside),
        "a widget that is gone takes nothing back"
    );

    clear();
    assert_eq!(remember(), None);
    unregister(inside);
}

/// A modifier or a lock key alone leaves the pointer in charge, so Shift held for Shift+click shows no ring; a key pressed with it, as Shift+Tab, brings the ring back.
#[test]
fn only_a_key_beyond_a_modifier_or_a_lock_brings_the_ring_back() {
    clear();
    let id = next_id();
    register_as(id, FocusKind::Widget);
    request_from_pointer(id);
    let shift = ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    };
    let key = |key: NamedKey, modifiers: ModifiersState| {
        Event::KeyPressed(KeyPress::typed(Key::Named(key)).with_modifiers(modifiers))
    };

    crate::dispatch_overlays(&Event::ModifiersChanged { modifiers: shift });
    assert!(!is_focus_visible(id), "Shift held alone");
    crate::dispatch_overlays(&key(NamedKey::CapsLock, ModifiersState::default()));
    assert!(!is_focus_visible(id), "Caps Lock");

    crate::dispatch_overlays(&key(NamedKey::Tab, shift));
    assert!(is_focus_visible(id), "Shift+Tab");
    crate::dispatch_overlays(&Event::ModifiersChanged {
        modifiers: ModifiersState::default(),
    });
    unregister(id);
}

/// Any press offered to a surface is the pointer taking over, whatever its button and whether a mouse or a finger made it, before anything takes it: focus shows no ring after it until a key brings the ring back.
#[test]
fn any_press_takes_the_ring_away() {
    use platform_core::{Delivery, PointerButton, PointerSource};
    clear();
    let id = next_id();
    register_as(id, FocusKind::Widget);
    let presses = [
        (PointerButton::Primary, PointerSource::Mouse),
        (PointerButton::Secondary, PointerSource::Mouse),
        (PointerButton::Primary, PointerSource::Touch { id: 1 }),
    ];
    for (button, source) in presses {
        request(id);
        assert!(is_focus_visible(id), "the keyboard put it there");
        crate::dispatch_overlays(&Event::PointerPressed {
            x: 0.0,
            y: 0.0,
            button,
            source: source.clone(),
            count: None,
        });
        crate::dispatch_overlays(&Event::PointerReleased {
            x: 0.0,
            y: 0.0,
            button,
            source: source.clone(),
            delivery: Delivery::Direct,
        });
        assert!(is_focused(id), "{button:?} by {source:?} moves no focus");
        assert!(!is_focus_visible(id), "{button:?} by {source:?}");
    }
    unregister(id);
}

/// A popup closing gives the keyboard back only when the keyboard is still inside it or nowhere: one that went somewhere else on its own stays there.
#[test]
fn the_keyboard_is_left_within_a_region_while_inside_it_or_nowhere() {
    use crate::container::Container;
    use crate::context::{compute_layout, reset_layout_runtime};
    use crate::{LayoutItem, box_item};
    use layout_core::{AvailableSpace, LayoutStyle};

    reset_layout_runtime();
    clear();
    let inside = laid_out_box().on_focus(|_| {});
    let inside_id = inside.focus_id().expect("focusable");
    let region = Container::new(LayoutStyle::new(), vec![box_item(inside)]).unwrap();
    let outside = laid_out_box().on_focus(|_| {});
    let outside_id = outside.focus_id().expect("focusable");
    compute_layout(
        region.layout_node(),
        AvailableSpace::Definite(50.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();

    assert!(left_within(region.layout_node()), "nowhere");
    request(inside_id);
    assert!(left_within(region.layout_node()), "inside it");
    request(outside_id);
    assert!(!left_within(region.layout_node()), "gone elsewhere");
    clear();
}

/// A box around controls it did not build finds them by where they are, and hears when the keyboard reaches one of them; a press that focuses one shows no ring, so it does not count.
#[test]
fn a_region_finds_its_controls_and_shows_focus_only_when_the_keyboard_is_inside() {
    use crate::container::Container;
    use crate::context::{compute_layout, reset_layout_runtime};
    use crate::{LayoutItem, box_item};
    use layout_core::{AvailableSpace, LayoutStyle};

    reset_layout_runtime();
    clear();
    let inside = laid_out_box().on_focus(|_| {});
    let inside_id = inside.focus_id().expect("focusable");
    let region = Container::new(LayoutStyle::new(), vec![box_item(inside)]).unwrap();
    let outside = laid_out_box().on_focus(|_| {});
    let outside_id = outside.focus_id().expect("focusable");
    compute_layout(
        region.layout_node(),
        AvailableSpace::Definite(50.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();
    let region = region.layout_node();

    assert_eq!(controls_within(region), vec![inside_id]);
    assert!(!shows_focus_within(region), "nothing is focused");
    request(inside_id);
    assert!(shows_focus_within(region), "Tab reached the control inside");
    request_from_pointer(inside_id);
    assert!(!shows_focus_within(region), "a press shows no ring");
    request(outside_id);
    assert!(!shows_focus_within(region), "the keyboard went elsewhere");
    clear();
}

fn three_stops() -> [FocusId; 3] {
    clear();
    let stops = [next_id(), next_id(), next_id()];
    for id in stops {
        register_as(id, FocusKind::Widget);
    }
    stops
}

fn forget(stops: &[FocusId]) {
    clear();
    for &id in stops {
        unregister(id);
    }
}

#[test]
fn a_wrapping_boundary_carries_tab_from_the_last_stop_to_the_first() {
    let stops @ [first, _, last] = three_stops();
    set_boundary(FocusBoundary::Wrap);

    request(last);
    assert_eq!(tab_leaves(), TabLeaves::default());
    focus_next();
    assert_eq!(current(), Some(first));
    focus_previous();
    assert_eq!(current(), Some(last));
    assert_eq!(take_departure(), None);
    forget(&stops);
}

#[test]
fn a_releasing_boundary_lets_tab_leave_past_either_end() {
    let stops @ [first, middle, last] = three_stops();
    set_boundary(FocusBoundary::Release);

    request(last);
    assert_eq!(
        tab_leaves(),
        TabLeaves {
            forward: true,
            backward: false
        },
        "Tab from the last stop leaves, Shift+Tab does not"
    );
    focus_next();
    assert_eq!(current(), None, "nothing is left focused inside");
    assert_eq!(take_departure(), Some(Travel::Forward));

    request(first);
    assert_eq!(
        tab_leaves(),
        TabLeaves {
            forward: false,
            backward: true
        }
    );
    focus_previous();
    assert_eq!(current(), None);
    assert_eq!(take_departure(), Some(Travel::Backward));

    request(middle);
    assert_eq!(tab_leaves(), TabLeaves::default());
    forget(&stops);
}

#[test]
fn a_releasing_boundary_with_nothing_to_focus_lets_tab_leave_both_ways() {
    clear();
    set_boundary(FocusBoundary::Release);
    assert_eq!(
        tab_leaves(),
        TabLeaves {
            forward: true,
            backward: true
        }
    );
}

#[test]
fn a_releasing_boundary_still_wraps_inside_a_modal() {
    use crate::LayoutItem;
    crate::context::reset_layout_runtime();
    clear();
    set_boundary(FocusBoundary::Release);
    let node = laid_out_box().layout_node();
    let (first, last) = (next_id(), next_id());
    register_with_role(first, FocusKind::Widget, node, Role::Button);
    register_with_role(last, FocusKind::Widget, node, Role::Button);
    let scope = register_scope(node, || true, Walked::Trapped);

    request(last);
    assert_eq!(tab_leaves(), TabLeaves::default());
    focus_next();
    assert_eq!(current(), Some(first), "Tab stays inside the layer");
    assert_eq!(take_departure(), None);

    unregister_scope(scope);
    forget(&[first, last]);
}

/// A reader asking for a control scrolled out of sight gets it shown: the scroll it sits in moves until the control is inside the view.
#[test]
fn scroll_into_view_brings_a_control_below_the_view_into_it() {
    use crate::context::{compute_layout, relayout_if_dirty};
    use crate::{Container, LayoutItem, LayoutScrollArea, StyledContainer, box_item};
    use layout_core::{AvailableSpace, LayoutStyle};

    crate::context::reset_layout_runtime();
    clear();
    let made: Rc<std::cell::Cell<Option<(FocusId, NodeId)>>> = Rc::default();
    let sink = Rc::clone(&made);
    let scroll =
        LayoutScrollArea::new_with(LayoutStyle::new().width(100.0).height(100.0), move |_| {
            let spacer = Container::new(LayoutStyle::new().width(100.0).height(400.0), vec![])?;
            let control = StyledContainer::new(
                LayoutStyle::new().width(50.0).height(20.0),
                |_r| renderer_core::RectStyle::default(),
                vec![],
            )?
            .stop(Role::Button);
            sink.set(Some((
                control.focus_id().expect("a control holds focus"),
                control.layout_node(),
            )));
            Ok(box_item(Container::new(
                LayoutStyle::column(),
                vec![box_item(spacer), box_item(control)],
            )?))
        })
        .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let (id, control) = made.get().expect("the content was built");
    let view = crate::visible_rect(scroll.layout_node()).expect("the scroll is laid out");
    let shown = || {
        let at = crate::visible_rect(control).expect("the control is laid out");
        at.y >= view.y && at.y + at.height <= view.y + view.height
    };
    assert!(!shown(), "the control starts below the view");

    assert!(perform(id, AccessAction::ScrollIntoView));
    relayout_if_dirty();
    reactive_core::batch(|| {});
    assert!(shown(), "asking for it scrolled it into the view");
    clear();
}

/// Asks with `ask` for each of ten controls of a scroll taller than the one around it, under a title there, and checks that each is then seen whole.
fn each_is_seen_through_a_scroll_taller_than_the_one_around_it(ask: fn(FocusId)) {
    use crate::context::{compute_layout, relayout_if_dirty};
    use crate::{Container, LayoutItem, LayoutScrollArea, StyledContainer, box_item};
    use layout_core::{AvailableSpace, LayoutStyle};

    const VIEW: f32 = 60.0;
    crate::context::reset_layout_runtime();
    clear();
    let made: Rc<RefCell<Vec<(FocusId, NodeId)>>> = Rc::default();
    let sink = Rc::clone(&made);
    let outer =
        LayoutScrollArea::new_with(LayoutStyle::new().width(100.0).height(VIEW), move |_| {
            let title = Container::new(LayoutStyle::new().height(80.0).shrink(0.0), vec![])?;
            let inner = LayoutScrollArea::new_with(
                LayoutStyle::new().width(100.0).height(100.0).shrink(0.0),
                move |_| {
                    let mut controls: Vec<Box<dyn LayoutItem>> = Vec::new();
                    for _ in 0..10 {
                        let control = StyledContainer::new(
                            LayoutStyle::new().width(50.0).height(20.0).shrink(0.0),
                            |_r| renderer_core::RectStyle::default(),
                            vec![],
                        )?
                        .stop(Role::Button);
                        sink.borrow_mut().push((
                            control.focus_id().expect("a control holds focus"),
                            control.layout_node(),
                        ));
                        controls.push(box_item(control));
                    }
                    Ok(box_item(Container::new(LayoutStyle::column(), controls)?))
                },
            )?;
            Ok(box_item(Container::new(
                LayoutStyle::column(),
                vec![box_item(title), box_item(inner)],
            )?))
        })
        .unwrap();
    compute_layout(
        outer.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(VIEW),
    )
    .unwrap();
    for (nth, &(id, control)) in made.borrow().iter().enumerate() {
        ask(id);
        relayout_if_dirty();
        reactive_core::batch(|| {});
        let at = crate::visible_rect(control).expect("the control is laid out");
        assert!(
            at.y >= 0.0 && at.y + at.height <= VIEW,
            "control {nth}: {at:?}"
        );
    }
    clear();
}

#[test]
fn a_control_the_keyboard_reaches_in_a_scroll_taller_than_the_one_around_it_is_seen() {
    each_is_seen_through_a_scroll_taller_than_the_one_around_it(request);
}

#[test]
fn a_control_a_reader_asks_for_in_a_scroll_taller_than_the_one_around_it_is_seen() {
    each_is_seen_through_a_scroll_taller_than_the_one_around_it(|id| {
        assert!(perform(id, AccessAction::ScrollIntoView));
    });
}

/// A column of `count` 40px controls in a scroll 200px tall, and the scroll's viewport.
fn scrolled_controls(
    count: usize,
) -> (crate::LayoutScrollArea, Vec<FocusId>, crate::ScrollViewport) {
    use crate::context::{compute_layout, reset_layout_runtime};
    use crate::{Container, LayoutItem, StyledContainer, box_item};
    use layout_core::{AvailableSpace, LayoutStyle};

    reset_layout_runtime();
    clear();
    let mut ids = Vec::new();
    let mut handed = None;
    let scroll = crate::LayoutScrollArea::new_with(
        LayoutStyle::new().width(100.0).height(200.0),
        |viewport| {
            handed = Some(viewport);
            let controls = (0..count)
                .map(|_| {
                    let control = StyledContainer::new(
                        LayoutStyle::new().width(100.0).height(40.0).shrink(0.0),
                        |_r| renderer_core::RectStyle::default(),
                        vec![],
                    )?
                    .stop(Role::Button);
                    ids.push(control.focus_id().expect("a control takes focus"));
                    Ok(box_item(control))
                })
                .collect::<Result<Vec<_>, layout_core::LayoutError>>()?;
            Ok(box_item(Container::new(
                LayoutStyle::new().flex_column(),
                controls,
            )?))
        },
    )
    .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    (scroll, ids, handed.expect("the builder ran"))
}

/// Focus arriving from the keyboard or the application on a control scrolled out of view brings it into view, as Tab does in a document; one the pointer pressed is already under it, and the view stays.
#[test]
fn focus_given_without_the_pointer_brings_the_control_into_view() {
    let (_scroll, ids, viewport) = scrolled_controls(20);
    request(ids[12]);
    reactive_core::batch(|| {});
    assert_eq!(viewport.peek_offset().1, 13.0 * 40.0 - 200.0);
    request(ids[13]);
    reactive_core::batch(|| {});
    assert_eq!(
        viewport.peek_offset().1,
        14.0 * 40.0 - 200.0,
        "Tab past the edge follows it"
    );
    viewport.scroll_to(0.0, 0.0);
    request_from_pointer(ids[19]);
    reactive_core::batch(|| {});
    assert_eq!(viewport.peek_offset().1, 0.0);
    clear();
}

/// What reads whether one control holds focus runs again when that control gains or loses it, not whenever focus moves between two others: a move of focus on a page of thousands of controls costs the two it moved between.
#[test]
fn a_move_of_focus_reaches_only_the_controls_it_moves_between() {
    let (_scroll, ids, _viewport) = scrolled_controls(5);
    let runs: Vec<Rc<std::cell::Cell<usize>>> = ids
        .iter()
        .map(|&id| {
            let runs = Rc::new(std::cell::Cell::new(0));
            let counted = Rc::clone(&runs);
            effect(move || {
                is_focused(id);
                counted.set(counted.get() + 1);
            });
            runs
        })
        .collect();
    let before: Vec<usize> = runs.iter().map(|runs| runs.get()).collect();
    request(ids[1]);
    request(ids[3]);
    reactive_core::batch(|| {});
    let after: Vec<usize> = runs.iter().map(|runs| runs.get()).collect();
    let moved: Vec<usize> = before
        .iter()
        .zip(&after)
        .map(|(was, now)| now - was)
        .collect();
    assert_eq!(moved, vec![0, 2, 0, 1, 0]);
    assert!(is_focused(ids[3]) && !is_focused(ids[1]));
    clear();
}

/// What reads whether the keyboard is inside one box runs again when focus enters or leaves that box, not whenever focus moves between two controls outside it: a hint on every row of a long page, each following its own row, costs a move of focus the rows it moved between.
#[test]
fn a_move_of_focus_reaches_only_the_boxes_it_enters_and_leaves() {
    let (_scroll, ids, _viewport) = scrolled_controls(5);
    let boxes: Vec<NodeId> = ids
        .iter()
        .map(|&id| node_of(id).expect("a control stands on a box"))
        .collect();
    let runs: Vec<Rc<std::cell::Cell<usize>>> = boxes
        .iter()
        .map(|&node| {
            let runs = Rc::new(std::cell::Cell::new(0));
            let counted = Rc::clone(&runs);
            effect(move || {
                shows_focus_within(node);
                counted.set(counted.get() + 1);
            });
            runs
        })
        .collect();
    let before: Vec<usize> = runs.iter().map(|runs| runs.get()).collect();
    request(ids[1]);
    request(ids[3]);
    reactive_core::batch(|| {});
    let after: Vec<usize> = runs.iter().map(|runs| runs.get()).collect();
    let moved: Vec<usize> = before
        .iter()
        .zip(&after)
        .map(|(was, now)| now - was)
        .collect();
    assert_eq!(moved, vec![0, 2, 0, 1, 0]);
    assert!(shows_focus_within(boxes[3]) && !shows_focus_within(boxes[1]));
    clear();
    assert!(
        !shows_focus_within(boxes[3]),
        "and leaving every box empties the one it was in"
    );
}

#[test]
fn what_a_box_was_asked_about_focus_goes_with_what_built_it() {
    use crate::LayoutItem;

    crate::context::reset_layout_runtime();
    clear();
    let signals_left = || {
        let view = reactive_core::owner_scope();
        let control = laid_out_box().on_focus(|_| {});
        let (id, node) = (
            control.focus_id().expect("focusable"),
            control.layout_node(),
        );
        let asking = reactive_core::owner_scope();
        assert!(!holds_focus_within(node));
        reactive_core::dispose_owner(asking.id());
        drop(asking);
        request(id);
        assert!(holds_focus_within(node), "it outlives who asked first");
        clear();
        drop(control);
        reactive_core::dispose_owner(view.id());
        reactive_core::live_signal_count()
    };
    let after_one = signals_left();
    assert_eq!(signals_left(), after_one);
}

#[test]
fn a_tracked_node_is_read_again_when_the_control_registers_gains_its_node_or_leaves() {
    crate::context::reset_layout_runtime();
    let (node, _) = crate::context::new_leaf(layout_core::LayoutStyle::new()).unwrap();
    let id = next_id();
    let seen = Rc::new(std::cell::Cell::new(Some(node)));
    let wrote = seen.clone();
    effect(move || wrote.set(use_node_of(id)));
    assert_eq!(seen.get(), None);

    register_as(id, FocusKind::Widget);
    assert_eq!(seen.get(), None, "registered without a node");
    register_at(id, FocusKind::Widget, node);
    assert_eq!(seen.get(), Some(node), "the node it gained");
    unregister(id);
    assert_eq!(seen.get(), None, "left the order");
}

use crate::OwnedBuild;
use crate::context::reset_layout_runtime;
use crate::focus_ring::focus_ring;
use std::cell::{Cell, RefCell};
use std::num::NonZeroU32;
use std::rc::Rc;

use layout_core::AvailableSpace;
use platform_core::{Delivery, PointerButton, PointerSource, PressCount, WindowCommand};
use renderer_core::{Border, Color, ShapeStyle};
use theme_core::{ThemeTokens, set_theme, use_theme};

use super::*;
use platform_core::ScrollDelta;

#[test]
fn box_transform_identity_is_none() {
    let r = Rect {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    };
    assert!(
        box_transform(r, 0.0, 1.0, 1.0, 0.0, 0.0).is_none(),
        "an identity transform is nothing to apply"
    );
}

#[test]
fn box_transform_scale_pivots_on_center() {
    let r = Rect {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    };
    // scale_around(2, 2, 50, 50) pins the center, so e = f = 50 - 2*50 = -50.
    assert_eq!(
        box_transform(r, 0.0, 2.0, 2.0, 0.0, 0.0).unwrap(),
        Transform::scale_around(2.0, 2.0, 50.0, 50.0)
    );
}

#[test]
fn box_transform_translate_offsets_origin() {
    let r = Rect {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    };
    assert_eq!(
        box_transform(r, 0.0, 1.0, 1.0, 8.0, -4.0).unwrap(),
        Transform::translate(8.0, -4.0)
    );
}
use crate::container::Container;
use crate::context::{compute_layout, layout_signal};

/// The three halves a control is made of, asserted together because that is the whole reason they are one call: Tab reaches it, Enter fires it, and it says what it is. Nine catalog components had none of the three while compiling and looking correct, which is what a split API buys you.
#[test]
fn a_control_joins_the_tab_order_answers_enter_and_says_what_it_is() {
    use std::cell::Cell;

    reset_layout_runtime();
    focus::clear();
    let fired: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    let sink = fired.clone();
    let mut card = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(focus::Role::CheckBox)
    .on_press(move |_| sink.set(sink.get() + 1));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(80.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();

    focus::focus_next();
    assert!(focus::current().is_some(), "Tab reaches it");

    let key = |named| Event::KeyPressed {
        key: Key::Named(named),
        modifiers: platform_core::ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    };
    assert_eq!(card.on_event(&key(NamedKey::Enter)), EventResult::Handled);
    assert_eq!(card.on_event(&key(NamedKey::Space)), EventResult::Handled);
    assert_eq!(fired.get(), 2, "Enter and Space each fire the press");

    let exposed = focus::exposed();
    assert_eq!(exposed.len(), 1);
    assert_eq!(exposed[0].role, focus::Role::CheckBox);
    assert!(exposed[0].enabled, "a control joins the tab order enabled");
}

fn key_event(named: NamedKey) -> Event {
    Event::KeyPressed {
        key: Key::Named(named),
        modifiers: platform_core::ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

/// A focused control whose press counts into the returned cell, built by `build` from a bare box.
fn pressable_control(
    build: impl FnOnce(StyledContainer) -> StyledContainer,
) -> (StyledContainer, Rc<Cell<u32>>, OwnedBuild) {
    reset_layout_runtime();
    focus::clear();
    let fired: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    let sink = fired.clone();
    let (card, built) = OwnedBuild::run(|| {
        build(
            StyledContainer::new(
                LayoutStyle::new().width(80.0).height(30.0),
                |_r| RectStyle::default(),
                vec![],
            )
            .unwrap(),
        )
        .on_press(move |_| sink.set(sink.get() + 1))
    });
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(80.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();
    focus::focus_next();
    (card, fired, built)
}

/// A control that handles its own keys hears them first, and is still pressed by an activation key its handler leaves: a tab that walks with the arrows is chosen by Enter and Space.
#[test]
fn a_control_s_own_key_handler_goes_first_and_what_it_leaves_still_presses_it() {
    let heard: Rc<std::cell::RefCell<Vec<NamedKey>>> = Rc::default();
    let log = heard.clone();
    let (mut card, fired, _built) = pressable_control(|card| {
        card.stop(focus::Role::Tab)
            .consumes_keys(|| ConsumedKeys::ACTIVATION | ConsumedKeys::ARROWS)
            .on_key(move |key: &Key| {
                let Key::Named(named) = key else {
                    return false;
                };
                log.borrow_mut().push(named.clone());
                *named == NamedKey::ArrowRight
            })
    });

    assert_eq!(
        card.on_event(&key_event(NamedKey::ArrowRight)),
        EventResult::Handled
    );
    assert_eq!(fired.get(), 0, "a key the handler took presses nothing");
    assert_eq!(
        card.on_event(&key_event(NamedKey::Enter)),
        EventResult::Handled
    );
    assert_eq!(
        card.on_event(&key_event(NamedKey::Space)),
        EventResult::Handled
    );
    assert_eq!(
        fired.get(),
        2,
        "Enter and Space, left by the handler, press it"
    );
    assert_eq!(
        *heard.borrow(),
        [NamedKey::ArrowRight, NamedKey::Enter, NamedKey::Space],
        "the handler heard every key first"
    );
}

/// A handler that takes Enter keeps it: the press does not fire as well, which is how a dropdown confirms its highlighted row rather than shutting and reopening.
#[test]
fn an_activation_key_the_control_s_handler_takes_does_not_also_press_it() {
    let (mut card, fired, _built) = pressable_control(|card| {
        card.stop(focus::Role::ComboBox)
            .on_key(|key: &Key| matches!(key, Key::Named(NamedKey::Enter)))
    });
    assert_eq!(
        card.on_event(&key_event(NamedKey::Enter)),
        EventResult::Handled
    );
    assert_eq!(fired.get(), 0);
}

/// Only an activation key the control keeps presses it, so one it hands back to its host is never taken here too.
#[test]
fn a_control_is_pressed_only_by_the_activation_keys_it_keeps() {
    let (mut slider, fired, built) = pressable_control(|card| card.stop(focus::Role::Slider));
    assert_eq!(
        slider.on_event(&key_event(NamedKey::Enter)),
        EventResult::Ignored
    );
    assert_eq!(
        slider.on_event(&key_event(NamedKey::Space)),
        EventResult::Ignored
    );
    assert_eq!(fired.get(), 0, "a slider keeps neither");
    drop(built);

    let (mut button, fired, _built) = pressable_control(|card| {
        card.stop(focus::Role::Button)
            .consumes_keys(|| ConsumedKeys::ENTER)
    });
    assert_eq!(
        button.on_event(&key_event(NamedKey::Space)),
        EventResult::Ignored
    );
    assert_eq!(
        button.on_event(&key_event(NamedKey::Enter)),
        EventResult::Handled
    );
    assert_eq!(
        fired.get(),
        1,
        "a button declaring Enter alone is pressed by Enter alone"
    );
}

/// And what it must *not* do. A scrim, a click-away backdrop and a drag surface all take presses, and none of them is a place the keyboard should stop — so a press on its own still buys nothing.
#[test]
fn a_press_handler_alone_is_not_a_control() {
    reset_layout_runtime();
    focus::clear();
    let mut card = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(|_| {});
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(80.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();

    focus::focus_next();
    assert!(focus::exposed().is_empty(), "it is not a tab stop");
    assert_eq!(
        card.on_event(&Event::KeyPressed {
            key: Key::Named(NamedKey::Enter),
            modifiers: platform_core::ModifiersState::default(),
            unmodified: None,
            delivery: Delivery::Direct,
        }),
        EventResult::Ignored,
        "and Enter is left for whoever else wanted it"
    );
}

fn press(x: f64, y: f64, source: PointerSource) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source,
        count: None,
    }
}
fn release(x: f64, y: f64, source: PointerSource) -> Event {
    Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source,
        delivery: Delivery::Direct,
    }
}

/// **A strip is draggable even where the thing under the pointer is pressable.** A row of tabs that can be clicked *and* dragged into another order is the ordinary shape of a reorderable list, and the press was standing the parent's drag down the instant a child took it — so the threshold was never reached and the strip could only be dragged by its gaps.
///
/// What the child takes is the tap. The stroke is still the box's, and the child's own tap is canceled by its slop once the stroke has committed to being a drag.
#[test]
fn a_child_that_takes_the_press_does_not_take_the_drag_with_it() {
    reset_layout_runtime();
    let dragged: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    let sink = dragged.clone();
    let tab = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(|_| {});
    let mut strip = StyledContainer::new(
        LayoutStyle::new().flex_row().width(100.0).height(30.0),
        |_r| RectStyle::default(),
        vec![Box::new(tab)],
    )
    .unwrap()
    .drag_threshold(4.0)
    .on_drag(move |_x, _y| sink.set(sink.get() + 1));
    compute_layout(
        strip.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();

    strip.on_event(&press(10.0, 15.0, PointerSource::Mouse));
    strip.on_event(&Event::PointerMoved {
        x: 60.0,
        y: 15.0,
        source: PointerSource::Mouse,
    });

    assert!(
        dragged.get() > 0,
        "la pulsación del hijo se llevó el arrastre del padre"
    );
}

/// A box dragged along with the pointer carries what it holds under it, so the stroke never leaves a child's tap slop: once past the box's threshold the stroke is a drag, and letting go presses nothing it holds.
#[test]
fn a_stroke_that_became_a_drag_presses_nothing_inside_the_box_however_short() {
    reset_layout_runtime();
    let (dragged, pressed) = (Rc::new(Cell::new(0_u32)), Rc::new(Cell::new(0_u32)));
    let (drag_sink, press_sink) = (dragged.clone(), pressed.clone());
    let button = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| press_sink.set(press_sink.get() + 1));
    let mut panel = StyledContainer::new(
        LayoutStyle::new().flex_row().width(100.0).height(30.0),
        |_r| RectStyle::default(),
        vec![Box::new(button)],
    )
    .unwrap()
    .drag_threshold(crate::DRAG_THRESHOLD)
    .on_drag(move |_x, _y| drag_sink.set(drag_sink.get() + 1));
    compute_layout(
        panel.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();
    let stroke = |panel: &mut StyledContainer, to: f64| {
        panel.on_event(&press(10.0, 15.0, PointerSource::Mouse));
        panel.on_event(&Event::PointerMoved {
            x: to,
            y: 15.0,
            source: PointerSource::Mouse,
        });
        panel.on_event(&release(to, 15.0, PointerSource::Mouse));
    };
    let short_of_the_tap_slop = 10.0 + f64::from(platform_core::TAP_SLOP) - 3.0;
    assert!(short_of_the_tap_slop - 10.0 > f64::from(crate::DRAG_THRESHOLD));

    stroke(&mut panel, short_of_the_tap_slop);
    assert!(dragged.get() > 0, "the stroke dragged the panel");
    assert_eq!(pressed.get(), 0, "and pressed nothing on it");

    stroke(&mut panel, 12.0);
    assert_eq!(
        pressed.get(),
        1,
        "a stroke short of the drag is still a tap"
    );
}

/// **And a box that holds the stroke stops it without pretending to drag.** The rule needs a way to be said by something that is not draggable at all — a button in a band that moves the window, a panel over a backdrop that dismisses — and saying it with an `on_drag` that does nothing is a lie about what the widget is.
#[test]
fn a_box_that_holds_the_stroke_keeps_it_from_whatever_contains_it() {
    reset_layout_runtime();
    let moved: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    let sink = moved.clone();
    let control = StyledContainer::new(
        LayoutStyle::new().width(60.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(|_| {})
    .holds_stroke();
    let mut band = StyledContainer::new(
        LayoutStyle::new().flex_row().width(200.0).height(30.0),
        |_r| RectStyle::default(),
        vec![Box::new(control)],
    )
    .unwrap()
    .on_drag(move |_x, _y| sink.set(sink.get() + 1));
    compute_layout(
        band.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();

    band.on_event(&press(30.0, 15.0, PointerSource::Mouse));
    band.on_event(&Event::PointerMoved {
        x: 80.0,
        y: 15.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(moved.get(), 0, "la banda se llevó el trazo del control");

    band.on_event(&release(80.0, 15.0, PointerSource::Mouse));
    band.on_event(&press(150.0, 15.0, PointerSource::Mouse));
    assert!(moved.get() > 0, "y donde no hay control sigue siendo suya");
}

/// **And the innermost drag owns the stroke.** The other half of the rule above: a tab that reorders sits in a band that moves the window, so a press that armed both ran two gestures at once — the tab went nowhere because the window went with it.
#[test]
fn a_drag_inside_another_one_is_the_only_one_that_runs() {
    reset_layout_runtime();
    let (inner, outer) = (Rc::new(Cell::new(0u32)), Rc::new(Cell::new(0u32)));
    let (near, far) = (inner.clone(), outer.clone());
    let tab = StyledContainer::new(
        LayoutStyle::new().width(60.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .drag_threshold(4.0)
    .on_drag(move |_x, _y| near.set(near.get() + 1));
    let mut band = StyledContainer::new(
        LayoutStyle::new().flex_row().width(200.0).height(30.0),
        |_r| RectStyle::default(),
        vec![Box::new(tab)],
    )
    .unwrap()
    .drag_threshold(4.0)
    .on_drag(move |_x, _y| far.set(far.get() + 1));
    compute_layout(
        band.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();

    // On the tab: the tab reorders and the band stays put.
    band.on_event(&press(30.0, 15.0, PointerSource::Mouse));
    band.on_event(&Event::PointerMoved {
        x: 80.0,
        y: 15.0,
        source: PointerSource::Mouse,
    });
    assert!(inner.get() > 0, "la pestaña no se arrastró");
    assert_eq!(outer.get(), 0, "y la banda se fue con ella");

    // Past the tabs, where the band is the only thing there: the band is what moves.
    band.on_event(&release(80.0, 15.0, PointerSource::Mouse));
    band.on_event(&press(150.0, 15.0, PointerSource::Mouse));
    band.on_event(&Event::PointerMoved {
        x: 190.0,
        y: 15.0,
        source: PointerSource::Mouse,
    });
    assert!(outer.get() > 0, "la banda ya no se puede arrastrar");
}

#[test]
fn on_hover_fires_on_enter_and_leave() {
    let seen: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
    let sink = seen.clone();
    reset_layout_runtime();
    let inner = Container::new(LayoutStyle::new().width(100.0).height(100.0), vec![]).unwrap();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![Box::new(inner)],
    )
    .unwrap()
    .on_hover(move |h| sink.set(Some(h)));
    let node = card.layout_node();
    compute_layout(
        node,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    card.on_event(&Event::PointerMoved {
        x: 50.0,
        y: 50.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(seen.get(), Some(true), "entering fires on_hover(true)");
    card.on_event(&Event::CursorLeft);
    assert_eq!(seen.get(), Some(false), "leaving fires on_hover(false)");
}

/// The wheel is targeted by where it happened, not by a hover the box had to have seen first — so the very first wheel over a box lands, and one over a sibling never does.
#[test]
fn on_scroll_targets_by_position_and_normalizes_lines() {
    let seen: Rc<Cell<(f32, f32)>> = Rc::new(Cell::new((0.0, 0.0)));
    let sink = seen.clone();
    reset_layout_runtime();
    let inner = Container::new(LayoutStyle::new().width(100.0).height(100.0), vec![]).unwrap();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![Box::new(inner)],
    )
    .unwrap()
    .on_scroll(move |dx, dy| sink.set((dx, dy)));
    let node = card.layout_node();
    compute_layout(
        node,
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    assert_eq!(
        card.on_event(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -30.0 },
            x: 300.0,
            y: 300.0,
            delivery: Delivery::Direct,
        }),
        EventResult::Ignored,
        "a wheel event outside the box is ignored"
    );
    assert_eq!(seen.get(), (0.0, 0.0));

    assert_eq!(
        card.on_event(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -30.0 },
            x: 50.0,
            y: 50.0,
            delivery: Delivery::Direct,
        }),
        EventResult::Handled,
        "a wheel over the box is ours, with no move having preceded it"
    );
    assert_eq!(seen.get(), (0.0, -30.0));

    card.on_event(&Event::Scrolled {
        delta: ScrollDelta::Lines { x: 0.0, y: 3.0 },
        x: 50.0,
        y: 50.0,
        delivery: Delivery::Direct,
    });
    assert_eq!(seen.get(), (0.0, 60.0));
}

#[test]
fn on_key_fires_on_key_press() {
    let count = Rc::new(Cell::new(0u32));
    let sink = count.clone();
    reset_layout_runtime();
    let inner = Container::new(LayoutStyle::new().width(10.0).height(10.0), vec![]).unwrap();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![Box::new(inner)],
    )
    .unwrap()
    .on_any_key(move |_k| sink.set(sink.get() + 1));
    card.on_event(&Event::KeyPressed {
        key: Key::Char('a'),
        modifiers: platform_core::ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    });
    assert_eq!(count.get(), 1, "a key press fires on_key");
}

/// The other half of that: a table that binds a key the runtime also uses.
///
/// A handler answering `()` never ends an event, so `Tab` did the application's action **and** entered the focus order — and the `Enter` that followed pressed whatever it had landed on. Answering `true` is what stops it there.
#[test]
fn a_key_handler_that_took_the_key_leaves_nothing_behind() {
    reset_layout_runtime();
    focus::clear();
    let taken = Rc::new(Cell::new(0u32));
    let sink = taken.clone();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_any_key(move |key| {
        sink.set(sink.get() + 1);
        matches!(key, Key::Named(NamedKey::Tab))
    });
    let press = |key| Event::KeyPressed {
        key,
        modifiers: platform_core::ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    };

    assert_eq!(
        card.on_event(&press(Key::Named(NamedKey::Tab))),
        EventResult::Handled,
        "the key the table claimed goes no further"
    );
    assert_eq!(
        card.on_event(&press(Key::Char('a'))),
        EventResult::Ignored,
        "and one it did not claim is still everybody else's"
    );
    assert_eq!(taken.get(), 2, "either way the handler saw both");
}

/// The bug this closes: an app-level shortcut table sharing letters with what the user types. `3` selects a mode until a field has the caret, and `⌘S` saves either way because no editor here wants it.
#[test]
fn a_global_key_handler_stands_aside_while_a_field_has_the_caret() {
    let count = Rc::new(Cell::new(0u32));
    let sink = count.clone();
    reset_layout_runtime();
    focus::clear();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_any_key(move |_k| sink.set(sink.get() + 1));
    let press = |key, modifiers| Event::KeyPressed {
        key,
        modifiers,
        unmodified: None,
        delivery: Delivery::Direct,
    };
    let plain = platform_core::ModifiersState::default();
    let meta = platform_core::ModifiersState {
        is_meta: true,
        ..Default::default()
    };

    card.on_event(&press(Key::Char('3'), plain));
    assert_eq!(count.get(), 1, "with nothing focused the shortcut fires");

    let field = focus::next_id();
    focus::register_as(field, focus::FocusKind::TextEntry);
    focus::request(field);
    card.on_event(&press(Key::Char('3'), plain));
    assert_eq!(count.get(), 1, "typing into a field is not a shortcut");
    card.on_event(&press(Key::Char('s'), meta));
    assert_eq!(count.get(), 2, "a chord is a command, not text");
    card.on_event(&press(Key::Named(NamedKey::F5), plain));
    assert_eq!(count.get(), 3, "no editor takes F5");

    focus::unregister(field);
    card.on_event(&press(Key::Char('3'), plain));
    assert_eq!(count.get(), 4, "the caret left, the shortcut is back");
}

/// A focusable that is not a text entry — a button, a tab — leaves the shortcut table alone.
#[test]
fn a_focused_button_does_not_swallow_shortcuts() {
    let count = Rc::new(Cell::new(0u32));
    let sink = count.clone();
    reset_layout_runtime();
    focus::clear();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_any_key(move |_k| sink.set(sink.get() + 1));
    let button = focus::next_id();
    focus::register_as(button, focus::FocusKind::Widget);
    focus::request(button);
    card.on_event(&Event::KeyPressed {
        key: Key::Char('3'),
        modifiers: platform_core::ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    });
    assert_eq!(count.get(), 1);
    focus::unregister(button);
}

/// A box drags from the primary button and no other, until it says otherwise — a slider must not slide on a right-click. A surface with more than one thing to drag opts the others in, and tells them apart through the button registry rather than through a wider callback.
#[test]
fn a_drag_starts_only_from_the_buttons_the_box_asked_for() {
    let seen = Rc::new(Cell::new(0u32));
    let sink = seen.clone();
    let (mut plain, built) =
        laid_out_box(|card| card.on_drag(move |_x, _y| sink.set(sink.get() + 1)));
    settle(&mut plain);

    let press = |button: PointerButton| Event::PointerPressed {
        x: 50.0,
        y: 50.0,
        button,
        source: PointerSource::Mouse,
        count: None,
    };
    plain.on_event(&press(PointerButton::Secondary));
    assert_eq!(seen.get(), 0, "a secondary press is not this box's drag");
    plain.on_event(&press(PointerButton::Primary));
    assert_eq!(seen.get(), 1, "the primary one always is");
    drop(built);

    let count = Rc::new(Cell::new(0u32));
    let sink = count.clone();
    let (mut viewport, _built) = laid_out_box(|card| {
        card.on_drag(move |_x, _y| sink.set(sink.get() + 1))
            .drag_button(PointerButton::Secondary)
    });
    settle(&mut viewport);
    assert_eq!(
        viewport.on_event(&press(PointerButton::Secondary)),
        EventResult::Handled
    );
    assert_eq!(count.get(), 1, "the box asked for this button");
    assert_eq!(
        viewport.on_event(&Event::PointerReleased {
            x: 60.0,
            y: 60.0,
            button: PointerButton::Secondary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        }),
        EventResult::Handled
    );
}

/// The registry that tells the buttons apart, since the drag callback reports where the pointer is and not what pressed it.
#[test]
fn the_button_registry_holds_what_is_down() {
    crate::reset_pointer();
    assert!(
        !crate::pointer_buttons().any(),
        "no button is down to begin with"
    );
    crate::observe_pointer(&Event::PointerPressed {
        x: 0.0,
        y: 0.0,
        button: PointerButton::Secondary,
        source: PointerSource::Mouse,
        count: None,
    });
    assert!(
        crate::pointer_buttons().secondary,
        "the secondary button is the one that went down"
    );
    assert!(!crate::pointer_buttons().primary, "and the primary did not");
    // Losing focus is where a reconstructed state goes wrong: the release never comes.
    crate::observe_pointer(&Event::FocusChanged { is_focused: false });
    assert!(
        !crate::pointer_buttons().any(),
        "the release empties the registry"
    );
}

#[test]
fn a_press_is_told_to_the_boxes_around_what_it_lands_on_which_still_takes_it() {
    reset_layout_runtime();
    let heard: Rc<RefCell<Vec<&str>>> = Rc::default();
    let tells = |what| {
        let heard = heard.clone();
        move || heard.borrow_mut().push(what)
    };
    let sized = || LayoutStyle::new().width(80.0).height(30.0);
    let pressed = tells("pressed");
    let button = StyledContainer::new(sized(), |_r| RectStyle::default(), vec![])
        .unwrap()
        .on_press(move |_| pressed());
    let mut around = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![Box::new(button)],
    )
    .unwrap()
    .on_press_within(tells("within"));
    compute_layout(
        around.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let mut click = |x, y, button: PointerButton| {
        let down = around.on_event(&Event::PointerPressed {
            x,
            y,
            button,
            source: PointerSource::Mouse,
            count: None,
        });
        around.on_event(&Event::PointerReleased {
            x,
            y,
            button,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        });
        down
    };
    click(40.0, 15.0, PointerButton::Primary);
    assert_eq!(*heard.borrow(), ["within", "pressed"]);
    click(40.0, 15.0, PointerButton::Secondary);
    assert_eq!(heard.borrow().len(), 3, "any button is a press in it");
    assert_eq!(
        click(150.0, 80.0, PointerButton::Primary),
        EventResult::Ignored,
        "it takes nothing itself"
    );
    click(250.0, 80.0, PointerButton::Primary);
    assert_eq!(heard.borrow().len(), 4, "beside it is no press in it");
}

#[test]
fn on_pointer_move_reports_the_position_local_to_the_box() {
    let seen: Rc<Cell<Option<(f32, f32)>>> = Rc::new(Cell::new(None));
    let sink = seen.clone();
    reset_layout_runtime();
    // A 20px spacer above the box, so its origin is not the window's and a raw position would show.
    let spacer = Container::new(LayoutStyle::new().width(100.0).height(20.0), vec![]).unwrap();
    let card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_pointer_move(move |x, y| sink.set(Some((x, y))));
    let mut root = Container::new(
        LayoutStyle::new().flex_column().width(100.0).height(120.0),
        vec![Box::new(spacer), Box::new(card)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(120.0),
    )
    .unwrap();

    root.on_event(&Event::PointerMoved {
        x: 30.0,
        y: 50.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        seen.get(),
        Some((30.0, 30.0)),
        "the box starts 20px down, so the y arrives 20 less — as on_drag reports it"
    );

    seen.set(None);
    root.on_event(&Event::PointerMoved {
        x: 300.0,
        y: 300.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(seen.get(), None, "a move outside the box is not its move");
}

#[derive(Clone)]
struct TestTheme(Color);
impl ThemeTokens for TestTheme {
    fn primary(&self) -> Color {
        self.0
    }
    fn on_primary(&self) -> Color {
        Color::WHITE
    }
}

// Regression: setting the global THEME from a press must not re-enter the themed ancestor's render segment while it is on the dispatch stack, mid `borrow_mut`.
#[test]
fn a_theme_button_click_that_repaints_the_tree_does_not_panic() {
    set_theme(TestTheme(Color::RED));

    reset_layout_runtime();
    let btn = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| set_theme(TestTheme(Color::GREEN)));
    let btn_node = btn.layout_node();
    let inner = Container::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        vec![Box::new(btn)],
    )
    .unwrap();
    let card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(use_theme::<TestTheme>().0),
        vec![Box::new(inner)],
    )
    .unwrap();
    let card_node = card.layout_node();
    compute_layout(
        card_node,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let br = layout_signal(btn_node).unwrap().get();

    let mut tree = crate::ComponentList::new(card);
    let _ = tree.commands();

    let card_fill = |tree: &mut crate::ComponentList| {
        tree.commands().iter().find_map(|command| match command {
            renderer_core::DrawCommand::Rect { rect, style } if rect.width == 200.0 => {
                match style.fill {
                    Some(renderer_core::Paint::Solid(color)) => Some(color),
                    _ => None,
                }
            }
            _ => None,
        })
    };
    assert_eq!(card_fill(&mut tree), Some(Color::RED));

    let x = (br.x + br.width / 2.0) as f64;
    let y = (br.y + br.height / 2.0) as f64;
    let mut held = reactive_core::OpenBatch::open();
    assert_eq!(
        tree.on_event(&press(x, y, PointerSource::Mouse)),
        EventResult::Handled
    );
    assert_eq!(
        tree.on_event(&release(x, y, PointerSource::Mouse)),
        EventResult::Handled
    );
    held.close();
    held = reactive_core::OpenBatch::open();
    assert_eq!(card_fill(&mut tree), Some(Color::GREEN));
    held.close();
}

#[test]
fn on_press_fires_on_tap_not_press() {
    let flag = Rc::new(Cell::new(false));
    let f = flag.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| f.set(true));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    assert_eq!(
        card.on_event(&press(100.0, 50.0, PointerSource::Mouse)),
        EventResult::Handled
    );
    assert!(!flag.get(), "press alone must not fire on_press");
    assert_eq!(
        card.on_event(&release(100.0, 50.0, PointerSource::Mouse)),
        EventResult::Handled
    );
    assert!(flag.get(), "release inside the box fires on_press");
}

fn counted_press(x: f64, count: u8) -> Event {
    Event::PointerPressed {
        x,
        y: 15.0,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: platform_core::PressCount::new(count),
    }
}

/// Two boxes side by side, each counting the double presses it hears, with the strip that holds them.
fn double_pressed_pair() -> (StyledContainer, Rc<Cell<u32>>, Rc<Cell<u32>>) {
    reset_layout_runtime();
    let heard = |count: &Rc<Cell<u32>>| {
        let count = count.clone();
        StyledContainer::new(
            LayoutStyle::new().width(100.0).height(30.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .on_press(|_| {})
        .on_double_press(move || count.set(count.get() + 1))
    };
    let (first, second) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let strip = StyledContainer::new(
        LayoutStyle::new().flex_row().width(200.0).height(30.0),
        |_r| RectStyle::default(),
        vec![Box::new(heard(&first)), Box::new(heard(&second))],
    )
    .unwrap();
    compute_layout(
        strip.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();
    (strip, first, second)
}

/// **A double press of a box fires its `on_double_press`**, on the second press of the run and the fourth, and never on the first or the third.
#[test]
fn a_double_press_fires_on_every_second_press_of_a_run() {
    let (mut strip, first, _) = double_pressed_pair();
    let mut after = Vec::new();
    for count in 1..=4 {
        strip.on_event(&counted_press(50.0, count));
        strip.on_event(&release(50.0, 15.0, PointerSource::Mouse));
        after.push(first.get());
    }
    assert_eq!(after, [0, 1, 1, 2]);
}

/// **A double press is the box's only where it took both presses**: a second press on one box, after a first on the box beside it, is that box's first.
#[test]
fn a_press_on_another_box_starts_the_run_again() {
    let (mut strip, first, second) = double_pressed_pair();
    strip.on_event(&counted_press(98.0, 1));
    strip.on_event(&release(98.0, 15.0, PointerSource::Mouse));
    strip.on_event(&counted_press(102.0, 2));
    strip.on_event(&release(102.0, 15.0, PointerSource::Mouse));
    assert_eq!((first.get(), second.get()), (0, 0), "one press each");
    strip.on_event(&counted_press(102.0, 3));
    strip.on_event(&release(102.0, 15.0, PointerSource::Mouse));
    assert_eq!(
        (first.get(), second.get()),
        (0, 1),
        "two in a row on the second"
    );
}

/// **A press says which of a run on the box it is**, so a second press can do something in place of what the first did: the second press of a run opens what the first chose, a press on another box in between starts the run again, and a key or the control naming it makes no run at all.
#[test]
fn a_press_tells_which_press_of_a_run_on_the_box_it_is() {
    reset_layout_runtime();
    let done: Rc<RefCell<Vec<&str>>> = Rc::default();
    let heard = done.clone();
    let card = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(renderer_core::Role::Button)
    .on_press(move |press| {
        heard.borrow_mut().push(match press.count {
            Some(count) if count.completes_double() => "open",
            Some(_) => "choose",
            None => "activate",
        })
    });
    let id = card.focus_id().expect("a button takes focus");
    let other = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(|_| {});
    let mut strip = StyledContainer::new(
        LayoutStyle::new().flex_row().width(200.0).height(30.0),
        |_r| RectStyle::default(),
        vec![Box::new(card), Box::new(other)],
    )
    .unwrap();
    compute_layout(
        strip.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();
    let mut press = |x: f64, count: u8| {
        strip.on_event(&counted_press(x, count));
        strip.on_event(&release(x, 15.0, PointerSource::Mouse));
    };
    press(98.0, 1);
    press(98.0, 2);
    press(102.0, 1);
    press(98.0, 2);
    focus::perform(id, focus::AccessAction::Activate);
    assert_eq!(*done.borrow(), ["choose", "open", "choose", "activate"]);
}

/// **A double press is the primary button's**: two in a row by another button the box answers make none.
#[test]
fn two_presses_in_a_row_by_another_button_are_no_double_press() {
    reset_layout_runtime();
    let doubled = Rc::new(Cell::new(0));
    let count = doubled.clone();
    let mut card = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_non_primary_press(|_| {})
    .on_double_press(move || count.set(count.get() + 1));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(30.0),
    )
    .unwrap();
    for button in [PointerButton::Auxiliary, PointerButton::Primary] {
        for count in [PressCount::ONE, PressCount::TWO] {
            card.on_event(&Event::PointerPressed {
                x: 50.0,
                y: 15.0,
                button,
                source: PointerSource::Mouse,
                count: Some(count),
            });
            card.on_event(&Event::PointerReleased {
                x: 50.0,
                y: 15.0,
                button,
                source: PointerSource::Mouse,
                delivery: Delivery::Direct,
            });
        }
        let expected = u32::from(button == PointerButton::Primary);
        assert_eq!(doubled.get(), expected, "{button:?}");
    }
}

/// **The keyboard activates a box once a press**, so Enter however fast never makes a double press of it.
#[test]
fn a_double_press_is_the_pointers_alone() {
    reset_layout_runtime();
    let doubled = Rc::new(Cell::new(0));
    let count = doubled.clone();
    let activated = Rc::new(Cell::new(0));
    let activations = activated.clone();
    let card = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| activations.set(activations.get() + 1))
    .on_double_press(move || count.set(count.get() + 1));
    let activate = card.press.activation();
    activate(PressedBy::Key);
    activate(PressedBy::Key);
    assert_eq!((activated.get(), doubled.get()), (2, 0));
}

fn press_with(x: f64, y: f64, button: PointerButton) -> Event {
    Event::PointerPressed {
        x,
        y,
        button,
        source: PointerSource::Mouse,
        count: None,
    }
}
fn release_with(x: f64, y: f64, button: PointerButton) -> Event {
    Event::PointerReleased {
        x,
        y,
        button,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

fn laid_out_box(
    build: impl FnOnce(StyledContainer) -> StyledContainer,
) -> (StyledContainer, OwnedBuild) {
    reset_layout_runtime();
    OwnedBuild::run(|| {
        build(
            StyledContainer::new(
                LayoutStyle::new().width(100.0).height(100.0),
                |_r| RectStyle::default(),
                vec![],
            )
            .unwrap(),
        )
    })
}

fn settle(card: &mut StyledContainer) {
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
}

#[test]
fn on_alt_press_reports_which_non_primary_button_tapped() {
    let seen: Rc<Cell<Option<PointerButton>>> = Rc::new(Cell::new(None));
    let sink = seen.clone();
    let (mut card, _built) =
        laid_out_box(|card| card.on_non_primary_press(move |b| sink.set(Some(b))));
    settle(&mut card);

    card.on_event(&press_with(50.0, 50.0, PointerButton::Secondary));
    card.on_event(&release_with(50.0, 50.0, PointerButton::Secondary));
    assert_eq!(seen.take(), Some(PointerButton::Secondary));

    card.on_event(&press_with(50.0, 50.0, PointerButton::Auxiliary));
    card.on_event(&release_with(50.0, 50.0, PointerButton::Auxiliary));
    assert_eq!(seen.take(), Some(PointerButton::Auxiliary));
}

#[test]
fn a_box_wanting_only_alt_presses_leaves_the_primary_one_alone() {
    let alt = Rc::new(Cell::new(false));
    let sink = alt.clone();
    let (mut card, _built) =
        laid_out_box(|card| card.on_non_primary_press(move |_| sink.set(true)));
    settle(&mut card);

    assert_eq!(
        card.on_event(&press_with(50.0, 50.0, PointerButton::Primary)),
        EventResult::Ignored,
        "a primary press must still fall through to whatever is behind the box"
    );
    card.on_event(&release_with(50.0, 50.0, PointerButton::Primary));
    assert!(!alt.get(), "the primary button is not an alt press");
}

// `None` must leave the box transparent to a right-click, not report the press handled and swallow the context menu behind it.
#[test]
fn maybe_on_alt_press_of_none_lets_a_secondary_press_fall_through() {
    let (mut card, _built) = laid_out_box(|card| card.maybe_on_non_primary_press(None));
    settle(&mut card);

    assert_eq!(
        card.on_event(&press_with(50.0, 50.0, PointerButton::Secondary)),
        EventResult::Ignored
    );
}

fn derived_role(card: &StyledContainer) -> renderer_core::Role {
    let RenderNode::Element { element, .. } = card.view() else {
        panic!("expected the box's element")
    };
    element.semantics.role.clone()
}

fn roles_on_every_target(card: &StyledContainer) -> [renderer_core::Role; 2] {
    let drawn = derived_role(card);
    let _document = crate::on_a_document();
    [drawn, derived_role(card)]
}

// The workshop's stage answers a right-click with a menu around a preview full of controls; as a button it nested every one of them inside it (axe's nested-interactive).
#[test]
fn a_box_answering_only_alt_presses_long_presses_or_context_menus_is_no_button() {
    use renderer_core::Role;
    assert_eq!(
        roles_on_every_target(&laid_out_box(|card| card.on_non_primary_press(|_| ())).0),
        [Role::Group, Role::Group]
    );
    assert_eq!(
        roles_on_every_target(&laid_out_box(|card| card.on_long_press(|| ())).0),
        [Role::Group, Role::Group]
    );
    assert_eq!(
        roles_on_every_target(&laid_out_box(|card| card.on_context_menu(|_, _| ())).0),
        [Role::Group, Role::Group]
    );
    assert_eq!(
        roles_on_every_target(
            &laid_out_box(|card| card.on_press(|_| ()).on_non_primary_press(|_| ())).0
        ),
        [Role::Button, Role::Button]
    );
}

#[test]
fn a_document_backend_does_not_cost_a_box_its_press() {
    let tapped = Rc::new(Cell::new(false));
    let sink = tapped.clone();
    let (mut card, _built) = laid_out_box(|card| card.on_press(move |_| sink.set(true)));
    settle(&mut card);
    let document = crate::on_a_document();
    let _ = card.view();
    card.on_event(&press_with(50.0, 50.0, PointerButton::Primary));
    card.on_event(&release_with(50.0, 50.0, PointerButton::Primary));
    drop(document);
    assert!(
        tapped.get(),
        "a box that becomes an element is still the box that was pressed"
    );
}

#[test]
fn a_plain_pressable_box_still_ignores_non_primary_buttons() {
    let tapped = Rc::new(Cell::new(false));
    let sink = tapped.clone();
    let (mut card, _built) = laid_out_box(|card| card.on_press(move |_| sink.set(true)));
    settle(&mut card);

    assert_eq!(
        card.on_event(&press_with(50.0, 50.0, PointerButton::Secondary)),
        EventResult::Ignored,
        "right-click keeps passing through a box that never asked for it"
    );
    card.on_event(&release_with(50.0, 50.0, PointerButton::Secondary));
    assert!(!tapped.get(), "on_press is a primary-button gesture");
}

#[test]
fn releasing_a_different_button_than_armed_completes_nothing() {
    let seen: Rc<Cell<Option<PointerButton>>> = Rc::new(Cell::new(None));
    let sink = seen.clone();
    let tapped = Rc::new(Cell::new(false));
    let tap_sink = tapped.clone();
    let (mut card, _built) = laid_out_box(|card| {
        card.on_press(move |_| tap_sink.set(true))
            .on_non_primary_press(move |b| sink.set(Some(b)))
    });
    settle(&mut card);

    card.on_event(&press_with(50.0, 50.0, PointerButton::Secondary));
    card.on_event(&release_with(50.0, 50.0, PointerButton::Primary));
    assert_eq!(
        seen.take(),
        None,
        "the right button armed it, the left cannot complete it"
    );
    assert!(
        !tapped.get(),
        "releasing a button that was never armed completes nothing"
    );
}

#[test]
fn dragging_off_the_box_cancels_an_alt_press() {
    let seen: Rc<Cell<Option<PointerButton>>> = Rc::new(Cell::new(None));
    let sink = seen.clone();
    let (mut card, _built) =
        laid_out_box(|card| card.on_non_primary_press(move |b| sink.set(Some(b))));
    settle(&mut card);

    card.on_event(&press_with(50.0, 50.0, PointerButton::Secondary));
    card.on_event(&Event::PointerMoved {
        x: 95.0,
        y: 95.0,
        source: PointerSource::Mouse,
    });
    card.on_event(&release_with(95.0, 95.0, PointerButton::Secondary));
    assert_eq!(
        seen.take(),
        None,
        "travel past the tap slop cancels an alt press just as it cancels a tap"
    );
}

#[test]
fn inner_button_press_wins_over_box() {
    let card_flag = Rc::new(Cell::new(false));
    let btn_flag = Rc::new(Cell::new(false));
    let cf = card_flag.clone();
    let bf = btn_flag.clone();
    reset_layout_runtime();
    let btn = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| bf.set(true));
    let btn_node = btn.layout_node();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![Box::new(btn)],
    )
    .unwrap()
    .on_press(move |_| cf.set(true));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let br = layout_signal(btn_node).unwrap().get();
    let (cx, cy) = (
        (br.x + br.width / 2.0) as f64,
        (br.y + br.height / 2.0) as f64,
    );
    card.on_event(&press(cx, cy, PointerSource::Mouse));
    card.on_event(&release(cx, cy, PointerSource::Mouse));
    assert!(btn_flag.get(), "the inner button should fire");
    assert!(
        !card_flag.get(),
        "the box on_press must not fire when a child handled the press"
    );
}

/// A ring is not another state but a different question — where the keyboard is going — so it composes with whichever state won instead of replacing it. A hovered box that lost its ring would hide that answer exactly when the user reached for the mouse.
#[test]
fn a_focus_ring_is_drawn_over_the_state_that_won_not_instead_of_it() {
    reset_layout_runtime();
    let hover_fill = Color::rgba(0.9, 0.9, 0.9, 1.0);
    let ring = Border::uniform(Color::rgba(0.0, 0.4, 1.0, 1.0), 2.0);
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .hover_style(move |_r| RectStyle::default().with_fill(hover_fill))
    .focus_style(move |_r| RectStyle {
        border: Some(ring),
        ..RectStyle::default()
    });
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let id = card.focusable.id.expect("a ring makes the box focusable");
    focus::request(id);
    card.on_event(&Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Mouse,
    });

    let painted = rect_style(&card.view()).expect("the box paints a rect");
    assert_eq!(
        painted.fill,
        Some(renderer_core::Paint::Solid(hover_fill)),
        "the hover fill survives the ring"
    );
    assert_eq!(
        painted.border,
        Some(ring.as_focus_ring()),
        "and the ring is drawn over it"
    );
    focus::release(id);
}

/// `:focus-visible`, which CSS spent years arriving at: a ring on every click is noise, and the ring drawn anyway is why so many stylesheets turned outlines off altogether and took the keyboard's only cue with them. Focus taken by a tap shows none; focus taken any other way does.
#[test]
fn a_tap_takes_focus_without_drawing_a_ring() {
    reset_layout_runtime();
    let ring = Border::uniform(Color::rgba(0.0, 0.4, 1.0, 1.0), 2.0);
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .focus_style(move |_r| RectStyle {
        border: Some(ring),
        ..RectStyle::default()
    });
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let id = card.focusable.id.expect("a ring makes the box focusable");

    card.on_event(&press(100.0, 50.0, PointerSource::Mouse));
    assert!(focus::is_focused(id), "the tap did take focus");
    assert_eq!(
        rect_style(&card.view()).and_then(|s| s.border),
        None,
        "but drew no ring for it"
    );

    focus::request(id);
    assert_eq!(
        rect_style(&card.view()).and_then(|s| s.border),
        Some(ring.as_focus_ring())
    );
    focus::release(id);
}

/// A field's frame is where its focus shows, not the bare line it types into: the frame draws the ring for the entry inside it, and is not a Tab stop of its own.
#[test]
fn a_frame_draws_the_ring_of_the_focusable_it_frames() {
    reset_layout_runtime();
    focus::clear();
    let inner = focus::next_id();
    focus::register_as(inner, focus::FocusKind::TextEntry);
    let frame = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(40.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .frames_focus_of(move || Some(inner));
    assert_eq!(frame.focusable.id, None, "the frame takes no focus itself");
    assert_eq!(rect_style(&frame.view()).and_then(|s| s.border), None);

    focus::request_from_pointer(inner);
    let ring = rect_style(&frame.view())
        .and_then(|s| s.border)
        .expect("a field tapped into shows where the typing goes");
    assert_eq!(ring.widths, [2.0; 4]);

    focus::release(inner);
    assert_eq!(rect_style(&frame.view()).and_then(|s| s.border), None);
    focus::unregister(inner);
}

/// The bug this exists to make unwritable, taken from a real port: a control the application had already disabled still lit up with the accent under the pointer and still showed a hand cursor, because the author remembered to guard the callback and the tint but not the hover and the cursor. Three places to remember is three places to get wrong, so the box reads one flag and closes all of them.
#[test]
fn a_disabled_box_neither_lights_up_nor_fires() {
    reset_layout_runtime();
    let presses = Rc::new(Cell::new(0u32));
    let sink = presses.clone();
    let enabled = signal(false);
    let flag = enabled;
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .hover_style(|_r| RectStyle::default().with_fill(Color::rgba(0.9, 0.9, 0.9, 1.0)))
    .on_press(move |_| sink.set(sink.get() + 1))
    .disabled(move || !flag.get());
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let base = fill_color(&card.view());
    card.on_event(&Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        fill_color(&card.view()),
        base,
        "a disabled box does not take the hover paint"
    );
    card.on_event(&press(100.0, 50.0, PointerSource::Mouse));
    card.on_event(&release(100.0, 50.0, PointerSource::Mouse));
    assert_eq!(presses.get(), 0, "and its press callback never fires");

    enabled.set(true);
    card.on_event(&Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Mouse,
    });
    assert_ne!(fill_color(&card.view()), base, "now it hovers");
    card.on_event(&press(100.0, 50.0, PointerSource::Mouse));
    card.on_event(&release(100.0, 50.0, PointerSource::Mouse));
    assert_eq!(presses.get(), 1);
}

/// The shape a `surface_local!` world was supposed to be unable to survive: a style closure reading the very rect the layout pass that runs it is about to write. `styled_by` makes it reachable from any widget, since `style()` is an arbitrary closure the author wrote.
///
/// It settles instead of panicking, and the reason is worth pinning: `compute_layout` collects the `(signal, rect)` updates *while* holding the layout-runtime borrow and applies them only after releasing it, so the flush that re-runs this closure never re-enters a live borrow. The remaining failure mode of this shape is a re-layout cycle, which has its own named assert.
#[test]
fn a_style_effect_that_reads_the_rect_its_own_layout_pass_just_wrote_settles_instead_of_panicking()
{
    reset_layout_runtime();
    let card = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap();
    let node = card.layout_node();
    let seen = layout_signal(node).expect("the container registers a rect signal");
    let settled = seen;
    let runs = Rc::new(Cell::new(0u32));
    let counted = runs.clone();
    let card = card.styled_by(move || {
        counted.set(counted.get() + 1);
        let width = seen.get().width;
        LayoutStyle::new()
            .width(200.0)
            .height((width * 0.5).max(1.0))
    });

    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    assert!(runs.get() >= 1, "the style closure ran");
    assert_eq!(
        settled.peek().height,
        100.0,
        "and the rect it derives itself from came to rest instead of running away"
    );
}

/// The other half of the port's bug, and the one that used to be a wall rather than an oversight: `cursor:` compiles from a literal and never passed through the signal path, so `cursor:$enabled` was not expressible at all. It does not need to be — the box suppresses the shape while disabled, so the attribute stays a literal and the framework answers the question.
#[test]
fn a_disabled_box_does_not_claim_the_pointer_shape() {
    use platform_core::take_window_commands;

    reset_layout_runtime();
    let enabled = signal(false);
    let flag = enabled;
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .cursor(Cursor::Pointer)
    .disabled(move || !flag.get());
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let over = Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Mouse,
    };
    let _ = take_window_commands();
    card.on_event(&over);
    assert!(
        take_window_commands().is_empty(),
        "a disabled box asks for no cursor at all"
    );

    enabled.set(true);
    card.on_event(&over);
    assert!(
        take_window_commands()
            .iter()
            .any(|c| matches!(c, WindowCommand::SetCursor(Cursor::Pointer))),
        "and asks for it again once it can be used"
    );

    enabled.set(false);
    card.on_event(&over);
    assert!(
        take_window_commands()
            .iter()
            .any(|c| matches!(c, WindowCommand::SetCursor(Cursor::Default))),
        "the shape is given back when the box stops accepting the pointer"
    );
}

/// Disabling a box while the pointer is inside it has to take back what it was already showing — nothing else will, since the pointer never leaves and the box stops accepting the moves that would settle it.
#[test]
fn disabling_a_hovered_box_takes_the_hover_back() {
    reset_layout_runtime();
    let enabled = signal(true);
    let flag = enabled;
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .hover_style(|_r| RectStyle::default().with_fill(Color::rgba(0.9, 0.9, 0.9, 1.0)))
    .disabled(move || !flag.get());
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let base = fill_color(&card.view());
    let moved = Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Mouse,
    };
    card.on_event(&moved);
    assert_ne!(fill_color(&card.view()), base, "hovered while enabled");

    enabled.set(false);
    card.on_event(&moved);
    assert_eq!(
        fill_color(&card.view()),
        base,
        "the highlight goes with the ability to act on it"
    );
}

/// The disabled paint wins over the pressed one, which already won over hover — so a box cannot be shown mid-press and unusable at the same time.
#[test]
fn the_disabled_paint_wins_over_every_other_state() {
    reset_layout_runtime();
    let off = Color::rgba(0.5, 0.5, 0.5, 1.0);
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .hover_style(|_r| RectStyle::default().with_fill(Color::rgba(0.9, 0.9, 0.9, 1.0)))
    .active_style(|_r| RectStyle::default().with_fill(Color::rgba(0.7, 0.7, 0.7, 1.0)))
    .disabled_style(move |_r| RectStyle::default().with_fill(off))
    .disabled(|| true);
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    card.on_event(&Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Mouse,
    });
    card.on_event(&press(100.0, 50.0, PointerSource::Mouse));
    assert_eq!(fill_color(&card.view()), off);
}

/// `disabled` on a region means the region, as an HTML `fieldset` does: a wrapper with no handlers of its own still has to stop the pointer reaching what is inside it, or a disabled panel is disabled only in the places nobody put a control.
#[test]
fn a_disabled_wrapper_shields_its_children() {
    reset_layout_runtime();
    let presses = Rc::new(Cell::new(0u32));
    let sink = presses.clone();
    let inner = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| sink.set(sink.get() + 1));
    let mut wrapper = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![Box::new(inner)],
    )
    .unwrap()
    .disabled(|| true);
    compute_layout(
        wrapper.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    wrapper.on_event(&press(100.0, 50.0, PointerSource::Mouse));
    wrapper.on_event(&release(100.0, 50.0, PointerSource::Mouse));
    assert_eq!(presses.get(), 0);
}

#[test]
fn hover_style_swaps_on_mouse_move() {
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .hover_style(|_r| RectStyle::default().with_fill(Color::rgba(0.9, 0.9, 0.9, 1.0)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let normal = fill_color(&card.view());
    card.on_event(&Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Mouse,
    });
    let hovered = fill_color(&card.view());
    assert_ne!(normal, hovered, "hover should swap the fill");

    card.on_event(&Event::PointerMoved {
        x: 9999.0,
        y: 9999.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        fill_color(&card.view()),
        normal,
        "leaving the box restores the base fill"
    );
}

// Touch has no "pointer left", so a tap must leave no stuck hover style.
#[test]
fn touch_move_does_not_set_hover() {
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .hover_style(|_r| RectStyle::default().with_fill(Color::rgba(0.9, 0.9, 0.9, 1.0)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let normal = fill_color(&card.view());
    card.on_event(&Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Touch { id: 1 },
    });
    assert_eq!(
        fill_color(&card.view()),
        normal,
        "a touch move must not trigger hover"
    );
}

#[test]
fn active_style_swaps_on_press_and_clears_on_release() {
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .active_style(|_r| RectStyle::default().with_fill(Color::rgba(0.5, 0.5, 0.5, 1.0)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let normal = fill_color(&card.view());
    card.on_event(&press(100.0, 50.0, PointerSource::Mouse));
    assert_ne!(
        normal,
        fill_color(&card.view()),
        "press swaps to the active fill"
    );
    card.on_event(&release(100.0, 50.0, PointerSource::Mouse));
    assert_eq!(
        fill_color(&card.view()),
        normal,
        "release restores the base fill"
    );
}

#[test]
fn active_style_takes_precedence_over_hover() {
    reset_layout_runtime();
    let hover = Color::rgba(0.9, 0.9, 0.9, 1.0);
    let active = Color::rgba(0.4, 0.4, 0.4, 1.0);
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .hover_style(move |_r| RectStyle::default().with_fill(hover))
    .active_style(move |_r| RectStyle::default().with_fill(active));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    card.on_event(&Event::PointerMoved {
        x: 100.0,
        y: 50.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        fill_color(&card.view()),
        hover,
        "hovering shows the hover fill"
    );
    card.on_event(&press(100.0, 50.0, PointerSource::Mouse));
    assert_eq!(
        fill_color(&card.view()),
        active,
        "pressing while hovered shows the active fill (precedence)"
    );
    card.on_event(&release(100.0, 50.0, PointerSource::Mouse));
    assert_eq!(
        fill_color(&card.view()),
        hover,
        "releasing inside falls back to the hover fill"
    );
}

#[test]
fn active_style_clears_when_press_drags_off() {
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(100.0),
        |_r| RectStyle::default().with_fill(Color::rgba(0.1, 0.1, 0.1, 1.0)),
        vec![],
    )
    .unwrap()
    .active_style(|_r| RectStyle::default().with_fill(Color::rgba(0.5, 0.5, 0.5, 1.0)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let normal = fill_color(&card.view());
    card.on_event(&press(100.0, 50.0, PointerSource::Mouse));
    assert_ne!(normal, fill_color(&card.view()), "press activates");
    card.on_event(&Event::PointerMoved {
        x: 9999.0,
        y: 9999.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        fill_color(&card.view()),
        normal,
        "dragging off the box clears the pressed state"
    );
}

fn rect_style(view: &RenderNode) -> Option<RectStyle> {
    let RenderNode::Element { children, .. } = view else {
        return None;
    };
    let RenderNode::Group { children, .. } = &children[0] else {
        return None;
    };
    match children.first() {
        Some(RenderNode::Primitive(renderer_core::DrawCommand::Rect { style, .. })) => {
            Some(**style)
        }
        _ => None,
    }
}

/// The elements a view emits, outermost first, as `(id, css)`.
fn elements(view: &RenderNode) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    collect_elements(view, &mut out);
    out
}

fn collect_elements(node: &RenderNode, out: &mut Vec<(u64, String)>) {
    match node {
        RenderNode::Element { element, children } => {
            out.push((element.id.0, element.layout.to_string()));
            for child in children.iter() {
                collect_elements(child, out);
            }
        }
        RenderNode::Group { children }
        | RenderNode::Transform { children, .. }
        | RenderNode::Clip { children, .. }
        | RenderNode::Layer { children, .. }
        | RenderNode::Overlay { children } => {
            for child in children.iter() {
                collect_elements(child, out);
            }
        }
        _ => {}
    }
}

/// A document backend is handed what the box *asked layout for*, not the rect layout produced — that is what lets the browser lay it out itself. Checked here, with no browser in sight, which is the whole reason capture is a flag and not a build.
#[test]
fn a_captured_box_carries_the_css_it_asked_for() {
    reset_layout_runtime();
    let card = StyledContainer::new(
        LayoutStyle::new()
            .flex_row()
            .width(300.0)
            .pad(24.0)
            .gap(8.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap();

    let document = crate::on_a_document();
    let captured = elements(&card.view());
    drop(document);

    assert_eq!(captured.len(), 1, "one box, one element: {captured:?}");
    let css = &captured[0].1;
    for declaration in [
        "display:flex",
        "flex-direction:row",
        "width:300px",
        "padding:24px",
        "gap:8px",
    ] {
        assert!(
            css.contains(declaration),
            "{declaration} missing from {css}"
        );
    }
}

// A rasterizer diffs one frame against the last by the boxes that drew them, so the box is named; what it asked layout for is read by nobody there, so it is not built.
#[test]
fn a_box_only_names_itself_while_capture_is_off() {
    reset_layout_runtime();
    let card = StyledContainer::new(
        LayoutStyle::new().width(300.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap();
    assert_eq!(
        elements(&card.view()),
        vec![(u64::from(card.layout_node()), String::new())]
    );
}

#[test]
fn nested_boxes_nest_their_elements() {
    reset_layout_runtime();
    let inner = StyledContainer::new(
        LayoutStyle::new().height(10.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap();
    let inner_node = inner.layout_node();
    let outer = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![Box::new(inner)],
    )
    .unwrap();
    let outer_node = outer.layout_node();

    let document = crate::on_a_document();
    // The child is behind a segment boundary, so the parent's own view holds one element and names it.
    let captured = elements(&outer.view());
    drop(document);

    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].0, u64::from(outer_node));
    assert_ne!(u64::from(inner_node), u64::from(outer_node));
}

fn fill_color(view: &RenderNode) -> Color {
    let RenderNode::Element { children, .. } = view else {
        panic!("expected the box's element")
    };
    let group = match &children[0] {
        RenderNode::Group { children, .. } => children,
        _ => panic!("expected Group"),
    };
    if let RenderNode::Primitive(renderer_core::DrawCommand::Rect { style, .. }) = &group[0]
        && let Some(renderer_core::Paint::Solid(c)) = style.fill
    {
        return c;
    }
    panic!("expected a solid-fill background rect");
}

#[test]
fn scroll_drag_does_not_press_box() {
    let flag = Rc::new(Cell::new(false));
    let f = flag.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(200.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| f.set(true));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let touch = PointerSource::Touch { id: 1 };
    card.on_event(&press(50.0, 20.0, touch.clone()));
    card.on_event(&Event::PointerMoved {
        x: 50.0,
        y: 120.0, // > TAP_SLOP away
        source: touch.clone(),
    });
    card.on_event(&release(50.0, 120.0, touch));
    assert!(!flag.get(), "a scroll drag over the box must not press it");
}

#[test]
fn on_drag_reports_press_then_moves_until_release() {
    use std::cell::RefCell;
    let seen: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(200.0).height(200.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_drag(move |x, y| sink.borrow_mut().push((x, y)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let moved = |x: f64, y: f64| Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    };
    card.on_event(&press(40.0, 40.0, PointerSource::Mouse));
    card.on_event(&moved(80.0, 90.0));
    card.on_event(&moved(400.0, 400.0)); // outside the box: drag still tracks
    card.on_event(&release(400.0, 400.0, PointerSource::Mouse));
    card.on_event(&moved(10.0, 10.0)); // after release: no longer dragging

    assert_eq!(
        *seen.borrow(),
        vec![(40.0, 40.0), (80.0, 90.0), (400.0, 400.0)],
        "drag reports the press point then each move until release"
    );
}

/// A click and a drag on the same button stop overlapping once a threshold is set: below it the stroke is only a press, above it only a drag. A viewport is the case — a click picks what is under it and a drag orbits — and without this a one-pixel wobble did both.
#[test]
fn a_threshold_splits_a_click_from_a_drag_on_the_same_button() {
    use std::cell::Cell;
    use std::cell::RefCell;

    let build = || {
        let clicks: Rc<Cell<u32>> = Rc::new(Cell::new(0));
        let drags: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
        reset_layout_runtime();
        let (c, d) = (clicks.clone(), drags.clone());
        let (card, built) = OwnedBuild::run(|| {
            StyledContainer::new(
                LayoutStyle::new().flex_column().width(200.0).height(200.0),
                |_r| RectStyle::default(),
                vec![],
            )
            .unwrap()
            .drag_threshold(4.0)
            .on_press(move |_| c.set(c.get() + 1))
            .on_drag(move |x, y| d.borrow_mut().push((x, y)))
        });
        compute_layout(
            card.layout_node(),
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
        (card, clicks, drags, built)
    };
    let moved = |x: f64, y: f64| Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    };

    let (mut card, clicks, drags, built) = build();
    card.on_event(&press(40.0, 40.0, PointerSource::Mouse));
    card.on_event(&moved(41.0, 40.0));
    card.on_event(&release(41.0, 40.0, PointerSource::Mouse));
    assert_eq!(clicks.get(), 1, "the click survives the wobble");
    assert!(drags.borrow().is_empty(), "and nothing was dragged");
    drop(built);

    let (mut card, clicks, drags, _built) = build();
    card.on_event(&press(40.0, 40.0, PointerSource::Mouse));
    card.on_event(&moved(90.0, 40.0));
    card.on_event(&release(90.0, 40.0, PointerSource::Mouse));
    assert_eq!(clicks.get(), 0, "a drag is not also a click");
    assert_eq!(*drags.borrow(), vec![(90.0, 40.0)]);
}

// Regression: a release outside the widget must still end the drag. The parent's release path position-filters presses, so it must broadcast to the dragging child anyway.
#[test]
fn drag_released_outside_bounds_ends_via_parent_dispatch() {
    use std::cell::RefCell;
    let seen: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    reset_layout_runtime();
    let child = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_drag(move |x, y| sink.borrow_mut().push((x, y)));
    let mut parent = Container::new(
        LayoutStyle::new().flex_column().width(300.0).height(300.0),
        vec![Box::new(child)],
    )
    .unwrap();
    compute_layout(
        parent.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();

    let moved = |x: f64, y: f64| Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    };
    parent.on_event(&press(50.0, 50.0, PointerSource::Mouse));
    parent.on_event(&moved(250.0, 250.0));
    parent.on_event(&release(250.0, 250.0, PointerSource::Mouse));
    parent.on_event(&moved(60.0, 60.0));
    assert_eq!(
        *seen.borrow(),
        vec![(50.0, 50.0), (250.0, 250.0)],
        "drag ended on the outside release; the post-release move must not fire"
    );
}

#[test]
fn on_drag_end_fires_once_with_the_release_position() {
    use std::cell::RefCell;
    let ends: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = ends.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_drag_end(move |x, y| sink.borrow_mut().push((x, y)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let moved = |x: f64, y: f64| Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    };
    card.on_event(&moved(10.0, 10.0));
    assert!(ends.borrow().is_empty(), "a move with no drag ends nothing");

    card.on_event(&press(20.0, 20.0, PointerSource::Mouse));
    card.on_event(&moved(70.0, 30.0));
    assert!(ends.borrow().is_empty(), "still dragging");
    card.on_event(&release(90.0, 40.0, PointerSource::Mouse));
    assert_eq!(
        *ends.borrow(),
        vec![(90.0, 40.0)],
        "the release position, not the last move — a drag can end past it"
    );

    card.on_event(&release(95.0, 45.0, PointerSource::Mouse));
    assert_eq!(ends.borrow().len(), 1);
}

/// The pointer reaching the edge of the window is not the end of the gesture, and treating it as one is what makes an orbit stop dead against the border of a viewport that fills its window. The drag was armed by a press this widget took; it ends when that press is released, or when the window loses the focus that would have carried the release ([`losing_window_focus_ends_a_live_drag`]).
#[test]
fn a_drag_survives_the_cursor_leaving_the_window() {
    use std::cell::RefCell;
    let moves: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let ends: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let move_sink = moves.clone();
    let end_sink = ends.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_drag(move |x, y| move_sink.borrow_mut().push((x, y)))
    .on_drag_end(move |x, y| end_sink.borrow_mut().push((x, y)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    card.on_event(&press(20.0, 20.0, PointerSource::Mouse));
    card.on_event(&Event::PointerMoved {
        x: 60.0,
        y: 25.0,
        source: PointerSource::Mouse,
    });
    card.on_event(&Event::CursorLeft);
    assert!(
        ends.borrow().is_empty(),
        "leaving the window does not finish the drag"
    );

    // Past the border the coordinates go negative, which is what a local drag reports outside the bounds.
    card.on_event(&Event::PointerMoved {
        x: -15.0,
        y: 25.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        moves.borrow().last().copied(),
        Some((-15.0, 25.0)),
        "the drag is still reporting after the pointer left"
    );

    card.on_event(&release(-15.0, 25.0, PointerSource::Mouse));
    assert_eq!(
        *ends.borrow(),
        vec![(-15.0, 25.0)],
        "the release is what ends it, wherever it lands"
    );
}

/// The other half of [`a_drag_survives_the_cursor_leaving_the_window`], and the reason the two have to land together: a window that loses focus never sends the release for what was held, and Alt-Tab with a button down never crosses the border. Before `CursorLeft` stopped ending drags this was latent — it only looked safe because leaving was aggressive enough to usually coincide.
#[test]
fn losing_window_focus_ends_a_live_drag() {
    use std::cell::RefCell;
    let ends: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = ends.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_drag_end(move |x, y| sink.borrow_mut().push((x, y)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    card.on_event(&press(20.0, 20.0, PointerSource::Mouse));
    card.on_event(&Event::PointerMoved {
        x: 60.0,
        y: 25.0,
        source: PointerSource::Mouse,
    });
    card.on_event(&Event::FocusChanged { is_focused: false });
    assert_eq!(
        *ends.borrow(),
        vec![(60.0, 25.0)],
        "the last position the drag reached, since the loss carries none of its own"
    );

    card.on_event(&Event::FocusChanged { is_focused: true });
    card.on_event(&Event::PointerMoved {
        x: 70.0,
        y: 30.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(ends.borrow().len(), 1);
}

#[test]
fn on_drag_end_works_without_an_on_drag() {
    use std::cell::RefCell;
    let ends: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = ends.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_drag_end(move |x, y| sink.borrow_mut().push((x, y)));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    card.on_event(&press(10.0, 10.0, PointerSource::Mouse));
    card.on_event(&release(80.0, 10.0, PointerSource::Mouse));
    assert_eq!(*ends.borrow(), vec![(80.0, 10.0)]);
}

#[test]
fn on_focus_fires_on_gain_and_loss() {
    use std::cell::RefCell;
    let seen: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(move |f| sink.borrow_mut().push(f));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    card.on_event(&press(50.0, 50.0, PointerSource::Mouse)); // tap focuses → on_focus(true)
    crate::focus::clear(); // → on_focus(false)
    assert_eq!(
        *seen.borrow(),
        vec![true, false],
        "on_focus fires true on gain then false on loss"
    );
}

#[test]
fn maybe_on_focus_of_none_does_not_join_the_tab_order() {
    reset_layout_runtime();
    focus::clear();
    let card = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .maybe_on_focus(None);
    assert!(card.focusable.id.is_none(), "no handler, no focus id");

    focus::focus_next();
    assert!(focus::exposed().is_empty(), "and it is not a tab stop");
}

#[test]
fn maybe_on_focus_of_some_fires_like_on_focus() {
    use std::cell::RefCell;
    let seen: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    reset_layout_runtime();
    let mut card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .maybe_on_focus(Some(Handler::from(move |f| sink.borrow_mut().push(f))));
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    card.on_event(&press(50.0, 50.0, PointerSource::Mouse));
    crate::focus::clear();
    assert_eq!(*seen.borrow(), vec![true, false]);
}

#[test]
fn pressable_publishes_rect_to_interactive_registry_and_withdraws_on_drop() {
    use crate::interactive_rects;
    reset_layout_runtime();
    let baseline = interactive_rects().len();
    let card = StyledContainer::new(
        LayoutStyle::new().width(120.0).height(40.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(|_| {});
    let node = card.layout_node();
    assert_eq!(
        interactive_rects().len(),
        baseline,
        "an unlaid-out pressable contributes no rect"
    );
    compute_layout(
        node,
        AvailableSpace::Definite(120.0),
        AvailableSpace::Definite(40.0),
    )
    .unwrap();
    let rects = interactive_rects();
    assert_eq!(rects.len(), baseline + 1);
    assert!(
        rects.iter().any(|r| r.width == 120.0 && r.height == 40.0),
        "a laid-out pressable reports its rect"
    );
    drop(card);
    assert_eq!(
        interactive_rects().len(),
        baseline,
        "dropping the pressable withdraws its rect"
    );
}

/// An effect registered beside a widget lives for the scope the widget was built in rather than the widget value's own lifetime: it keeps running after that scope closes, and stops when the scope is disposed, so it neither runs once and stops nor keeps firing at a node that is gone.
#[test]
fn an_effect_lives_exactly_as_long_as_the_scope_that_built_it() {
    crate::reset_layout_runtime();
    reactive_core::reset_runtime();
    let source = signal(0i32);
    let seen = std::rc::Rc::new(std::cell::Cell::new(0i32));

    let sink = seen.clone();
    let scope = reactive_core::owner_scope();
    let owner = scope.id();
    let _boxed =
        StyledContainer::new(LayoutStyle::new(), |_r| RectStyle::default(), vec![]).unwrap();
    effect(move || sink.set(source.get()));
    drop(scope);

    source.set(7);
    assert_eq!(seen.get(), 7, "the effect runs while the scope is alive");

    reactive_core::dispose_owner(owner);
    source.set(9);
    assert_eq!(seen.get(), 7, "and stops when the scope is disposed");
}

fn layer_of(node: &RenderNode) -> Option<(f32, BlendMode)> {
    match node {
        RenderNode::Layer { opacity, blend, .. } => Some((*opacity, *blend)),
        RenderNode::Element { children, .. }
        | RenderNode::Group { children }
        | RenderNode::Transform { children, .. }
        | RenderNode::Clip { children, .. }
        | RenderNode::Overlay { children } => children.iter().find_map(layer_of),
        _ => None,
    }
}

fn plain_box() -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(40.0).height(40.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
}

#[test]
fn a_blend_mode_puts_the_box_in_a_layer_even_when_opaque() {
    reset_layout_runtime();
    let overlay = plain_box().blend(|| BlendMode::Multiply);
    assert_eq!(layer_of(&overlay.view()), Some((1.0, BlendMode::Multiply)));
}

#[test]
fn a_blend_mode_travels_with_the_opacity() {
    reset_layout_runtime();
    let overlay = plain_box().opacity(|| 0.4).blend(|| BlendMode::Screen);
    assert_eq!(layer_of(&overlay.view()), Some((0.4, BlendMode::Screen)));
}

#[test]
fn a_normal_opaque_box_needs_no_layer() {
    reset_layout_runtime();
    let normal = plain_box().blend(|| BlendMode::Normal);
    assert_eq!(layer_of(&normal.view()), None);
}

fn backdrop_blur_of(node: &RenderNode) -> Option<BackdropBlur> {
    match node {
        RenderNode::Layer { backdrop_blur, .. } => *backdrop_blur,
        RenderNode::Element { children, .. }
        | RenderNode::Group { children }
        | RenderNode::Transform { children, .. }
        | RenderNode::Clip { children, .. }
        | RenderNode::Overlay { children } => children.iter().find_map(backdrop_blur_of),
        _ => None,
    }
}

/// A frosted box is a layer over a blurred copy of what the surface drew beneath its own laid-out rect, though its own style paints nothing there, at the radius it reads now, keeping its opacity and blend; a radius of nothing asks for no layer at all.
#[test]
fn a_backdrop_blur_puts_the_box_in_a_layer_that_blurs_what_is_beneath_it() {
    reset_layout_runtime();
    let radius = reactive_core::signal(12.0_f32);
    let frosted = laid_out(
        plain_box()
            .opacity(|| 0.8)
            .blend(|| BlendMode::Screen)
            .backdrop_blur(move || radius.get()),
    );
    assert_eq!(
        backdrop_blur_of(&frosted.view()),
        Some(BackdropBlur {
            radius: 12.0,
            area: Rect::new(0.0, 0.0, 40.0, 40.0),
        })
    );
    assert_eq!(layer_of(&frosted.view()), Some((0.8, BlendMode::Screen)));

    let clear = plain_box().backdrop_blur(move || radius.get());
    radius.set(0.0);
    assert_eq!(layer_of(&clear.view()), None);
    radius.set(-3.0);
    assert_eq!(
        layer_of(&clear.view()),
        None,
        "a negative radius blurs nothing"
    );
}

fn keyboard_of(card: &StyledContainer) -> Option<renderer_core::Focusable> {
    let document = crate::on_a_document();
    let view = card.view();
    drop(document);
    match view {
        RenderNode::Element { element, .. } => element.semantics.focusable,
        _ => panic!("expected the box's element"),
    }
}

#[test]
fn a_control_s_element_says_how_the_keyboard_reaches_it() {
    let (mut card, _built) = laid_out_box(|card| card.stop(focus::Role::Slider));
    settle(&mut card);
    assert_eq!(
        keyboard_of(&card),
        Some(renderer_core::Focusable {
            tab_stop: true,
            consumes: focus::Role::Slider.consumed_keys(),
        })
    );
}

#[test]
fn a_box_that_cannot_hold_focus_says_nothing_about_keys() {
    let (mut card, _built) = laid_out_box(|card| card.on_press(|_| {}));
    settle(&mut card);
    assert_eq!(keyboard_of(&card), None);
}

#[test]
fn a_disabled_control_is_no_stop_and_hands_every_key_back() {
    let (mut card, _built) = laid_out_box(|card| card.stop(focus::Role::Slider).disabled(|| true));
    settle(&mut card);
    assert_eq!(
        keyboard_of(&card),
        Some(renderer_core::Focusable::default())
    );
}

#[test]
fn declared_keys_follow_the_state_they_are_read_from() {
    let open = signal(false);
    let (mut card, _built) = laid_out_box(|card| {
        card.stop(focus::Role::ComboBox).consumes_keys(move || {
            if open.get() {
                ConsumedKeys::VERTICAL_ARROWS | ConsumedKeys::ACTIVATION
            } else {
                ConsumedKeys::ARROW_DOWN | ConsumedKeys::ACTIVATION
            }
        })
    });
    settle(&mut card);
    let closed = keyboard_of(&card).expect("a control is focusable");
    assert!(!closed.consumes.contains(ConsumedKeys::ARROW_UP));
    open.set(true);
    let opened = keyboard_of(&card).expect("a control is focusable");
    assert!(opened.consumes.contains(ConsumedKeys::VERTICAL_ARROWS));
}

fn semantics_of(card: &StyledContainer) -> renderer_core::Semantics {
    let document = crate::on_a_document();
    let view = card.view();
    drop(document);
    match view {
        RenderNode::Element { element, .. } => element.semantics.clone(),
        _ => panic!("expected the box's element"),
    }
}

/// A presented row is announced with its states but is no Tab stop, and a tap on it fires its press and leaves the keyboard where it was.
#[test]
fn a_presented_box_is_announced_but_a_tap_leaves_focus_alone() {
    focus::clear();
    let pressed = Rc::new(Cell::new(false));
    let sink = pressed.clone();
    let open = reactive_core::signal(false);
    let place = focus::SetPosition {
        level: NonZeroU32::new(2).unwrap(),
        position: NonZeroU32::MIN,
        size: NonZeroU32::new(3).unwrap(),
    };
    let (mut row, _built) = laid_out_box(|card| {
        card.presented(focus::Role::TreeItem, || {})
            .toggled(|| true)
            .expanded(move || open.get())
            .positioned(place)
            .on_press(move |_| sink.set(true))
    });
    settle(&mut row);

    let said = semantics_of(&row);
    assert_eq!(said.role, focus::Role::TreeItem);
    assert_eq!(said.toggled, Some(Toggled::On));
    assert_eq!(said.expanded, Some(false));
    assert_eq!(said.position, Some(place));
    assert_eq!(said.focusable.map(|f| f.tab_stop), Some(false));
    open.set(true);
    assert_eq!(semantics_of(&row).expanded, Some(true));

    row.on_event(&press(50.0, 50.0, PointerSource::Mouse));
    row.on_event(&release(50.0, 50.0, PointerSource::Mouse));
    assert!(pressed.get(), "the tap still fires");
    assert_eq!(focus::current(), None, "and takes no focus");
    focus::focus_next();
    assert_eq!(focus::current(), None, "nor is the box a Tab stop");
}

/// A tree row with a check says it apart from its selection, to the element and to the reader alike, re-read as the check changes; a row without one says no check.
#[test]
fn a_tree_row_says_its_check_beside_its_selection() {
    focus::clear();
    let ticked = reactive_core::signal(Toggled::Mixed);
    let (mut row, built) = laid_out_box(|card| {
        card.presented(focus::Role::TreeItem, || {})
            .toggled(|| true)
            .checked(move || ticked.get())
    });
    settle(&mut row);

    let said = semantics_of(&row);
    assert_eq!(said.toggled, Some(Toggled::On));
    assert_eq!(said.checked, Some(Toggled::Mixed));
    ticked.set(Toggled::Off);
    assert_eq!(semantics_of(&row).checked, Some(Toggled::Off));
    let exposed = focus::exposed();
    assert_eq!(exposed.len(), 1);
    assert_eq!(exposed[0].toggled, Some(Toggled::On));
    assert_eq!(exposed[0].checked, Some(Toggled::Off));
    assert_eq!(focus::checked_state(exposed[0].id), Some(Toggled::Off));

    drop(built);
    focus::clear();
    let (mut plain, _built) = laid_out_box(|card| {
        card.presented(focus::Role::TreeItem, || {})
            .toggled(|| false)
    });
    settle(&mut plain);
    assert_eq!(semantics_of(&plain).checked, None);
}

/// A box that is no control says where it sits too, as the header row of a table whose rows are not all built does, and it stays no control for saying so.
#[test]
fn a_box_that_is_no_control_says_where_it_sits() {
    focus::clear();
    let place = focus::SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::MIN,
        size: NonZeroU32::new(41).unwrap(),
    };
    let (mut header, built) = laid_out_box(|card| card.role(focus::Role::Row).positioned(place));
    settle(&mut header);
    let said = semantics_of(&header);
    assert_eq!(said.role, focus::Role::Row);
    assert_eq!(said.position, Some(place));
    assert_eq!(said.focusable, None);
    drop(built);
    assert_eq!(semantics_of(&laid_out_box(|card| card).0).position, None);

    let rows = reactive_core::signal(NonZeroU32::new(41).unwrap());
    let (mut header, _built) = laid_out_box(|card| {
        card.role(focus::Role::Row)
            .positioned_by(move || focus::SetPosition {
                size: rows.get(),
                ..place
            })
    });
    settle(&mut header);
    assert_eq!(semantics_of(&header).position, Some(place));
    rows.set(NonZeroU32::new(3).unwrap());
    assert_eq!(
        semantics_of(&header).position.map(|place| place.size.get()),
        Some(3),
        "re-read as the table's rows change"
    );
}

/// A menu button and a submenu row say what they open beside whether it is open, to the element and to the reader alike; a box that opens nothing says nothing.
#[test]
fn a_control_says_what_it_opens() {
    focus::clear();
    let open = reactive_core::signal(false);
    let (mut button, built) = laid_out_box(|card| {
        card.stop(focus::Role::Button)
            .has_popup(focus::HasPopup::Menu)
            .expanded(move || open.get())
    });
    settle(&mut button);

    let said = semantics_of(&button);
    assert_eq!(said.has_popup, Some(focus::HasPopup::Menu));
    assert_eq!(said.expanded, Some(false));
    open.set(true);
    assert_eq!(
        semantics_of(&button).has_popup,
        Some(focus::HasPopup::Menu),
        "what it opens stays the same while it opens and shuts"
    );
    let exposed = focus::exposed();
    assert_eq!(exposed.len(), 1);
    assert_eq!(exposed[0].has_popup, Some(focus::HasPopup::Menu));
    assert_eq!(exposed[0].expanded, Some(true));

    drop(built);
    focus::clear();
    let (mut row, built) = laid_out_box(|card| {
        card.presented(focus::Role::MenuItem, || {})
            .has_popup(focus::HasPopup::Menu)
    });
    settle(&mut row);
    assert_eq!(semantics_of(&row).has_popup, Some(focus::HasPopup::Menu));

    drop(built);
    focus::clear();
    let (mut plain, _built) = laid_out_box(|card| card.stop(focus::Role::Button));
    settle(&mut plain);
    assert_eq!(semantics_of(&plain).has_popup, None);
}

/// A tree keeps focus while its cursor walks the rows: the box says which row the cursor is on, by the row's element, and stops saying it once that row is gone.
#[test]
fn a_control_names_the_presented_box_its_cursor_rests_on() {
    focus::clear();
    reset_layout_runtime();
    let row = || {
        StyledContainer::new(
            LayoutStyle::new().width(100.0).height(20.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .presented(focus::Role::TreeItem, || {})
    };
    let (first, second) = (row(), row());
    let rows = [
        (first.focus_id().unwrap(), first.layout_node()),
        (second.focus_id().unwrap(), second.layout_node()),
    ];
    let cursor = reactive_core::signal(Some(0usize));
    let gone = focus::next_id();
    let on_gone = reactive_core::signal(false);
    let tree = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(40.0).flex_column(),
        |_r| RectStyle::default(),
        vec![crate::box_item(first), crate::box_item(second)],
    )
    .unwrap()
    .stop(focus::Role::Tree)
    .active_descendant(move || match on_gone.get() {
        true => Some(gone),
        false => cursor.get().map(|at| rows[at].0),
    });

    let element_of = |at: usize| Some(renderer_core::ElementId(rows[at].1.into()));
    assert_eq!(semantics_of(&tree).active_descendant, element_of(0));
    cursor.set(Some(1));
    assert_eq!(semantics_of(&tree).active_descendant, element_of(1));
    cursor.set(None);
    assert_eq!(semantics_of(&tree).active_descendant, None);
    on_gone.set(true);
    assert_eq!(
        semantics_of(&tree).active_descendant,
        None,
        "a cursor on a row that is not registered names nothing"
    );
}

/// The document focusing a tapped row reports it as focus moving there; the row is driven by the tree around it, so focus stays with the tree.
#[test]
fn the_document_focusing_a_presented_box_does_not_move_focus_to_it() {
    focus::clear();
    let (row, built) = laid_out_box(|card| card.presented(focus::Role::TreeItem, || {}));
    assert!(!focus::follow_box(renderer_core::ElementId(
        row.layout_node().into()
    )));
    assert_eq!(focus::current(), None);

    drop(built);
    let (button, _built) = laid_out_box(|card| card.stop(focus::Role::Button));
    assert!(focus::follow_box(renderer_core::ElementId(
        button.layout_node().into()
    )));
    assert_eq!(focus::current(), button.focus_id());
    focus::clear();
}

#[derive(Clone)]
struct Ring {
    width: f32,
    offset: f32,
}

const RING: Color = Color::rgba(0.1, 0.8, 0.2, 1.0);
const RING_INVALID: Color = Color::rgba(0.9, 0.1, 0.1, 1.0);
const RING_INNER: Color = Color::rgba(0.95, 0.9, 0.1, 1.0);

impl ThemeTokens for Ring {
    fn focus_ring(&self) -> Color {
        RING
    }
    fn focus_ring_invalid(&self) -> Color {
        RING_INVALID
    }
    fn focus_ring_inner(&self) -> Color {
        RING_INNER
    }
    fn focus_ring_width(&self) -> f32 {
        self.width
    }
    fn focus_ring_offset(&self) -> f32 {
        self.offset
    }
    fn radius(&self) -> f32 {
        10.0
    }
}

fn laid_out_framed_box(
    build: impl FnOnce(StyledContainer) -> StyledContainer,
) -> (StyledContainer, OwnedBuild) {
    reset_layout_runtime();
    let frame = Border::uniform(Color::BLACK, 1.0);
    let (control, built) = OwnedBuild::run(|| {
        build(
            StyledContainer::new(
                LayoutStyle::new().width(100.0).height(40.0),
                move |_r| {
                    RectStyle::default()
                        .with_border(frame)
                        .with_radius(renderer_core::BorderRadius::all(10.0))
                },
                vec![],
            )
            .unwrap(),
        )
    });
    (laid_out(control), built)
}

fn laid_out(control: StyledContainer) -> StyledContainer {
    compute_layout(
        control.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(40.0),
    )
    .unwrap();
    control
}

fn focused_control() -> (StyledContainer, FocusId, OwnedBuild) {
    let (control, built) = laid_out_framed_box(|control| control.stop(focus::Role::Button));
    let id = control.focus_id().expect("a control is focusable");
    focus::request(id);
    (control, id, built)
}

/// Every rect the box draws behind its content, its own first.
fn drawn_rects(view: &RenderNode) -> Vec<(Rect, RectStyle)> {
    let RenderNode::Element { children, .. } = view else {
        panic!("a box is an element");
    };
    let RenderNode::Group { children, .. } = &children[0] else {
        panic!("its content is a group");
    };
    children
        .iter()
        .filter_map(|child| match child {
            RenderNode::Primitive(renderer_core::DrawCommand::Rect { rect, style }) => {
                Some((*rect, **style))
            }
            _ => None,
        })
        .collect()
}

fn strictly_inside(inner: Rect, outer: Rect) -> bool {
    inner.x > outer.x
        && inner.y > outer.y
        && inner.x + inner.width < outer.x + outer.width
        && inner.y + inner.height < outer.y + outer.height
}

/// The band alone vanishes on a control filled with the ring's color, so a hairline in a second color stands between the band and the fill.
#[test]
fn the_default_ring_is_the_theme_s_band_on_the_box_s_edge_over_a_hairline_inside_it() {
    set_theme(Ring {
        width: 3.0,
        offset: 0.0,
    });
    let (control, id, _built) = focused_control();
    let rects = drawn_rects(&control.view());
    assert_eq!(
        rects[0].1.border,
        Some(Border::uniform(RING, 3.0).as_focus_ring())
    );
    assert_eq!(rects.len(), 2, "the box and the hairline inside its band");
    assert!(strictly_inside(rects[1].0, rects[0].0));
    assert_eq!(
        rects[1].1.border,
        Some(Border::uniform(RING_INNER, 1.5).as_focus_ring())
    );
    assert_eq!(
        focus_ring(),
        FocusRing {
            band: RING,
            hairline: RING_INNER,
            width: 3.0,
        }
    );
    focus::release(id);
}

/// The ring covers the frame that says a control is wrong, so it says so itself, on the control and on a frame drawing the ring of the control inside it.
#[test]
fn the_ring_of_a_control_whose_value_is_wrong_is_in_the_theme_s_color_for_it() {
    set_theme(Ring {
        width: 2.0,
        offset: 0.0,
    });
    let wrong = signal(false);
    let (control, _built) = laid_out_framed_box(|control| {
        control
            .stop(focus::Role::Button)
            .invalid(move || wrong.get())
    });
    let id = control.focus_id().expect("a control is focusable");
    focus::request(id);
    let frame = StyledContainer::new(LayoutStyle::new(), |_r| RectStyle::default(), vec![])
        .unwrap()
        .frames_focus_of(move || Some(id));
    let bands = || {
        [control.view(), frame.view()].map(|view| rect_style(&view).and_then(|style| style.border))
    };
    let band = |color| Some(Border::uniform(color, 2.0).as_focus_ring());
    assert_eq!(bands(), [band(RING); 2]);
    wrong.set(true);
    assert_eq!(bands(), [band(RING_INVALID); 2]);
    focus::release(id);
}

#[test]
fn an_offset_ring_keeps_the_box_s_border_and_stands_inside_it() {
    set_theme(Ring {
        width: 2.0,
        offset: 4.0,
    });
    let (control, id, _built) = focused_control();
    let rects = drawn_rects(&control.view());
    assert_eq!(rects[0].1.border, Some(Border::uniform(Color::BLACK, 1.0)));
    let [(box_rect, _), (band_rect, band), (hairline_rect, hairline)] = rects[..] else {
        panic!("the box, then the ring's band and hairline as rects of their own: {rects:?}");
    };
    assert_eq!(
        band.border,
        Some(Border::uniform(RING, 2.0).as_focus_ring())
    );
    assert_eq!(
        hairline.border,
        Some(Border::uniform(RING_INNER, 1.0).as_focus_ring())
    );
    assert!(strictly_inside(band_rect, box_rect));
    assert!(strictly_inside(hairline_rect, band_rect));
    focus::release(id);
}

/// A list's cursor rests on a row that does not hold focus, and is the same ring a focused control wears.
#[test]
fn a_keyboard_cursor_draws_the_focus_ring_while_it_answers_one() {
    set_theme(Ring {
        width: 2.0,
        offset: 0.0,
    });
    focus::clear();
    let at_cursor = signal(false);
    let (row, built) =
        laid_out_framed_box(|row| row.keyboard_cursor(move || at_cursor.get().then(focus_ring)));
    assert_eq!(row.focus_id(), None, "the row takes no focus itself");
    let rects = drawn_rects(&row.view());
    assert_eq!(rects.len(), 1);
    assert_eq!(rects[0].1.border, Some(Border::uniform(Color::BLACK, 1.0)));

    at_cursor.set(true);
    let rects = drawn_rects(&row.view());
    assert_eq!(
        rects[0].1.border,
        Some(Border::uniform(RING, 2.0).as_focus_ring())
    );
    assert_eq!(
        rects[1].1.border,
        Some(Border::uniform(RING_INNER, 1.0).as_focus_ring())
    );

    let tone = Color::rgba(0.8, 0.1, 0.5, 1.0);
    drop(built);
    let (tinted, _built) =
        laid_out_framed_box(|row| row.keyboard_cursor(move || Some(focus_ring().with_band(tone))));
    let rects = drawn_rects(&tinted.view());
    assert_eq!(
        rects[0].1.border,
        Some(Border::uniform(tone, 2.0).as_focus_ring())
    );
    assert_eq!(
        rects[1].1.border,
        Some(Border::uniform(RING_INNER, 1.0).as_focus_ring()),
        "a cursor in a color of its own keeps the theme's hairline"
    );
}

/// A control that runs the same command as a key says so in the form a reader takes, under the keyboard convention in force and re-read as what it reads changes; while it names no chord it says nothing.
#[test]
fn a_control_says_the_keys_that_run_its_command() {
    use platform_core::{Chord, KeyboardConvention, set_keyboard_convention};

    let parsed = |text: &str| Chord::parse(text).expect("the chord parses");
    focus::clear();
    let chord = reactive_core::signal(Some(parsed("Mod+Shift+Z")));
    let (mut button, built) = laid_out_box(|card| {
        card.stop(focus::Role::Button)
            .keyboard_shortcut(move || chord.get())
    });
    settle(&mut button);

    set_keyboard_convention(KeyboardConvention::Pc);
    assert_eq!(
        semantics_of(&button).keyboard_shortcut.as_deref(),
        Some("Control+Shift+Z")
    );
    assert_eq!(
        focus::exposed()[0].keyboard_shortcut.as_deref(),
        Some("Control+Shift+Z")
    );
    set_keyboard_convention(KeyboardConvention::Mac);
    assert_eq!(
        semantics_of(&button).keyboard_shortcut.as_deref(),
        Some("Shift+Meta+Z")
    );
    set_keyboard_convention(KeyboardConvention::Pc);

    chord.set(Some(parsed("Alt+1")));
    assert_eq!(
        semantics_of(&button).keyboard_shortcut.as_deref(),
        Some("Alt+1")
    );
    chord.set(None);
    assert_eq!(semantics_of(&button).keyboard_shortcut, None);

    drop(built);
    focus::clear();
    let (mut plain, _built) = laid_out_box(|card| card.stop(focus::Role::Button));
    settle(&mut plain);
    assert_eq!(semantics_of(&plain).keyboard_shortcut, None);
}

/// The header of a grid's column says which way the rows are sorted by it, to the element and to the reader alike, and follows the sort as it moves.
#[test]
fn a_column_header_says_which_way_its_column_sorts_the_rows() {
    focus::clear();
    let sort = reactive_core::signal(None);
    let (mut header, _built) = laid_out_box(|card| {
        card.presented(focus::Role::ColumnHeader, || {})
            .sorted(move || sort.get())
    });
    settle(&mut header);

    assert_eq!(semantics_of(&header).sort, None);
    sort.set(Some(focus::SortDirection::Ascending));
    assert_eq!(
        semantics_of(&header).sort,
        Some(focus::SortDirection::Ascending)
    );
    let exposed = focus::exposed();
    assert_eq!(exposed.len(), 1);
    assert_eq!(exposed[0].role, focus::Role::ColumnHeader);
    assert_eq!(exposed[0].sort, Some(focus::SortDirection::Ascending));
}

/// The header of a table's column, read with a reader's own commands rather than walked by a cursor, is no control and still says which way its column sorts the rows.
#[test]
fn a_column_header_that_is_no_control_says_which_way_its_column_sorts_the_rows() {
    focus::clear();
    let sort = reactive_core::signal(Some(focus::SortDirection::Descending));
    let (mut header, _built) = laid_out_box(|card| {
        card.role(focus::Role::ColumnHeader)
            .sorted(move || sort.get())
    });
    settle(&mut header);

    assert_eq!(
        semantics_of(&header).sort,
        Some(focus::SortDirection::Descending)
    );
    sort.set(None);
    assert_eq!(semantics_of(&header).sort, None);
    assert!(focus::exposed().is_empty(), "no control was registered");
}

/// A list box that lets several of its options be chosen says so to the element and to the reader alike; one that did not say so does not.
#[test]
fn a_control_that_lets_several_items_be_chosen_says_so() {
    focus::clear();
    let (mut several, built) =
        laid_out_box(|card| card.stop(focus::Role::ListBox).multiselectable());
    settle(&mut several);
    assert!(semantics_of(&several).multiselectable);
    let exposed = focus::exposed();
    assert_eq!(exposed.len(), 1);
    assert!(exposed[0].multiselectable);

    drop(built);
    focus::clear();
    let (mut one, _built) = laid_out_box(|card| card.stop(focus::Role::ListBox));
    settle(&mut one);
    assert!(!semantics_of(&one).multiselectable);
    assert!(!focus::exposed()[0].multiselectable);
}

/// The width a laid-out `node` ends up with in a row of 300.
fn width_in_a_row(node: layout_core::NodeId) -> f32 {
    let row = crate::container::Container::new(LayoutStyle::new().flex_row().width(300.0), vec![])
        .unwrap();
    crate::context::set_children(row.layout_node(), &[node]).unwrap();
    crate::context::compute_layout(
        row.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    crate::context::layout_signal(node).unwrap().get().width
}

#[test]
fn a_placement_wins_over_the_style_the_item_declares() {
    reset_layout_runtime();
    let item = crate::container::Container::new(LayoutStyle::new().width(50.0), vec![]).unwrap();
    place_item(item.layout_node(), |style| style.width(80.0)).unwrap();
    assert_eq!(width_in_a_row(item.layout_node()), 80.0);
}

/// A component that restyles itself, as one sized off the theme does, keeps where its caller placed it.
#[test]
fn a_placement_outlives_the_item_declaring_another_style() {
    reset_layout_runtime();
    let wide = reactive_core::signal(50.0f32);
    let item = crate::container::Container::new(LayoutStyle::new(), vec![]).unwrap();
    let node = item.layout_node();
    style_follows(node, move || {
        LayoutStyle::new().width(wide.get()).height(10.0)
    });
    place_item(node, |style| style.width(80.0)).unwrap();
    wide.set(60.0);
    assert_eq!(width_in_a_row(node), 80.0);
}

#[test]
fn a_placement_follows_what_it_reads() {
    reset_layout_runtime();
    let wide = reactive_core::signal(80.0f32);
    let item = crate::container::Container::new(LayoutStyle::new().width(50.0), vec![]).unwrap();
    let node = item.layout_node();
    place_item(node, move |style| style.width(wide.get())).unwrap();
    wide.set(120.0);
    assert_eq!(width_in_a_row(node), 120.0);
}

/// A caller can take a component out of the flow, but showing it never undoes what the component hides of itself.
#[test]
fn a_box_is_hidden_while_either_it_or_its_caller_hides_it() {
    reset_layout_runtime();
    let hides_itself = reactive_core::signal(true);
    let caller_shows = reactive_core::signal(true);
    let item = crate::container::Container::new(LayoutStyle::new(), vec![]).unwrap();
    let node = item.layout_node();
    style_follows(node, move || LayoutStyle::new().shown(!hides_itself.get()));
    place_item(node, move |style| style.shown(caller_shows.get())).unwrap();
    assert!(crate::peek_hidden(node), "hidden by the component");

    hides_itself.set(false);
    assert!(!crate::peek_hidden(node), "shown by both");

    caller_shows.set(false);
    assert!(crate::peek_hidden(node), "hidden by the caller");
}

/// A state handed as an `Option` decides when the box is built whether it toggles at all: `None` says no on/off state, and `Some` is followed.
#[test]
fn a_box_handed_no_toggle_state_has_none_and_one_handed_a_state_follows_it() {
    focus::clear();
    let (mut plain, built) = laid_out_box(|card| {
        card.stop(focus::Role::Button)
            .maybe_toggled(None::<RwSignal<bool>>)
    });
    settle(&mut plain);
    assert_eq!(semantics_of(&plain).toggled, None);
    drop(built);

    let on = reactive_core::signal(false);
    let (mut toggle, _built) =
        laid_out_box(|card| card.stop(focus::Role::Button).maybe_toggled(Some(on)));
    settle(&mut toggle);
    assert_eq!(semantics_of(&toggle).toggled, Some(Toggled::Off));
    on.set(true);
    assert_eq!(semantics_of(&toggle).toggled, Some(Toggled::On));
}

/// A check handed as an `Option` decides when the box is built whether it carries one, and the one it is handed is followed, the part ticked of what it stands for included.
#[test]
fn a_box_handed_no_check_has_none_and_one_handed_a_check_follows_it() {
    focus::clear();
    let (mut plain, built) = laid_out_box(|card| {
        card.stop(focus::Role::TreeItem)
            .maybe_checked(None::<RwSignal<Toggled>>)
    });
    settle(&mut plain);
    assert_eq!(semantics_of(&plain).checked, None);
    drop(built);

    let ticked = reactive_core::signal(Toggled::Mixed);
    let (mut row, _built) =
        laid_out_box(|card| card.stop(focus::Role::TreeItem).maybe_checked(Some(ticked)));
    settle(&mut row);
    assert_eq!(semantics_of(&row).checked, Some(Toggled::Mixed));
    ticked.set(Toggled::On);
    assert_eq!(semantics_of(&row).checked, Some(Toggled::On));
}

/// A role handed as an `Option` only describes the box, whatever the role, and `None` leaves it with no role: making a box a Tab stop is [`StyledContainer::stop`]'s, said where it is meant.
#[test]
fn a_role_handed_as_an_option_only_describes_the_box() {
    focus::clear();
    let (mut none, built) =
        laid_out_box(|card| card.maybe_described_role(None::<renderer_core::Role>));
    settle(&mut none);
    assert_eq!(none.focus_id(), None);
    assert_eq!(none.declared_role(), None);
    drop(built);

    let (mut region, _built) =
        laid_out_box(|card| card.maybe_described_role(Some(renderer_core::Role::Navigation)));
    settle(&mut region);
    assert_eq!(region.focus_id(), None);
    assert_eq!(
        region.declared_role(),
        Some(&renderer_core::Role::Navigation)
    );
}

fn own_element(node: &RenderNode) -> std::sync::Arc<renderer_core::Element> {
    match node {
        RenderNode::Element { element, .. } => element.clone(),
        _ => panic!("a box is an element first"),
    }
}

/// A ghost box at rest paints nothing, so it draws nothing, and a document is still told the frame it declares in no color, for a reader's forced colors to repaint; under the pointer its wash is drawn, on the same frame.
#[test]
fn a_box_that_paints_nothing_draws_nothing_and_declares_its_frame_to_a_document() {
    reset_layout_runtime();
    let ghost = |wash: Color| {
        RectStyle::filled(wash, 6.0).with_border(Border::uniform(Color::TRANSPARENT, 1.5))
    };
    let mut card = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(32.0),
        move |_| ghost(Color::TRANSPARENT),
        vec![],
    )
    .unwrap()
    .hover_style(move |_| ghost(Color::BLACK.with_alpha(0.1)))
    .on_press(|_| {});
    compute_layout(
        card.layout_node(),
        AvailableSpace::Definite(80.0),
        AvailableSpace::Definite(32.0),
    )
    .unwrap();

    let document = crate::on_a_document();
    let resting = card.view();
    drop(document);
    assert!(drawn_rects(&resting).is_empty());
    assert_eq!(
        own_element(&resting).unpainted_frame,
        Some(renderer_core::UnpaintedFrame {
            widths: [1.5; 4],
            kind: renderer_core::BorderKind::Frame,
            radius: BorderRadius::all(6.0),
        })
    );

    card.on_event(&Event::PointerMoved {
        x: 40.0,
        y: 16.0,
        source: PointerSource::Mouse,
    });
    let document = crate::on_a_document();
    let hovered = card.view();
    drop(document);
    assert_eq!(
        drawn_rects(&hovered),
        [(
            Rect::new(0.0, 0.0, 80.0, 32.0),
            ghost(Color::BLACK.with_alpha(0.1))
        )]
    );
    assert_eq!(own_element(&hovered).unpainted_frame, None);
}

fn projects() -> platform_core::Location {
    platform_core::Location::root().segment("projects")
}

fn link_to_projects() -> renderer_core::Role {
    renderer_core::Role::Link(renderer_core::Link::to(Destination::Route(projects())))
}

fn shown_from_the_root() {
    focus::clear();
    platform_core::receive_location_history(vec![platform_core::Location::root()]);
}

/// A destination handed as an `Option` decides when the box is built whether it is a link: `None` leaves the control it was, and a target makes it a link over the role it was given, followed as one.
#[test]
fn a_control_handed_no_target_stays_one_and_one_handed_a_target_is_a_link() {
    shown_from_the_root();
    let (mut button, built) =
        laid_out_box(|card| card.stop(focus::Role::Button).maybe_to(None::<LinkTarget>));
    settle(&mut button);
    assert_eq!(semantics_of(&button).role, focus::Role::Button);
    drop(built);

    let (mut link, _built) = laid_out_box(|card| {
        card.stop(focus::Role::Button)
            .maybe_to(LinkTarget::from(projects()))
    });
    settle(&mut link);
    assert_eq!(semantics_of(&link).role, link_to_projects());
    assert_eq!(
        semantics_of(&link).focusable.map(|f| f.tab_stop),
        Some(true)
    );
    let id = link.focus_id().expect("a link takes focus");
    assert!(focus::perform(id, focus::AccessAction::Activate));
    assert_eq!(
        platform_core::location_history(),
        vec![platform_core::Location::root(), projects()]
    );
}

#[test]
fn a_target_with_nowhere_to_go_is_a_link_that_cannot_be_followed() {
    shown_from_the_root();
    let (mut link, _built) = laid_out_box(|card| {
        card.stop(focus::Role::Button)
            .maybe_to(Some(LinkTarget::of(|| None::<platform_core::Location>)))
    });
    settle(&mut link);
    let said = semantics_of(&link);
    assert_eq!(
        said.role,
        renderer_core::Role::Link(renderer_core::Link::default())
    );
    assert!(said.disabled);
}

#[test]
fn a_box_with_a_destination_stays_a_link_whatever_role_it_is_declared_after() {
    shown_from_the_root();
    let (mut link, _built) = laid_out_box(|card| {
        card.to(|| Destination::Route(projects()))
            .stop(focus::Role::Button)
    });
    settle(&mut link);
    assert_eq!(semantics_of(&link).role, link_to_projects());
    assert_eq!(
        link.declared_role().and_then(|role| role.link()),
        Some(&renderer_core::Link::default())
    );
}

/// An owner's item that is a link is reached through the owner, announced as a link and followed when activated, whichever of `presented` and `to` the box is given first.
#[test]
fn a_presented_link_is_its_owner_s_item_in_either_order() {
    for link_first in [true, false] {
        shown_from_the_root();
        let reached = Rc::new(Cell::new(false));
        let sink = reached.clone();
        let reach = move || sink.set(true);
        let (mut item, _built) = laid_out_box(|item| match link_first {
            true => item
                .maybe_to(LinkTarget::from(projects()))
                .presented(focus::Role::Button, reach),
            false => item
                .presented(focus::Role::Button, reach)
                .maybe_to(LinkTarget::from(projects())),
        });
        settle(&mut item);

        let said = semantics_of(&item);
        assert_eq!(said.role, link_to_projects(), "link first: {link_first}");
        assert_eq!(
            said.focusable.map(|f| f.tab_stop),
            Some(false),
            "link first: {link_first}"
        );
        let id = item.focus_id().expect("a presented item has an id");
        let exposed = focus::exposed();
        let entry = exposed
            .iter()
            .find(|entry| entry.id == id)
            .expect("a presented item is exposed");
        assert!(entry.role.link().is_some(), "link first: {link_first}");

        focus::focus_next();
        assert_eq!(focus::current(), None, "link first: {link_first}");
        focus::request(id);
        assert!(reached.get(), "link first: {link_first}");
        assert_eq!(focus::current(), None, "link first: {link_first}");

        assert!(focus::perform(id, focus::AccessAction::Activate));
        assert_eq!(
            platform_core::location_history(),
            vec![platform_core::Location::root(), projects()],
            "link first: {link_first}"
        );
        item.on_event(&press(50.0, 50.0, PointerSource::Mouse));
        item.on_event(&release(50.0, 50.0, PointerSource::Mouse));
        assert_eq!(
            platform_core::location_history(),
            vec![platform_core::Location::root(), projects(), projects()],
            "a tap follows it too: link first: {link_first}"
        );
        assert_eq!(focus::current(), None, "link first: {link_first}");
    }
}

/// A field's frame passes a tap on its padding to the control it frames, as a label does, without being a button itself: the control is already one, and a reader offered a second would find it wrapping the first.
#[test]
fn a_frame_passes_a_tap_on_its_padding_to_the_control_it_frames() {
    reset_layout_runtime();
    focus::clear();
    let fired: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    let sink = fired.clone();
    let control = StyledContainer::new(
        LayoutStyle::new().width(60.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| sink.set(sink.get() + 1))
    .stop(focus::Role::Button);
    let inner = control.focus_id().expect("a control");
    let mut frame = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(40.0).pad(10.0),
        |_r| RectStyle::default(),
        vec![crate::box_item(control)],
    )
    .unwrap()
    .presses(move || Some(inner));
    compute_layout(
        frame.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(40.0),
    )
    .unwrap();

    let _ = frame.view();
    frame.on_event(&press(5.0, 5.0, PointerSource::Mouse));
    frame.on_event(&release(5.0, 5.0, PointerSource::Mouse));
    assert_eq!(fired.get(), 1, "the tap on the padding pressed the control");
    frame.on_event(&press(40.0, 20.0, PointerSource::Mouse));
    frame.on_event(&release(40.0, 20.0, PointerSource::Mouse));
    assert_eq!(fired.get(), 2, "and a tap on the control presses it once");
    assert_eq!(
        roles_on_every_target(&frame),
        [renderer_core::Role::Group, renderer_core::Role::Group]
    );
}

/// A caption passes a tap to the control it names as focus alone, without pressing it and without being a button itself, and the control shows its ring, since the tap landed elsewhere.
#[test]
fn a_caption_passes_a_tap_to_its_control_as_focus_alone() {
    reset_layout_runtime();
    focus::clear();
    let fired: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    let sink = fired.clone();
    let control = StyledContainer::new(
        LayoutStyle::new().width(60.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| sink.set(sink.get() + 1))
    .stop(focus::Role::ComboBox);
    let inner = control.focus_id().expect("a control");
    let _control = control.view();
    let mut caption = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .focuses(move || Some(inner));
    compute_layout(
        caption.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();

    let _ = caption.view();
    caption.on_event(&press(5.0, 5.0, PointerSource::Mouse));
    caption.on_event(&release(5.0, 5.0, PointerSource::Mouse));
    assert_eq!(focus::current(), Some(inner), "the tap focused the control");
    assert!(focus::is_focus_visible(inner), "with its ring");
    assert_eq!(fired.get(), 0, "and pressed nothing");
    assert_eq!(
        roles_on_every_target(&caption),
        [renderer_core::Role::Group, renderer_core::Role::Group]
    );
    focus::clear();
}

/// A control set in a frame that draws its ring draws none of its own, so its focus shows once, on the frame.
#[test]
fn a_control_ringed_by_its_frame_draws_no_ring_of_its_own() {
    reset_layout_runtime();
    focus::clear();
    let control = StyledContainer::new(
        LayoutStyle::new().width(60.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(|_| ())
    .stop(focus::Role::ComboBox)
    .ringed_by_frame(|| true);
    let inner = control.focus_id().expect("a control");
    focus::request(inner);
    assert!(focus::is_focus_visible(inner));
    assert_eq!(rect_style(&control.view()).and_then(|s| s.border), None);
    let frame = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(40.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .frames_focus_of(move || Some(inner));
    assert!(rect_style(&frame.view()).and_then(|s| s.border).is_some());
}

/// A box that takes focus is announced with its role and is no Tab stop, and a press on it that nothing inside takes gives it the keyboard, as a press on a control does.
#[test]
fn a_box_that_takes_focus_is_no_stop_and_a_press_on_it_gives_it_the_keyboard() {
    focus::clear();
    let (mut dialog, _built) = laid_out_box(|card| card.takes_focus(focus::Role::Dialog));
    settle(&mut dialog);

    let said = semantics_of(&dialog);
    assert_eq!(said.role, focus::Role::Dialog);
    assert_eq!(said.focusable.map(|f| f.tab_stop), Some(false));
    focus::focus_next();
    assert_eq!(focus::current(), None, "Tab does not stop at it");

    dialog.on_event(&press(50.0, 50.0, PointerSource::Mouse));
    dialog.on_event(&release(50.0, 50.0, PointerSource::Mouse));
    assert_eq!(focus::current(), dialog.focus_id());
    assert!(semantics_of(&dialog).focused);
    focus::clear();
}

fn pressed(key: Key, modifiers: platform_core::ModifiersState) -> Event {
    Event::KeyPressed {
        key,
        modifiers,
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

const ALT: platform_core::ModifiersState = platform_core::ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: true,
    is_meta: false,
};

/// A slider in a side panel, with a shortcut table at the root and another on a sibling drawn before the panel, each recording what it heard into `heard` by name.
fn panel_with_slider(
    heard: &Rc<std::cell::RefCell<Vec<&'static str>>>,
) -> (StyledContainer, FocusId) {
    let note = |name: &'static str| {
        let heard = Rc::clone(heard);
        move |key: &Key| {
            heard.borrow_mut().push(name);
            matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::PageUp))
        }
    };
    let sized = || LayoutStyle::new().width(40.0).height(20.0);
    let sibling = StyledContainer::new(sized(), |_r| RectStyle::default(), vec![])
        .unwrap()
        .on_any_key(note("sibling table"));
    let slider = StyledContainer::new(sized(), |_r| RectStyle::default(), vec![])
        .unwrap()
        .stop(focus::Role::Slider)
        .on_key(note("slider"));
    let id = slider.focus_id().expect("a control is focusable");
    let panel = Container::new(LayoutStyle::new().flex_column(), vec![Box::new(slider)]).unwrap();
    let root = StyledContainer::new(
        LayoutStyle::new().flex_column().width(100.0).height(100.0),
        |_r| RectStyle::default(),
        vec![Box::new(sibling), Box::new(panel)],
    )
    .unwrap()
    .on_any_key(note("root table"));
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    (root, id)
}

/// The focused control answers a key before any shortcut table, the one around it or one drawn before it elsewhere in the tree, and a table hears only what the control left: Alt+← steps a slider in a side panel finer rather than running the app's back.
#[test]
fn the_focused_control_answers_before_every_shortcut_table() {
    reset_layout_runtime();
    focus::clear();
    let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (mut root, slider) = panel_with_slider(&heard);
    focus::request(slider);

    assert_eq!(
        root.on_event(&pressed(Key::Named(NamedKey::ArrowLeft), ALT)),
        EventResult::Handled
    );
    assert_eq!(
        *heard.borrow(),
        ["slider"],
        "the slider took it, so no table heard it"
    );

    heard.borrow_mut().clear();
    assert_eq!(
        root.on_event(&pressed(Key::Named(NamedKey::PageUp), ALT)),
        EventResult::Handled
    );
    assert_eq!(
        *heard.borrow(),
        ["root table"],
        "a chord the slider does not keep is never offered to it, and the tables hear it in the order the tree holds them"
    );

    heard.borrow_mut().clear();
    focus::clear();
    root.on_event(&pressed(Key::Named(NamedKey::ArrowLeft), ALT));
    assert_eq!(
        *heard.borrow(),
        ["root table"],
        "with no control focused, the table answers"
    );
}

/// A control's own key handler is offered only the keys and chords it keeps, so it never acts on a key a host sharing the keyboard acts on as well; a key no set can name is offered as it is.
#[test]
fn a_control_is_offered_only_the_keys_it_keeps() {
    let heard: Rc<std::cell::RefCell<Vec<Key>>> = Rc::default();
    let log = Rc::clone(&heard);
    let (mut card, _, _built) = pressable_control(|card| {
        card.stop(focus::Role::Button).on_key(move |key: &Key| {
            log.borrow_mut().push(key.clone());
            true
        })
    });
    let plain = platform_core::ModifiersState::default();
    let ctrl = platform_core::ModifiersState {
        is_ctrl: true,
        ..plain
    };

    for (key, modifiers) in [
        (Key::Named(NamedKey::ArrowDown), plain),
        (Key::Char('k'), plain),
        (Key::Named(NamedKey::Escape), plain),
        (Key::Named(NamedKey::Space), ctrl),
    ] {
        assert_eq!(
            card.on_event(&pressed(key.clone(), modifiers)),
            EventResult::Ignored,
            "{key:?} with {modifiers:?} is the host's"
        );
    }
    assert!(heard.borrow().is_empty(), "{:?}", heard.borrow());
    card.on_event(&pressed(Key::Named(NamedKey::Space), plain));
    card.on_event(&pressed(Key::Char('ñ'), plain));
    assert_eq!(
        *heard.borrow(),
        [Key::Named(NamedKey::Space), Key::Char('ñ')],
        "a key the button keeps, and one no set names"
    );
}

/// A key the control declares is offered to it, and a chord read from the key under the layout when Alt composed another character.
#[test]
fn a_declared_key_is_offered_and_alt_reads_the_key_under_the_layout() {
    let heard: Rc<std::cell::RefCell<Vec<Key>>> = Rc::default();
    let log = Rc::clone(&heard);
    let (mut card, _, _built) = pressable_control(|card| {
        card.stop(focus::Role::Button)
            .consumes_keys(|| {
                ConsumedKeys::ESCAPE
                    | ConsumedKeys::character('s').chord(platform_core::ChordModifiers::ALT)
            })
            .on_key(move |key: &Key| {
                log.borrow_mut().push(key.clone());
                true
            })
    });
    card.on_event(&pressed(
        Key::Named(NamedKey::Escape),
        platform_core::ModifiersState::default(),
    ));
    card.on_event(&Event::KeyPressed {
        key: Key::Char('ß'),
        modifiers: ALT,
        unmodified: Some(Key::Char('s')),
        delivery: Delivery::Direct,
    });
    assert_eq!(
        *heard.borrow(),
        [Key::Named(NamedKey::Escape), Key::Char('ß')]
    );
}

/// A 100 px box around one 20 px control at its top left, writing whether it is engaged and whether it is revealed, over a blank 100 px box beneath it.
struct Region {
    page: StyledContainer,
    engaged: RwSignal<bool>,
    revealed: RwSignal<bool>,
    control: FocusId,
}

const ON_THE_CONTROL: (f64, f64) = (10.0, 10.0);
const IN_THE_REGION: (f64, f64) = (60.0, 60.0);
const BENEATH_IT: (f64, f64) = (50.0, 150.0);

impl Region {
    fn new() -> Self {
        reset_layout_runtime();
        focus::clear();
        crate::pointer::reset_pointer();
        crate::pointer::set_pointer_hover(PointerHover::Available);
        let control = StyledContainer::new(
            LayoutStyle::new().width(20.0).height(20.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .stop(focus::Role::Button)
        .on_press(|_| {});
        let id = control.focus_id().expect("a control takes focus");
        let (engaged, revealed) = (signal(false), signal(false));
        let region = StyledContainer::new(
            LayoutStyle::new().flex_column().width(100.0).height(100.0),
            |_r| RectStyle::default(),
            vec![Box::new(control)],
        )
        .unwrap()
        .track_engaged(engaged)
        .track_revealed(revealed);
        let beneath = StyledContainer::new(
            LayoutStyle::new().width(100.0).height(100.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap();
        let page = StyledContainer::new(
            LayoutStyle::new().flex_column().width(100.0).height(200.0),
            |_r| RectStyle::default(),
            vec![Box::new(region), Box::new(beneath)],
        )
        .unwrap();
        compute_layout(
            page.layout_node(),
            AvailableSpace::Definite(100.0),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
        Self {
            page,
            engaged,
            revealed,
            control: id,
        }
    }

    /// Hands `event` to the page as the runner does, the pointer's registry first.
    fn send(&mut self, event: Event) {
        crate::pointer::observe_pointer(&event);
        self.page.on_event(&event);
    }

    fn mouse_at(&mut self, (x, y): (f64, f64)) {
        self.send(Event::PointerMoved {
            x,
            y,
            source: PointerSource::Mouse,
        });
    }

    fn tap(&mut self, (x, y): (f64, f64)) {
        let finger = PointerSource::Touch { id: 1 };
        self.send(press(x, y, finger.clone()));
        self.send(release(x, y, finger));
    }

    fn shown(&self) -> (bool, bool) {
        (self.engaged.get(), self.revealed.get())
    }
}

#[test]
fn a_box_is_engaged_and_revealed_while_the_mouse_is_over_it() {
    let mut region = Region::new();
    assert_eq!(region.shown(), (false, false), "hidden at rest");

    region.mouse_at(IN_THE_REGION);
    assert_eq!(region.shown(), (true, true), "the mouse over the box");
    region.mouse_at(BENEATH_IT);
    assert_eq!(region.shown(), (false, false), "and leaving it");

    region.send(Event::PointerMoved {
        x: IN_THE_REGION.0,
        y: IN_THE_REGION.1,
        source: PointerSource::Touch { id: 1 },
    });
    assert_eq!(
        region.shown(),
        (false, false),
        "a finger moving over it does not hover"
    );
}

#[test]
fn a_box_is_engaged_and_revealed_while_focus_shows_inside_it() {
    let region = Region::new();
    focus::request(region.control);
    assert_eq!(
        region.shown(),
        (true, true),
        "the keyboard reaching the control inside"
    );
    focus::request_from_pointer(region.control);
    assert_eq!(
        region.shown(),
        (false, false),
        "a press that takes focus shows no ring"
    );
    focus::clear();
}

#[test]
fn a_touch_press_in_a_box_engages_it_until_a_mouse_moves() {
    let mut region = Region::new();
    region.tap(IN_THE_REGION);
    assert_eq!(region.shown(), (true, true), "a finger pressed in the box");

    region.mouse_at(BENEATH_IT);
    assert_eq!(
        region.shown(),
        (false, false),
        "the mouse moving again hands the box back to hover"
    );
}

#[test]
fn a_touch_press_engages_a_box_until_both_a_later_press_and_focus_are_elsewhere() {
    let mut region = Region::new();
    region.tap(ON_THE_CONTROL);
    assert!(focus::is_focused(region.control), "the tap took focus");
    assert_eq!(region.shown(), (true, true));

    region.tap(BENEATH_IT);
    assert_eq!(
        region.shown(),
        (true, true),
        "a press elsewhere leaves it engaged while focus is still inside"
    );
    focus::clear();
    assert_eq!(region.shown(), (false, false), "and focus leaving ends it");
    focus::request_from_pointer(region.control);
    assert_eq!(
        region.shown(),
        (false, false),
        "nor does focus coming back unshown bring the touch back"
    );
    focus::clear();

    region.tap(IN_THE_REGION);
    assert_eq!(region.shown(), (true, true));
    region.tap(BENEATH_IT);
    assert_eq!(
        region.shown(),
        (false, false),
        "with focus never inside, a press elsewhere ends it at once"
    );
}

#[test]
fn a_box_is_always_revealed_but_not_engaged_where_the_pointer_cannot_hover() {
    let region = Region::new();
    crate::pointer::set_pointer_hover(PointerHover::Unavailable);
    assert_eq!(
        region.shown(),
        (false, true),
        "hover could never reveal it, and nobody is at it"
    );
    crate::pointer::set_pointer_hover(PointerHover::Available);
    assert_eq!(region.shown(), (false, false));
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "`gap` does nothing on a leaf")]
fn a_placement_that_comes_to_say_what_the_item_cannot_apply_stops_a_debug_build() {
    reset_layout_runtime();
    let spaced = signal(false);
    let (leaf, _) = crate::context::new_leaf(LayoutStyle::new()).unwrap();
    place_item(leaf, move |style| match spaced.get() {
        true => style.gap(4.0),
        false => style,
    })
    .unwrap();
    spaced.set(true);
}

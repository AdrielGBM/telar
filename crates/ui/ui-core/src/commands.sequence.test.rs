use std::borrow::Cow;
use std::rc::Rc;
use std::time::Duration;

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::{
    Event, KeyPosition, KeyboardConvention, NamedKey, PointerButton, PointerSource,
};
use reactive_core::{RwSignal, advance_clock, fire_timers, signal, untrack};
use renderer_core::{Color, TextStyle};

use super::*;
use crate::test_support::{
    Ran, bound, boxed, button, ctrl, fresh, hearing_warnings, keys_of, letter, named, send, taken,
    window,
};
use crate::{
    ComponentList, EventResult, Input, LayoutItem, Lines, SurfaceCanvas, box_item,
    set_sequence_timeout, use_pending_keys,
};

fn pending() -> Option<String> {
    untrack(use_pending_keys).map(|keys| keys.text(KeyboardConvention::Pc))
}

fn wait(by: Duration) {
    advance_clock(by);
    fire_timers();
}

/// A window whose page holds `content` and binds each command of `named` on its keys.
fn page(
    content: Vec<Box<dyn LayoutItem>>,
    named: &[(&'static str, &'static str)],
    ran: &Ran,
) -> ComponentList {
    let tables: Vec<_> = named
        .iter()
        .map(|(name, keys)| bound(CommandScope::Surface, name, keys, ran))
        .collect();
    window(boxed(content).commands(tables))
}

/// A field with the caret, and what is typed into it.
fn field() -> (Box<dyn LayoutItem>, FocusId, RwSignal<String>) {
    let text = signal(String::new());
    let field = Input::new(
        text,
        Lines::One,
        LayoutStyle::new().width(100.0).height(20.0),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap();
    let id = field.focus_id();
    (box_item(field), id, text)
}

#[test]
fn a_sequence_runs_its_command_on_its_last_step_and_shows_the_ones_before() {
    let ran = fresh();
    let mut tree = page(vec![], &[("save_all", "Ctrl+K Ctrl+A S")], &ran);
    assert_eq!(pending(), None);
    for (press, shown) in [(ctrl('k'), "Ctrl+K"), (ctrl('a'), "Ctrl+K Ctrl+A")] {
        assert_eq!(send(&mut tree, press), EventResult::Handled);
        assert_eq!(pending().as_deref(), Some(shown));
        assert_eq!(taken(&ran), [""; 0]);
    }
    assert_eq!(send(&mut tree, letter('s')), EventResult::Handled);
    assert_eq!(taken(&ran), ["save_all"]);
    assert_eq!(pending(), None);
    assert_eq!(
        send(&mut tree, letter('s')),
        EventResult::Ignored,
        "the sequence is over"
    );
}

#[test]
fn the_step_after_the_first_belongs_to_the_sequence_before_the_field_with_the_caret() {
    let ran = fresh();
    let (field, id, text) = field();
    let mut tree = page(vec![field], &[("save_all", "Ctrl+K S")], &ran);
    focus::request(id);
    send(&mut tree, ctrl('k'));
    send(&mut tree, letter('s'));
    assert_eq!(taken(&ran), ["save_all"]);
    send(&mut tree, letter('s').repeated());
    assert_eq!(
        (taken(&ran), text.get()),
        (vec![], String::new()),
        "S held on is still the sequence's"
    );
    send(&mut tree, letter('s'));
    assert_eq!(text.get(), "s", "pressed again it is typed");
}

#[test]
fn a_press_that_goes_on_from_nothing_ends_the_sequence_and_does_nothing_else() {
    let ran = fresh();
    let (field, id, text) = field();
    let mut tree = page(
        vec![field],
        &[("save_all", "Ctrl+K S"), ("reload", "F5")],
        &ran,
    );
    focus::request(id);
    for missed in [letter('x'), named(NamedKey::Escape), named(NamedKey::F5)] {
        send(&mut tree, ctrl('k'));
        assert_eq!(send(&mut tree, missed), EventResult::Handled);
        assert_eq!(pending(), None);
        assert_eq!((taken(&ran), text.get()), (vec![], String::new()));
    }
    assert!(focus::is_focused(id), "Escape only gave up the sequence");
    send(&mut tree, named(NamedKey::F5));
    assert_eq!(taken(&ran), ["reload"]);
}

#[test]
fn a_repeat_and_a_lock_key_neither_go_on_nor_end_a_sequence() {
    let ran = fresh();
    let mut tree = page(
        vec![],
        &[("save_all", "Ctrl+K S"), ("clear", "Ctrl+K Ctrl+K")],
        &ran,
    );
    send(&mut tree, ctrl('k'));
    assert_eq!(send(&mut tree, ctrl('k').repeated()), EventResult::Handled);
    send(&mut tree, named(NamedKey::CapsLock));
    assert_eq!(pending().as_deref(), Some("Ctrl+K"));
    send(&mut tree, ctrl('k'));
    assert_eq!(taken(&ran), ["clear"]);
}

#[test]
fn a_press_of_the_pointer_or_the_focus_leaving_ends_a_sequence() {
    let ran = fresh();
    let ((first, first_id), (second, second_id)) = (button(), button());
    let mut tree = page(vec![first, second], &[("save_all", "Ctrl+K S")], &ran);
    let press = Event::PointerPressed {
        x: 5.0,
        y: 5.0,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    };
    let blur = Event::FocusChanged { is_focused: false };
    let ways: [&dyn Fn(); 3] = [
        &|| {
            crate::dispatch_overlays(&press);
        },
        &|| {
            crate::dispatch_overlays(&blur);
        },
        &|| focus::request(second_id),
    ];
    for leave in ways {
        focus::request(first_id);
        send(&mut tree, ctrl('k'));
        assert!(pending().is_some());
        leave();
        assert_eq!(pending(), None);
        send(&mut tree, letter('s'));
        assert_eq!(taken(&ran), [""; 0]);
    }
}

#[test]
fn a_sequence_waits_a_second_for_each_step_unless_the_surface_says_otherwise() {
    let ran = fresh();
    let mut tree = page(vec![], &[("save_all", "Ctrl+K Ctrl+A S")], &ran);
    let nearly = Duration::from_millis(900);
    send(&mut tree, ctrl('k'));
    wait(nearly);
    send(&mut tree, ctrl('a'));
    wait(nearly);
    send(&mut tree, letter('s'));
    assert_eq!(taken(&ran), ["save_all"]);

    send(&mut tree, ctrl('k'));
    wait(Duration::from_secs(1));
    assert_eq!(pending(), None);

    set_sequence_timeout(None);
    send(&mut tree, ctrl('k'));
    wait(Duration::from_secs(600));
    assert_eq!(pending().as_deref(), Some("Ctrl+K"));
    set_sequence_timeout(Some(Duration::from_secs(5)));
    send(&mut tree, named(NamedKey::Escape));
    send(&mut tree, ctrl('k'));
    wait(Duration::from_secs(4));
    assert!(pending().is_some());
    wait(Duration::from_secs(1));
    assert_eq!(pending(), None);
}

#[test]
fn a_step_is_read_as_any_shortcut_is() {
    let ran = fresh();
    let mut tree = page(vec![], &[("save_all", "Ctrl+K S")], &ran);
    send(&mut tree, ctrl('л').with_position(KeyPosition::KeyK));
    send(&mut tree, letter('ы').with_position(KeyPosition::KeyS));
    assert_eq!(taken(&ran), ["save_all"]);
}

#[test]
fn nearest_the_focus_a_sequence_hides_a_farther_shortcut_on_its_first_step() {
    let ran = fresh();
    let (control, id) = button();
    let panel =
        boxed(vec![control]).commands(bound(CommandScope::Within, "near", "Ctrl+K S", &ran));
    let root = boxed(vec![box_item(panel)]).commands([
        bound(CommandScope::Surface, "far", "Ctrl+K", &ran),
        bound(CommandScope::Surface, "farther", "Ctrl+K T", &ran),
    ]);
    let mut tree = window(root);
    focus::request(id);
    send(&mut tree, ctrl('k'));
    send(&mut tree, letter('t'));
    assert_eq!(
        taken(&ran),
        ["farther"],
        "every table goes on from the same steps"
    );
    focus::clear();
    send(&mut tree, ctrl('k'));
    assert_eq!(taken(&ran), ["far"]);
}

#[test]
fn a_shortcut_that_begins_a_sequence_bound_beside_it_runs_at_once_and_is_said() {
    hearing_warnings(
        module_path!(),
        "a_shortcut_that_begins_a_sequence_bound_beside_it_runs_at_once_and_is_said",
        |warnings| {
            let ran = fresh();
            let mut tree = page(
                vec![],
                &[("save_all", "Ctrl+K S"), ("find", "Ctrl+K")],
                &ran,
            );
            let said = warnings.during(|| {
                for _ in 0..2 {
                    send(&mut tree, ctrl('k'));
                }
            });
            assert_eq!(taken(&ran), ["find", "find"]);
            assert_eq!(pending(), None);
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].contains("find") && said[0].contains("save_all"),
                "{said:?}"
            );
        },
    );
}

#[test]
fn between_two_steps_the_host_is_kept_from_what_goes_on_and_from_what_types() {
    let ran = fresh();
    let mut tree = page(
        vec![],
        &[("save_all", "Ctrl+K Ctrl+S"), ("reload", "F5")],
        &ran,
    );
    let first = keys_of("Ctrl+K") | keys_of("F5");
    assert_eq!(peek_command_keys(), first);
    send(&mut tree, ctrl('k'));
    let kept = peek_command_keys();
    assert!(kept.contains(keys_of("Ctrl+S") | keys_of("X") | keys_of("Space")));
    assert!(!kept.intersects(first));
    send(&mut tree, named(NamedKey::Escape));
    assert_eq!(peek_command_keys(), first);
}

#[test]
fn between_two_steps_escape_reaches_no_layer_that_it_would_close() {
    let ran = fresh();
    let mut tree = page(vec![], &[("save_all", "Ctrl+K S")], &ran);
    let closed = Rc::new(std::cell::Cell::new(false));
    let sink = Rc::clone(&closed);
    let _layer = crate::DismissRegistration::new(move |_: crate::CloseRequest| sink.set(true));
    send(&mut tree, ctrl('k'));
    send(&mut tree, named(NamedKey::Escape));
    assert!(!closed.get());
    send(&mut tree, named(NamedKey::Escape));
    assert!(closed.get());
}

#[test]
fn a_command_that_repeats_goes_on_while_the_last_step_is_held() {
    #[derive(Clone, PartialEq)]
    struct ZoomIn;

    impl DeclaredCommand for ZoomIn {
        fn name(&self) -> Cow<'static, str> {
            "zoom_in".into()
        }

        fn label(&self) -> String {
            "Zoom in".into()
        }

        fn keys(&self) -> Vec<KeySequence> {
            vec!["Ctrl+K =".parse().expect("a sequence")]
        }

        fn repeats(&self) -> bool {
            true
        }
    }

    let ran = fresh();
    let sink = Rc::clone(&ran);
    let mut tree = window(boxed(vec![]).commands(commands_from(
        CommandScope::Surface,
        || vec![ZoomIn],
        move |ZoomIn| sink.borrow_mut().push("zoom_in"),
    )));
    send(&mut tree, ctrl('k'));
    send(&mut tree, letter('='));
    for _ in 0..2 {
        send(&mut tree, letter('=').repeated());
    }
    assert_eq!(taken(&ran), ["zoom_in"; 3]);
}

#[test]
fn a_sequence_is_of_the_window_it_began_in() {
    let ran = fresh();
    let canvas = |name| {
        let ran = Rc::clone(&ran);
        SurfaceCanvas::new(Size::new(200.0, 200.0), move || {
            let table = bound(CommandScope::Surface, name, "Ctrl+K S", &ran);
            Ok(box_item(boxed(vec![]).commands(table)))
        })
        .unwrap()
    };
    let (one, other) = (canvas("one"), canvas("other"));
    one.dispatch(&Event::KeyPressed(ctrl('k')));
    other.dispatch(&Event::KeyPressed(letter('s')));
    assert_eq!(taken(&ran), [""; 0]);
    one.dispatch(&Event::KeyPressed(letter('s')));
    assert_eq!(taken(&ran), ["one"]);
}

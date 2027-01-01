use std::cell::RefCell;

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::{Key, KeyPosition, ModifiersState, NamedKey};
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, TextStyle};

use super::*;
use crate::focus::FocusId;
use crate::test_support::{
    Named, Ran, bound, boxed, button, ctrl, fresh, letter, named, send, taken, window,
};
use crate::{
    Accessible, CommandScope, EventResult, Input, LayoutItem, Lines, Modality, NestedCanvas,
    Overlay, PressAway, SurfaceCanvas, SurfaceFrame, box_item, commands_from, observe_keyboard,
    peek_held_keys,
};

thread_local! {
    static TOLD: RefCell<Vec<PressReport>> = const { RefCell::new(Vec::new()) };
}

/// [`fresh`], with every press told of from here on.
fn watched() -> Ran {
    let ran = fresh();
    TOLD.take();
    witness_presses(|| Rc::new(|press| TOLD.with_borrow_mut(|told| told.push(press))));
    ran
}

/// What was told since it was last asked for: what each press was read as, and what became of it.
fn told() -> Vec<(String, PressOutcome)> {
    let read = |press: PressReport| {
        let readings: Vec<String> = press.readings.iter().map(Chord::to_string).collect();
        (readings.join(" "), press.outcome)
    };
    TOLD.take().into_iter().map(read).collect()
}

/// The one press told of.
fn once() -> (String, PressOutcome) {
    let mut told = told();
    assert_eq!(told.len(), 1, "{told:?}");
    told.swap_remove(0)
}

fn read(keys: &str, outcome: PressOutcome) -> (String, PressOutcome) {
    (keys.to_owned(), outcome)
}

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

/// Sends `press` as the runner does, the keyboard's own state first.
fn press(tree: &mut crate::ComponentList, press: KeyPress) -> EventResult {
    observe_keyboard(&Event::KeyPressed(press.clone()));
    send(tree, press)
}

#[test]
fn a_press_that_runs_a_command_says_which_and_what_it_was_read_as() {
    let ran = watched();
    let root = boxed(vec![]).commands(bound(CommandScope::Surface, "save", "Ctrl+K", &ran));
    let at = root.layout_node();
    let mut tree = window(root);
    let cyrillic = ctrl('л').with_position(KeyPosition::KeyK);
    send(&mut tree, cyrillic);
    assert_eq!(taken(&ran), ["save"]);
    let save = CommandAt {
        name: "save".into(),
        at,
    };
    assert_eq!(once(), read("Mod+Л Mod+K", PressOutcome::Ran(save)));
}

#[test]
fn a_press_nobody_takes_says_so() {
    watched();
    let mut tree = window(boxed(vec![]));
    send(&mut tree, ctrl('k'));
    assert_eq!(once(), read("Mod+K", PressOutcome::Unbound));
}

#[test]
fn a_press_a_field_types_says_that_and_never_which_it_was() {
    let ran = watched();
    let (input, id, text) = field();
    let root = boxed(vec![input]).commands(bound(CommandScope::Surface, "find", "S", &ran));
    let mut tree = window(root);
    focus::request(id);
    press(&mut tree, letter('s'));
    assert_eq!(text.peek(), "s");
    assert!(taken(&ran).is_empty());
    assert_eq!(once(), read("", PressOutcome::Typed));
    let held = peek_held_keys();
    assert_eq!((held.keys, held.withheld), (Vec::new(), 1));
}

/// A code's last digit sends it, and the field with it.
#[test]
fn a_press_that_takes_its_own_field_away_is_still_told_as_typed() {
    watched();
    let (input, id, text) = field();
    let shown = signal(true);
    let layer = crate::child_host::fragment_branches(
        crate::child_host::Outgoing::PlayingTheirExits,
        move || (shown.get(), ()),
        {
            let input = RefCell::new(Some(input));
            move |_| {
                let input = input.borrow_mut().take();
                Ok(input.map(crate::ChildSlot::stat).into_iter().collect())
            }
        },
    );
    let root = crate::StyledContainer::from_slots(
        LayoutStyle::new().flex_column(),
        |_| renderer_core::RectStyle::default(),
        vec![layer],
    )
    .unwrap();
    let mut tree = window(root);
    reactive_core::effect(move || {
        if !text.get().is_empty() {
            focus::unregister(id);
            shown.set(false);
        }
    });
    focus::request(id);
    press(&mut tree, letter('7'));
    assert!(!focus::is_registered(id));
    assert_eq!(once(), read("", PressOutcome::Typed));
    assert_eq!(peek_held_keys().withheld, 1);
}

#[test]
fn a_key_typed_is_told_as_held_once_it_is_pressed_anew_outside_the_field() {
    watched();
    let (input, id, _) = field();
    let mut tree = window(boxed(vec![input]));
    focus::request(id);
    press(&mut tree, letter('s'));
    focus::clear();
    assert!(peek_held_keys().keys.is_empty(), "it is held since");
    observe_keyboard(&Event::KeyReleased {
        key: Key::Char('s'),
        modifiers: ModifiersState::default(),
    });
    press(&mut tree, letter('s'));
    assert_eq!(peek_held_keys().keys, [Key::Char('s')]);
}

#[test]
fn a_chord_a_field_leaves_is_told_as_any_other() {
    let ran = watched();
    let (input, id, _) = field();
    let root = boxed(vec![input]).commands(bound(CommandScope::Surface, "save", "Ctrl+S", &ran));
    let mut tree = window(root);
    focus::request(id);
    press(&mut tree, ctrl('s'));
    assert!(matches!(once(), (keys, PressOutcome::Ran(_)) if keys == "Mod+S"));
    assert_eq!(peek_held_keys().keys, [Key::Char('s')]);
    press(&mut tree, ctrl('a'));
    let textbox = PressOutcome::TakenByFocus(Role::TextInput);
    assert_eq!(once(), read("Mod+A", textbox));
}

#[test]
fn a_command_that_cannot_run_is_told_as_the_one_that_kept_the_press() {
    let ran = watched();
    let root = boxed(vec![])
        .commands(bound(CommandScope::Surface, "save", "Ctrl+S", &ran).enabled(|_| false));
    let mut tree = window(root);
    send(&mut tree, ctrl('s'));
    assert!(matches!(once().1, PressOutcome::CannotRun(save) if save.name == "save"));
}

/// The system repeats a key many times a second, which would leave no room for what came before.
#[test]
fn a_key_held_down_is_told_as_a_repeat_once() {
    let ran = watched();
    let root = boxed(vec![]).commands(bound(CommandScope::Surface, "save", "Ctrl+S", &ran));
    let mut tree = window(root);
    send(&mut tree, ctrl('s'));
    for _ in 0..3 {
        send(&mut tree, ctrl('s').repeated());
    }
    let told: Vec<_> = TOLD.take();
    assert!(
        matches!(
            told.as_slice(),
            [
                PressReport {
                    is_repeat: false,
                    outcome: PressOutcome::Ran(_),
                    ..
                },
                PressReport {
                    is_repeat: true,
                    outcome: PressOutcome::Repeated(_),
                    ..
                }
            ]
        ),
        "{told:?}"
    );
}

#[test]
fn a_command_behind_a_modal_is_named_as_what_the_modal_keeps_the_press_from() {
    let ran = watched();
    let (inside, _) = button();
    let layer = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modal,
        PressAway::Holds,
        move || Ok(vec![inside]),
    )
    .unwrap();
    let root =
        boxed(vec![box_item(layer)]).commands(bound(CommandScope::Surface, "save", "Ctrl+S", &ran));
    let mut tree = window(root);
    send(&mut tree, ctrl('s'));
    assert!(taken(&ran).is_empty());
    assert!(
        matches!(once().1, PressOutcome::KeptBack(save, CommandBarrier::Modal) if save.name == "save")
    );
    send(&mut tree, named(NamedKey::Escape));
    assert_eq!(once(), read("Esc", PressOutcome::ClosedLayer));
}

#[test]
fn a_command_on_a_shut_box_or_away_from_the_focus_says_which_of_the_two() {
    let ran = watched();
    let (control, id) = button();
    let shut =
        boxed(vec![])
            .disabled(|| true)
            .commands(bound(CommandScope::Surface, "shut", "F2", &ran));
    let panel = boxed(vec![control]).commands(bound(CommandScope::Within, "panel", "F3", &ran));
    let mut tree = window(boxed(vec![box_item(shut), box_item(panel)]));
    send(&mut tree, named(NamedKey::F2));
    assert!(
        matches!(once().1, PressOutcome::KeptBack(shut, CommandBarrier::Shut) if shut.name == "shut")
    );
    send(&mut tree, named(NamedKey::F3));
    assert!(
        matches!(once().1, PressOutcome::KeptBack(panel, CommandBarrier::Focus) if panel.name == "panel")
    );
    focus::request(id);
    send(&mut tree, named(NamedKey::F3));
    assert!(matches!(once().1, PressOutcome::Ran(_)));
}

#[test]
fn the_focused_control_is_named_for_a_key_it_keeps() {
    watched();
    let (control, id) = button();
    let mut tree = window(boxed(vec![control]));
    focus::request(id);
    send(&mut tree, named(NamedKey::Tab));
    assert_eq!(once(), read("Tab", PressOutcome::MovedFocus));
    let pressed = crate::StyledContainer::new(
        LayoutStyle::new().width(40.0).height(20.0),
        |_| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let id = pressed.focus_id().expect("a button holds focus");
    let mut tree = window(boxed(vec![box_item(pressed)]));
    focus::request(id);
    send(&mut tree, named(NamedKey::Enter));
    assert_eq!(
        once(),
        read("Enter", PressOutcome::TakenByFocus(Role::Button))
    );
}

#[test]
fn each_step_of_a_sequence_is_told_with_where_it_leads() {
    let ran = watched();
    let (input, id, _) = field();
    let root = boxed(vec![input]).commands(bound(CommandScope::Surface, "save", "Ctrl+K S", &ran));
    let mut tree = window(root);
    focus::request(id);
    let so_far = || PressOutcome::WentOn(KeySequence::parse("Ctrl+K").unwrap());
    send(&mut tree, ctrl('k'));
    send(&mut tree, ctrl('k').repeated());
    send(&mut tree, letter('s'));
    let outcomes: Vec<_> = told().into_iter().collect();
    assert_eq!(
        outcomes[..2],
        [
            read("Mod+K", so_far()),
            read("Mod+K", PressOutcome::RepeatedStep)
        ]
    );
    assert!(matches!(&outcomes[2], (keys, PressOutcome::Ran(_)) if keys == "S"));
    assert_eq!(taken(&ran), ["save"]);

    send(&mut tree, ctrl('k'));
    send(&mut tree, letter('x'));
    assert_eq!(
        told().pop(),
        Some(read("", PressOutcome::WentNowhere)),
        "a letter meant for the field is not told of though the sequence took it"
    );
}

#[test]
fn a_surface_drawn_inside_another_is_told_of_apart() {
    let ran = watched();
    let canvas = SurfaceCanvas::new(Size::new(100.0, 100.0), || {
        Ok(box_item(boxed(vec![]).commands(bound(
            CommandScope::Surface,
            "inner",
            "Ctrl+K",
            &ran,
        ))))
    })
    .unwrap();
    let left_out = SurfaceCanvas::new(Size::new(100.0, 100.0), || {
        leave_keys_untold();
        Ok(box_item(boxed(vec![]).commands(bound(
            CommandScope::Surface,
            "tool",
            "Ctrl+K",
            &ran,
        ))))
    })
    .unwrap();
    for canvas in [&canvas, &left_out] {
        canvas.dispatch(&Event::KeyPressed(ctrl('k')));
    }
    assert_eq!(taken(&ran), ["inner", "tool"]);
    assert!(matches!(once().1, PressOutcome::Ran(inner) if inner.name == "inner"));
    assert!(peek_live_keys().commands.is_empty());
    let inside = canvas.with_entered(peek_live_keys);
    assert_eq!(inside.commands[0].command.name, "inner");
}

#[test]
fn the_live_commands_are_listed_in_the_order_a_press_asks_them() {
    let ran = watched();
    let (control, id) = button();
    let inner = boxed(vec![control])
        .commands(bound(CommandScope::Within, "inner", "Ctrl+I", &ran).enabled(|_| false));
    let other = boxed(vec![]).commands(bound(CommandScope::Surface, "other", "Ctrl+O", &ran));
    let away = boxed(vec![]).commands(bound(CommandScope::Within, "away", "Ctrl+A", &ran));
    let root = boxed(vec![box_item(other), box_item(inner), box_item(away)])
        .a11y_label(|| "Editor")
        .commands(bound(CommandScope::Surface, "root", "Ctrl+R", &ran));
    let at = root.layout_node();
    let _tree = window(root);
    let listed = || -> Vec<(String, bool)> {
        let live = peek_live_keys();
        assert_eq!(live.conflicts, []);
        let commands = live.commands.iter();
        commands
            .map(|command| (command.label.clone(), command.is_enabled))
            .collect()
    };
    let entry = |name: &str, is_enabled| (name.to_owned(), is_enabled);
    assert_eq!(listed(), [entry("root", true), entry("other", true)]);
    focus::request(id);
    assert_eq!(
        listed(),
        [
            entry("inner", false),
            entry("root", true),
            entry("other", true)
        ]
    );
    assert_eq!(peek_box(at).label.as_deref(), Some("Editor"));
    for command in peek_live_keys().commands {
        command.found.run();
    }
    assert_eq!(taken(&ran), ["root", "other"], "one disabled does not run");
}

#[test]
fn two_commands_of_one_place_are_in_conflict_on_the_same_keys_and_on_a_sequence_they_begin() {
    watched();
    let named = |name, keys| Named { name, keys };
    let list = move || {
        vec![
            named("sequence", "Ctrl+K S"),
            named("first", "Ctrl+K"),
            named("second", "Ctrl+K"),
            named("apart", "Ctrl+J"),
        ]
    };
    let root = boxed(vec![]).commands(commands_from(CommandScope::Surface, list, |_| {}));
    let _tree = window(root);
    let conflicts = peek_live_keys().conflicts;
    let told: Vec<_> = conflicts
        .iter()
        .map(|conflict| {
            let KeyConflict {
                runs,
                instead_of,
                lost,
                ..
            } = conflict;
            (&*runs.name, &*instead_of.name, lost.to_string())
        })
        .collect();
    let keys = |text: &str| KeySequence::parse(text).unwrap().to_string();
    assert_eq!(
        told,
        [
            ("first", "sequence", keys("Ctrl+K S")),
            ("first", "second", keys("Ctrl+K")),
            ("second", "sequence", keys("Ctrl+K S")),
        ]
    );
}

/// The surface around hears the key as well, and knows nothing of the field that took it.
#[test]
fn what_is_typed_in_a_surface_inside_another_is_kept_from_the_one_around_it_too() {
    watched();
    let typed = Rc::new(Cell::new(None));
    let canvas = {
        let typed = Rc::clone(&typed);
        let build = move || {
            let (input, id, _) = field();
            typed.set(Some(id));
            Ok(input)
        };
        Rc::new(NestedCanvas::new(Size::new(100.0, 100.0), build).unwrap())
    };
    let style = LayoutStyle::new().width(100.0).height(100.0);
    let frame = SurfaceFrame::filling(Rc::clone(&canvas), style).unwrap();
    let mut tree = window(boxed(vec![box_item(frame)]));
    canvas.with_entered(|| focus::request(typed.get().expect("the build ran")));
    press(&mut tree, letter('s'));
    let told = told();
    assert_eq!(told.len(), 2, "each surface tells of it");
    assert!(
        told.iter().all(|(readings, _)| readings.is_empty()),
        "{told:?}"
    );
    assert_eq!(told[0].1, PressOutcome::Typed);
}

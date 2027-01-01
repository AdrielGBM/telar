use std::cell::RefCell;
use std::rc::Rc;

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::{
    ChordModifiers, Delivery, Event, Key, KeyPosition, KeyboardConvention, ModifiersState,
    NamedKey, PointerButton, PointerSource,
};
use reactive_core::signal;
use renderer_core::{Color, RectStyle, TextStyle};

use super::*;
use crate::child_host::{Outgoing, fragment_branches};
use crate::context::set_display;
use crate::focus::{FocusId, FocusKind, Keyboard, Role};
use crate::test_support::{
    Named, Ran, bound, boxed, button, ctrl, fresh, hearing_warnings, keys_of, letter, named, send,
    taken, window,
};
use crate::{
    ComponentList, EventResult, Input, LayoutItem, LayoutScrollArea, Lines, Modality, Overlay,
    PressAway, StyledContainer, SurfaceCanvas, box_item,
};

/// Every command `press` would run, the one it runs first: each is taken away once it ran, until none answers.
fn asked_in_turn(
    tree: &mut ComponentList,
    press: KeyPress,
    gone: &Rc<RefCell<Vec<&'static str>>>,
    ran: &Ran,
) -> Vec<&'static str> {
    let mut order = Vec::new();
    while send(tree, press.clone()) == EventResult::Handled {
        let first = taken(ran);
        gone.borrow_mut().extend(&first);
        order.extend(first);
    }
    order
}

/// [`bound`] on Ctrl+K, but for a command `gone` names.
fn unless_gone(
    scope: CommandScope,
    name: &'static str,
    gone: &Rc<RefCell<Vec<&'static str>>>,
    ran: &Ran,
) -> CommandBinding<Named> {
    let (gone, ran) = (Rc::clone(gone), Rc::clone(ran));
    commands_from(
        scope,
        move || match gone.borrow().contains(&name) {
            true => Vec::new(),
            false => vec![Named {
                name,
                keys: "Ctrl+K",
            }],
        },
        move |command: Named| ran.borrow_mut().push(command.name),
    )
}

#[test]
fn a_focused_button_in_a_panel_runs_the_panel_s_command_and_not_the_one_around_it() {
    let ran = fresh();
    let (control, id) = button();
    let panel =
        boxed(vec![control]).commands(bound(CommandScope::Surface, "panel", "Ctrl+K", &ran));
    let root =
        boxed(vec![box_item(panel)]).commands(bound(CommandScope::Surface, "root", "Ctrl+K", &ran));
    let mut tree = window(root);
    focus::request(id);
    assert_eq!(send(&mut tree, ctrl('k')), EventResult::Handled);
    assert_eq!(taken(&ran), ["panel"]);
}

#[test]
fn a_key_asks_the_tables_from_the_focus_up_and_then_the_others_as_the_page_reads() {
    let ran = fresh();
    let gone = Rc::default();
    let on = |scope, name| unless_gone(scope, name, &gone, &ran);
    let (first_control, _) = button();
    let (focused, id) = button();
    let inner = boxed(vec![focused]).commands(on(CommandScope::Within, "inner"));
    let middle = boxed(vec![box_item(inner)]).commands(on(CommandScope::Surface, "middle"));
    // Built after the middle one and drawn before it, so only the page's order can tell which comes first.
    let last = boxed(vec![]).commands(on(CommandScope::Surface, "last"));
    let first = boxed(vec![first_control]).commands(on(CommandScope::Surface, "first"));
    let elsewhere = boxed(vec![]).commands(on(CommandScope::Within, "elsewhere"));
    let root = boxed(vec![
        box_item(first),
        box_item(middle),
        box_item(elsewhere),
        box_item(last),
    ])
    .commands(on(CommandScope::Surface, "root"));
    let mut tree = window(root);
    focus::request(id);
    assert_eq!(
        asked_in_turn(&mut tree, ctrl('k'), &gone, &ran),
        ["inner", "middle", "root", "first", "last"]
    );

    gone.borrow_mut().clear();
    focus::clear();
    assert_eq!(
        asked_in_turn(&mut tree, ctrl('k'), &gone, &ran),
        ["root", "first", "middle", "last"],
        "with no focus, the tables that answer anywhere, as the page reads"
    );
}

#[test]
fn an_overlay_is_inside_the_box_it_is_owned_by() {
    let ran = fresh();
    let (page_control, on_page) = button();
    let (inside, in_layer) = button();
    let panel = boxed(vec![]);
    let owner = panel.layout_node();
    let panel = panel.commands(bound(CommandScope::Within, "panel", "Ctrl+K", &ran));
    let layer = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modeless,
        PressAway::Holds,
        move || Ok(vec![inside]),
    )
    .unwrap()
    .owned_by(owner);
    let root = boxed(vec![page_control, box_item(panel), box_item(layer)]).commands(bound(
        CommandScope::Surface,
        "page",
        "Ctrl+K",
        &ran,
    ));
    let mut tree = window(root);
    focus::request(in_layer);
    send(&mut tree, ctrl('k'));
    assert_eq!(taken(&ran), ["panel"]);
    focus::request(on_page);
    send(&mut tree, ctrl('k'));
    assert_eq!(taken(&ran), ["page"], "outside it, the panel's is not live");
}

#[test]
fn a_table_within_a_box_answers_and_keeps_its_keys_only_while_the_focus_is_inside() {
    let ran = fresh();
    let (outside, out) = button();
    let (inside, within) = button();
    let panel = boxed(vec![inside]).commands(bound(CommandScope::Within, "panel", "F2", &ran));
    let mut tree = window(boxed(vec![outside, box_item(panel)]));
    for (held, answered) in [(Some(out), false), (Some(within), true), (None, false)] {
        match held {
            Some(id) => focus::request(id),
            None => focus::clear(),
        }
        assert_eq!(peek_command_keys().contains(keys_of("F2")), answered);
        send(&mut tree, named(NamedKey::F2));
        assert_eq!(taken(&ran).len(), usize::from(answered), "{held:?}");
    }
}

/// A modal covers the page's commands with the page, and gives their keys back to the host.
#[test]
fn under_a_modal_only_the_commands_bound_inside_it_are_live() {
    let ran = fresh();
    let (page_control, on_page) = button();
    let open = signal(true);
    let layer = {
        let ran = Rc::clone(&ran);
        fragment_branches(
            Outgoing::PlayingTheirExits,
            move || (open.get(), open.get()),
            move |open| {
                if !open.peek() {
                    return Ok(Vec::new());
                }
                let (control, _) = button();
                let dialog = boxed(vec![control]).commands(bound(
                    CommandScope::Surface,
                    "dialog",
                    "Ctrl+D",
                    &ran,
                ));
                let overlay = Overlay::new(LayoutStyle::new(), move || Ok(vec![box_item(dialog)]))?;
                Ok(vec![crate::ChildSlot::stat(box_item(overlay))])
            },
        )
    };
    let root = StyledContainer::from_slots(
        LayoutStyle::new().flex_column(),
        |_| RectStyle::default(),
        vec![crate::ChildSlot::stat(page_control), layer],
    )
    .unwrap()
    .commands(bound(CommandScope::Surface, "page", "Ctrl+K", &ran));
    let mut tree = window(root);
    focus::focus_next();
    let inside = focus::current().is_some_and(|id| id != on_page);
    let handled = send(&mut tree, ctrl('k')) == EventResult::Handled;
    assert_eq!(
        (
            inside,
            !taken(&ran).is_empty() || handled,
            peek_command_keys().intersects(keys_of("Ctrl+K"))
        ),
        (true, false, false)
    );
    assert_eq!(peek_command_keys(), keys_of("Ctrl+D"));
    send(&mut tree, ctrl('d'));
    assert_eq!(taken(&ran), ["dialog"]);

    open.set(false);
    crate::relayout_if_dirty();
    send(&mut tree, ctrl('k'));
    assert_eq!(
        taken(&ran),
        ["page"],
        "the modal gone, the page answers again"
    );
}

#[test]
fn a_command_that_cannot_run_keeps_its_keys_and_lets_nothing_else_have_them() {
    let ran = fresh();
    let can_save = signal(false);
    let (control, id) = button();
    let panel = boxed(vec![control]).commands(
        bound(CommandScope::Surface, "save", "Ctrl+S", &ran).enabled(move |_| can_save.get()),
    );
    let root = boxed(vec![box_item(panel)]).commands(bound(
        CommandScope::Surface,
        "around",
        "Ctrl+S",
        &ran,
    ));
    let mut tree = window(root);
    focus::request(id);
    assert_eq!(send(&mut tree, ctrl('s')), EventResult::Handled);
    assert!(taken(&ran).is_empty());
    assert!(peek_command_keys().contains(keys_of("Ctrl+S")));
    can_save.set(true);
    send(&mut tree, ctrl('s'));
    assert_eq!(taken(&ran), ["save"]);
}

/// A key carries no position to miss an unseen box with, so its table has to be asked whether anyone can reach it.
#[test]
fn a_table_nobody_can_reach_answers_nothing_and_keeps_no_key() {
    let ran = fresh();
    let off = signal(false);
    let hidden = boxed(vec![]).commands(bound(CommandScope::Surface, "hidden", "F2", &ran));
    let hidden_node = hidden.layout_node();
    let within = boxed(vec![]).commands(bound(CommandScope::Surface, "inert", "F3", &ran));
    let inert = boxed(vec![box_item(within)]).inert(move || off.get());
    let disabled = boxed(vec![]).disabled(move || off.get()).commands(bound(
        CommandScope::Surface,
        "disabled",
        "F4",
        &ran,
    ));
    let mut scrolled_node = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().width(50.0).height(50.0), |_| {
        let table = boxed(vec![]).commands(bound(CommandScope::Surface, "scrolled", "F5", &ran));
        scrolled_node = Some(table.layout_node());
        Ok(box_item(table))
    })
    .unwrap();
    let pane = boxed(vec![box_item(scroll)]);
    let pane_node = pane.layout_node();
    let mut tree = window(boxed(vec![
        box_item(hidden),
        box_item(inert),
        box_item(disabled),
        box_item(pane),
    ]));
    let press_all = |tree: &mut ComponentList| {
        for key in [NamedKey::F2, NamedKey::F3, NamedKey::F4, NamedKey::F5] {
            send(tree, named(key));
        }
        taken(&ran)
    };
    assert_eq!(
        press_all(&mut tree),
        ["hidden", "inert", "disabled", "scrolled"]
    );

    off.set(true);
    set_display(hidden_node, false);
    set_display(pane_node, false);
    crate::relayout_if_dirty();
    assert!(press_all(&mut tree).is_empty());
    assert_eq!(peek_command_keys(), ConsumedKeys::EMPTY);

    off.set(false);
    set_display(hidden_node, true);
    set_display(pane_node, true);
    crate::relayout_if_dirty();
    assert_eq!(
        press_all(&mut tree).len(),
        4,
        "and answers again once it can be"
    );
}

#[test]
fn a_table_goes_with_its_box() {
    let ran = fresh();
    let table = boxed(vec![]).commands(bound(CommandScope::Surface, "gone", "F2", &ran));
    assert_eq!(peek_command_keys(), keys_of("F2"));
    drop(table);
    assert_eq!(peek_command_keys(), ConsumedKeys::EMPTY);
}

#[test]
fn a_box_takes_several_tables_and_a_later_call_replaces_them() {
    let ran = fresh();
    let on = |name, keys| bound(CommandScope::Surface, name, keys, &ran);
    let content = boxed(vec![]).commands(on("replaced", "F2")).commands([
        CommandTable::from(on("files", "F3")),
        CommandTable::from(on("edits", "F4")),
    ]);
    let mut tree = window(content);
    for key in [NamedKey::F2, NamedKey::F3, NamedKey::F4] {
        send(&mut tree, named(key));
    }
    assert_eq!(taken(&ran), ["files", "edits"]);
}

#[test]
fn each_window_answers_with_its_own_commands() {
    let ran = fresh();
    let canvas = |name| {
        let ran = Rc::clone(&ran);
        SurfaceCanvas::new(Size::new(200.0, 200.0), move || {
            Ok(box_item(boxed(vec![]).commands(bound(
                CommandScope::Surface,
                name,
                "Ctrl+K",
                &ran,
            ))))
        })
        .unwrap()
    };
    let (one, other) = (canvas("one"), canvas("other"));
    one.dispatch(&Event::KeyPressed(ctrl('k')));
    assert_eq!(taken(&ran), ["one"]);
    other.dispatch(&Event::KeyPressed(ctrl('k')));
    assert_eq!(taken(&ran), ["other"]);
    assert_eq!(peek_command_keys(), ConsumedKeys::EMPTY);
}

/// A handler that left Tab unanswered would run its command and move the focus as well.
#[test]
fn a_key_that_ran_a_command_does_nothing_else() {
    let ran = fresh();
    let (control, _) = button();
    let root = boxed(vec![control]).commands(bound(CommandScope::Surface, "indent", "Tab", &ran));
    let mut tree = window(root);
    send(&mut tree, named(NamedKey::Tab));
    assert_eq!(taken(&ran), ["indent"]);
    assert_eq!(focus::current(), None);
}

/// A command shares letters with what a person types: `3` picks a mode until a field has the caret, and Ctrl+S saves and Ctrl+Enter sends either way because no field wants them.
#[test]
fn a_field_with_the_caret_types_what_it_can_and_leaves_the_rest_to_the_commands() {
    let ran = fresh();
    let on = |name, keys| CommandTable::from(bound(CommandScope::Surface, name, keys, &ran));
    let text = signal(String::new());
    let field = Input::new(
        text,
        Lines::One,
        LayoutStyle::new().width(100.0).height(20.0),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap();
    let id = field.focus_id();
    let root = boxed(vec![box_item(field)]).commands([
        on("mode", "3"),
        on("save", "Ctrl+S"),
        on("send", "Ctrl+Enter"),
        on("reload", "F5"),
    ]);
    let mut tree = window(root);
    let presses = [
        letter('3'),
        ctrl('s'),
        named(NamedKey::Enter).with_modifiers(ctrl('s').modifiers),
        named(NamedKey::F5),
    ];
    let press_all = |tree: &mut ComponentList| {
        for press in &presses {
            send(tree, press.clone());
        }
        taken(&ran)
    };
    assert_eq!(press_all(&mut tree), ["mode", "save", "send", "reload"]);
    focus::request(id);
    assert_eq!(press_all(&mut tree), ["save", "send", "reload"]);
    assert_eq!(text.get(), "3");
    focus::clear();
    assert_eq!(press_all(&mut tree), ["mode", "save", "send", "reload"]);
}

#[test]
fn a_focused_field_keeps_what_it_types_from_every_table_but_not_their_commands() {
    let ran = fresh();
    let on = |name, keys| CommandTable::from(bound(CommandScope::Surface, name, keys, &ran));
    let _table = boxed(vec![]).commands([
        on("save", "Cmd+S"),
        on("back", "Alt+←"),
        on("find", "/"),
        on("view", "Alt+1"),
    ]);
    let field = focus::next_id();
    focus::register_as(field, FocusKind::TextEntry);
    focus::request(field);
    let (save, walk) = (keys_of("Cmd+S"), keys_of("Alt+←"));
    for (convention, left) in [
        (KeyboardConvention::Pc, save | walk),
        (KeyboardConvention::Mac, save),
    ] {
        platform_core::set_keyboard_convention(convention);
        assert_eq!(
            peek_command_keys(),
            left,
            "under {convention:?} a slash is typed, Alt with a digit composes a character and a command is no edit; an Alt arrow is one only on a Mac, where it moves by a word"
        );
    }
    platform_core::set_keyboard_convention(KeyboardConvention::Pc);
    focus::unregister(field);
    assert_eq!(
        peek_command_keys(),
        save | walk | keys_of("/") | keys_of("Alt+1")
    );
}

#[test]
fn what_a_field_takes_is_exactly_what_it_edits() {
    for (convention, key) in [KeyboardConvention::Mac, KeyboardConvention::Pc]
        .into_iter()
        .flat_map(|convention| platform_core::member_keys().map(move |key| (convention, key)))
    {
        for held in 0..16u8 {
            let modifiers = ModifiersState {
                is_shift: held & 1 != 0,
                is_ctrl: held & 2 != 0,
                is_alt: held & 4 != 0,
                is_meta: held & 8 != 0,
            };
            assert_eq!(
                platform_core::consumes(
                    focus::text_edits(convention),
                    &platform_core::KeyPress::typed(key.clone()).with_modifiers(modifiers),
                    convention
                ),
                focus::edits_text(&key, modifiers, convention),
                "{key:?} with {modifiers:?} under {convention:?}"
            );
        }
    }
}

/// `Num7` turns a view and `7` picks a tool: each is one key until a field has the caret, which types with both.
#[test]
fn a_command_on_a_key_of_the_keypad_runs_on_that_key_alone_and_never_while_it_types() {
    let ran = fresh();
    let on = |name, keys| CommandTable::from(bound(CommandScope::Surface, name, keys, &ran));
    let text = signal(String::new());
    let field = Input::new(
        text,
        Lines::One,
        LayoutStyle::new().width(100.0).height(20.0),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap();
    let id = field.focus_id();
    let root = boxed(vec![box_item(field)]).commands([
        on("tool", "7"),
        on("view", "Num7"),
        on("start", "Home"),
    ]);
    let mut tree = window(root);
    let mut press_all = || {
        for press in [
            letter('7').with_position(KeyPosition::Digit7),
            letter('7').with_position(KeyPosition::Numpad7),
            named(NamedKey::Home).with_position(KeyPosition::Numpad7),
        ] {
            send(&mut tree, press);
        }
        taken(&ran)
    };
    assert_eq!(press_all(), ["tool", "view", "start"]);
    focus::request(id);
    assert!(press_all().is_empty());
    assert_eq!(text.get(), "77");
    focus::clear();
}

struct Inside(ConsumedKeys);

impl Keyboard for Inside {
    fn text_entry_focused(&self) -> Option<bool> {
        Some(false)
    }

    fn consumed_keys(&self) -> Option<ConsumedKeys> {
        Some(ConsumedKeys::EMPTY)
    }

    fn command_keys(&self) -> Option<ConsumedKeys> {
        Some(self.0)
    }
}

#[test]
fn a_surface_behind_a_focused_stop_adds_the_keys_of_its_own_commands() {
    let ran = fresh();
    let _outer = boxed(vec![]).commands(bound(CommandScope::Surface, "outer", "Alt+←", &ran));
    let stop = focus::next_id();
    focus::register_as(stop, FocusKind::Widget);
    let inner = keys_of("Shift+F10");
    focus::delegate_keyboard(stop, Rc::new(Inside(inner)));
    assert_eq!(peek_command_keys(), keys_of("Alt+←"));
    focus::request(stop);
    assert_eq!(peek_command_keys(), keys_of("Alt+←") | inner);
    let elsewhere = focus::next_id();
    focus::register_as(elsewhere, FocusKind::Widget);
    focus::request(elsewhere);
    assert_eq!(
        peek_command_keys(),
        keys_of("Alt+←"),
        "the surface's commands hear keys only while its stop holds the keyboard"
    );
}

#[test]
fn a_named_key_held_with_alt_is_no_edit_but_space_is() {
    let edits = focus::text_edits(KeyboardConvention::Pc);
    assert!(!edits.intersects(alt(ConsumedKeys::ARROWS | ConsumedKeys::EDGES)));
    assert!(edits.contains(alt(ConsumedKeys::SPACE)));
    assert!(edits.contains(ConsumedKeys::ARROWS | ConsumedKeys::character('a')));
    assert!(!edits.intersects(ConsumedKeys::PAGING | ConsumedKeys::function_key(5)));
}

fn alt(keys: ConsumedKeys) -> ConsumedKeys {
    keys.chord(ChordModifiers::ALT)
}

/// `press` as the keyboard first reports it, or again while the key is held.
fn reported(press: KeyPress, is_repeat: bool) -> KeyPress {
    match is_repeat {
        true => press.repeated(),
        false => press,
    }
}

#[test]
fn a_held_key_runs_a_command_once_and_one_that_repeats_at_every_report() {
    #[derive(Clone, PartialEq)]
    struct Held {
        name: &'static str,
        key: &'static str,
        repeats: bool,
    }

    impl DeclaredCommand for Held {
        fn name(&self) -> Cow<'static, str> {
            self.name.into()
        }

        fn label(&self) -> String {
            self.name.to_string()
        }

        fn keys(&self) -> Vec<KeySequence> {
            vec![KeySequence::parse(self.key).expect("a key")]
        }

        fn repeats(&self) -> bool {
            self.repeats
        }
    }

    let ran = fresh();
    let sink = Rc::clone(&ran);
    let mut tree = window(boxed(vec![]).commands(commands_from(
        CommandScope::Surface,
        || {
            vec![
                Held {
                    name: "save",
                    key: "F2",
                    repeats: false,
                },
                Held {
                    name: "zoom",
                    key: "F3",
                    repeats: true,
                },
            ]
        },
        move |held| sink.borrow_mut().push(held.name),
    )));
    let mut hold = |key: NamedKey| {
        for is_repeat in [false, true, true] {
            let press = reported(named(key.clone()), is_repeat);
            assert_eq!(
                send(&mut tree, press),
                EventResult::Handled,
                "a repeat it does not run on is still its own"
            );
        }
        taken(&ran)
    };
    assert_eq!(hold(NamedKey::F2), ["save"]);
    assert_eq!(hold(NamedKey::F3), ["zoom", "zoom", "zoom"]);
}

#[test]
fn a_focused_control_hears_every_report_of_a_held_key() {
    let _ran = fresh();
    let heard = Rc::new(RefCell::new(0));
    let sink = Rc::clone(&heard);
    let slider = StyledContainer::new(
        LayoutStyle::new().width(40.0).height(20.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Slider)
    .on_key(move |_: &Key| {
        *sink.borrow_mut() += 1;
        true
    });
    let id = slider.focus_id().expect("a slider holds focus");
    let mut tree = window(boxed(vec![box_item(slider)]));
    focus::request(id);
    for is_repeat in [false, true, true] {
        send(&mut tree, reported(named(NamedKey::ArrowRight), is_repeat));
    }
    assert_eq!(*heard.borrow(), 3);
}

/// The key that prints `ы` where a US keyboard has S stands for both, and what it prints comes first however far the command is.
#[test]
fn a_command_on_what_the_key_prints_runs_before_a_nearer_one_on_what_it_stands_for() {
    let ran = fresh();
    let (control, id) = button();
    let panel = boxed(vec![control]).commands(bound(CommandScope::Surface, "near", "Ctrl+S", &ran));
    let root =
        boxed(vec![box_item(panel)]).commands(bound(CommandScope::Surface, "far", "Ctrl+ы", &ran));
    let mut tree = window(root);
    focus::request(id);
    send(&mut tree, ctrl('ы').with_position(Some(KeyPosition::KeyS)));
    assert_eq!(taken(&ran), ["far"]);
}

#[test]
fn two_commands_live_in_one_place_on_one_key_are_said_once_and_a_nearer_one_hiding_another_never_is()
 {
    hearing_warnings(
        module_path!(),
        "two_commands_live_in_one_place_on_one_key_are_said_once_and_a_nearer_one_hiding_another_never_is",
        |warnings| {
            let ran = fresh();
            let on = |name, keys| bound(CommandScope::Surface, name, keys, &ran);
            let first = boxed(vec![]).commands([
                CommandTable::from(on("files.open", "Ctrl+O")),
                CommandTable::from(on("files.close", "Ctrl+W")),
            ]);
            let second = boxed(vec![]).commands(on("view.outline", "Ctrl+O"));
            let (control, id) = button();
            let panel = boxed(vec![control]).commands(on("panel.close", "Ctrl+W"));
            let mut tree = window(boxed(vec![
                box_item(first),
                box_item(second),
                box_item(panel),
            ]));
            let said = warnings.during(|| {
                focus::request(id);
                send(&mut tree, ctrl('w'));
                assert_eq!(taken(&ran), ["panel.close"]);
                for _ in 0..2 {
                    send(&mut tree, ctrl('o'));
                }
            });
            assert_eq!(taken(&ran), ["files.open", "files.open"]);
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].contains("files.open") && said[0].contains("view.outline"),
                "{said:?}"
            );
        },
    );
}

const COPY: Named = Named {
    name: "copy",
    keys: "Ctrl+C",
};

/// [`COPY`], telling `ran` that `place` did it, while `can` says it may.
fn copying(
    scope: CommandScope,
    place: &'static str,
    can: RwSignal<bool>,
    ran: &Ran,
) -> CommandBinding<Named> {
    let ran = Rc::clone(ran);
    commands_from(scope, || vec![COPY], move |_| ran.borrow_mut().push(place))
        .enabled(move |_| can.get())
}

/// A button that copies, and the id it holds focus by.
fn copy_button() -> (Box<dyn LayoutItem>, FocusId) {
    let button = StyledContainer::new(
        LayoutStyle::new().width(40.0).height(20.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .command(COPY);
    let id = button.focus_id().expect("a button holds focus");
    (box_item(button), id)
}

fn heard(id: FocusId) -> focus::Exposed {
    focus::exposed()
        .into_iter()
        .find(|control| control.id == id)
        .expect("the control is on the surface")
}

fn click(tree: &mut ComponentList, id: FocusId) {
    let at = crate::use_absolute_rect(heard(id).node).expect("the control is laid out");
    let (x, y) = (at.x as f64 + 1.0, at.y as f64 + 1.0);
    let (button, source) = (PointerButton::Primary, PointerSource::Mouse);
    tree.on_event(&Event::PointerPressed {
        x,
        y,
        button,
        source: source.clone(),
        count: None,
    });
    tree.on_event(&Event::PointerReleased {
        x,
        y,
        button,
        source,
        delivery: Delivery::Direct,
    });
}

#[test]
fn a_control_runs_the_command_a_box_binds_and_is_disabled_while_it_cannot() {
    let ran = fresh();
    let can_copy = signal(true);
    let (control, id) = copy_button();
    let root = boxed(vec![control]).commands(copying(CommandScope::Within, "page", can_copy, &ran));
    let mut tree = window(root);
    assert_eq!(
        (heard(id).enabled, heard(id).keyboard_shortcut.as_deref()),
        (true, Some("Control+C"))
    );
    click(&mut tree, id);
    assert_eq!(taken(&ran), ["page"]);
    can_copy.set(false);
    assert!(!heard(id).enabled);
    click(&mut tree, id);
    assert!(taken(&ran).is_empty());
}

#[test]
fn a_control_whose_command_nothing_binds_is_disabled_and_said_once() {
    hearing_warnings(
        module_path!(),
        "a_control_whose_command_nothing_binds_is_disabled_and_said_once",
        |warnings| {
            let ran = fresh();
            let (control, id) = copy_button();
            let bound = signal(false);
            let beside = {
                let ran = Rc::clone(&ran);
                fragment_branches(
                    Outgoing::PlayingTheirExits,
                    move || (bound.get(), bound.get()),
                    move |bound| {
                        let anywhere = CommandScope::Surface;
                        let table = bound
                            .peek()
                            .then(|| copying(anywhere, "beside", signal(true), &ran));
                        Ok(vec![crate::ChildSlot::stat(box_item(
                            boxed(vec![]).commands(table),
                        ))])
                    },
                )
            };
            let root = StyledContainer::from_slots(
                LayoutStyle::new().flex_column(),
                |_| RectStyle::default(),
                vec![crate::ChildSlot::stat(control), beside],
            )
            .unwrap();
            let mut tree = window(root);
            let said = warnings.during(|| {
                report_unusable_commands();
                report_unusable_commands();
            });
            assert!(!heard(id).enabled);
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(said[0].contains("copy"), "{said:?}");

            bound.set(true);
            crate::relayout_if_dirty();
            assert!(heard(id).enabled);
            click(&mut tree, id);
            assert_eq!(taken(&ran), ["beside"]);
        },
    );
}

/// A bar over two panes acts on the one the keyboard was in, and a click on it leaves the keyboard there.
#[test]
fn a_control_in_a_bar_acts_on_what_held_the_keyboard_before_it() {
    let ran = fresh();
    let can = signal(true);
    let (copy, in_bar) = copy_button();
    let (left, in_left) = button();
    let (right, in_right) = button();
    let pane = |control, name| {
        box_item(boxed(vec![control]).commands(copying(CommandScope::Within, name, can, &ran)))
    };
    let (left, right) = (pane(left, "left"), pane(right, "right"));
    let mut tree = window(boxed(vec![copy, left, right]));
    assert!(!heard(in_bar).enabled, "no pane has the keyboard yet");

    for (control, place) in [(in_left, "left"), (in_right, "right")] {
        focus::request(control);
        click(&mut tree, in_bar);
        assert_eq!(taken(&ran), [place]);
        assert_eq!(focus::current(), Some(control), "{place}");
    }

    focus::request(in_bar);
    assert!(heard(in_bar).enabled);
    send(&mut tree, named(NamedKey::Enter));
    assert_eq!(taken(&ran), ["right"]);
    assert_eq!(
        focus::current(),
        Some(in_bar),
        "a key pressed on the bar leaves the keyboard on it"
    );
}

/// What stands around both the control and what had the keyboard is not nearer to the control than what is inside it.
#[test]
fn a_command_bound_nearer_what_had_the_keyboard_wins_over_the_page_s_and_loses_to_the_bar_s_own() {
    let ran = fresh();
    let can = signal(true);
    let on = |place| copying(CommandScope::Surface, place, can, &ran);
    let (page_copy, on_page) = copy_button();
    let (bar_copy, on_bar) = copy_button();
    let (field, in_field) = button();
    let bar = boxed(vec![bar_copy]).commands(on("bar"));
    let pane = boxed(vec![field]).commands(on("pane"));
    let root = boxed(vec![page_copy, box_item(bar), box_item(pane)]).commands(on("page"));
    let mut tree = window(root);
    click(&mut tree, on_page);
    assert_eq!(taken(&ran), ["page"], "nothing had the keyboard");
    focus::request(in_field);
    click(&mut tree, on_page);
    assert_eq!(taken(&ran), ["pane"]);
    click(&mut tree, on_bar);
    assert_eq!(taken(&ran), ["bar"]);
}

/// A dialog's button runs what the dialog binds, and the page's under it goes on naming what the page binds.
/// A layer hands the keyboard in as it is built, which may be before anything says what the layer is.
#[test]
fn a_bar_marked_once_the_keyboard_is_in_it_acts_on_what_had_it_before() {
    let ran = fresh();
    let can = signal(true);
    let (plain, on_field) = button();
    let field = boxed(vec![plain]).commands(copying(CommandScope::Within, "field", can, &ran));
    let (copy, on_bar) = copy_button();
    let (other, on_other) = button();
    let bar = boxed(vec![copy, other]);
    let node = bar.layout_node();
    let _tree = window(boxed(vec![box_item(field), box_item(bar)]));
    focus::request(on_field);
    focus::request(on_other);
    assert!(!heard(on_bar).enabled);
    focus::mark_aside(node, focus::Aside::Bar);
    assert!(heard(on_bar).enabled);
}

#[test]
fn a_control_in_a_modal_reaches_only_what_is_bound_inside_it() {
    let ran = fresh();
    let copies = |place| copying(CommandScope::Surface, place, signal(true), &ran);
    let enabled_in = |dialog: StyledContainer, copy: FocusId| {
        let dialog = Overlay::new(LayoutStyle::new(), move || Ok(vec![box_item(dialog)])).unwrap();
        let _tree = window(boxed(vec![box_item(dialog)]).commands(copies("page")));
        heard(copy).enabled
    };
    let (copy, id) = copy_button();
    assert!(!enabled_in(boxed(vec![copy]), id));
    let (copy, id) = copy_button();
    assert!(enabled_in(boxed(vec![copy]).commands(copies("dialog")), id));
}

#[test]
fn a_command_whose_every_key_the_host_keeps_is_said_once() {
    hearing_warnings(
        module_path!(),
        "a_command_whose_every_key_the_host_keeps_is_said_once",
        |warnings| {
            let ran = fresh();
            crate::set_surface_conventions(platform_core::SurfaceConventions {
                reserved_keys: keys_of("Ctrl+W") | keys_of("Ctrl+T"),
                ..crate::surface_conventions()
            });
            let on = |name, keys| bound(CommandScope::Surface, name, keys, &ran);
            let _table = boxed(vec![]).commands([
                on("tab.close", "Ctrl+W"),
                on("tab.reopen", "Ctrl+Shift+T"),
                on("tab.pin", "Ctrl+K Ctrl+T"),
                on("tab.find", "Ctrl+K"),
            ]);
            let said = warnings.during(|| {
                report_unusable_commands();
                report_unusable_commands();
            });
            assert_eq!(said.len(), 2, "{said:?}");
            assert!(
                said[0].contains("tab.close") && said[0].contains("Ctrl+W"),
                "{said:?}"
            );
            assert!(said[1].contains("tab.pin"), "{said:?}");
        },
    );
}

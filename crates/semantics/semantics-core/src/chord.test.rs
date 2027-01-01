use super::*;
use KeyboardConvention::{Mac, Pc};

fn chord(text: &str) -> Chord {
    Chord::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn held(ctrl: bool, alt: bool, shift: bool, meta: bool) -> ModifiersState {
    ModifiersState {
        is_shift: shift,
        is_ctrl: ctrl,
        is_alt: alt,
        is_meta: meta,
    }
}

fn press(key: Key, modifiers: ModifiersState) -> KeyPress {
    KeyPress::typed(key).with_modifiers(modifiers)
}

const NONE: ModifiersState = ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};

#[test]
fn a_portable_chord_reads_its_modifiers_and_its_key() {
    assert_eq!(
        chord("Mod+Shift+Z"),
        Chord::new(Key::Char('z')).with_primary().with_shift()
    );
    assert_eq!(chord("Ctrl+K"), Chord::new(Key::Char('k')).with_ctrl());
    assert_eq!(chord("cmd+option+p"), chord("Meta+Alt+P"));
    assert_eq!(
        chord("Alt+↑"),
        Chord::new(Key::Named(NamedKey::ArrowUp)).with_alt()
    );
    assert_eq!(chord("F5"), Chord::new(Key::Named(NamedKey::F5)));
    assert_eq!(chord("Shift+F12"), chord("shift+f12"));
    assert_eq!(chord(" Ctrl + K "), chord("Ctrl+K"));
}

#[test]
fn a_key_that_is_a_plus_is_written_last() {
    assert_eq!(chord("Ctrl++"), Chord::new(Key::Char('+')).with_ctrl());
    assert_eq!(chord("+"), Chord::new(Key::Char('+')));
    assert_eq!(chord("Alt+="), Chord::new(Key::Char('=')).with_alt());
}

#[test]
fn the_symbols_a_mac_shows_read_back_as_the_keys_they_stand_for() {
    assert_eq!(
        chord("⇧⌘Z"),
        Chord::new(Key::Char('z')).with_shift().with_meta()
    );
    assert_eq!(chord("⌃⌥Delete"), chord("Ctrl+Alt+Delete"));
    assert_eq!(chord("⌘+K"), chord("Cmd+K"));
    assert_eq!(chord("⌘⏎"), chord("Cmd+Enter"));
}

#[test]
fn text_that_names_no_chord_says_why() {
    assert_eq!(Chord::parse("  "), Err(ChordError::Empty));
    assert_eq!(Chord::parse("⌘"), Err(ChordError::NoKey("⌘".into())));
    assert_eq!(
        Chord::parse("Hyper+K"),
        Err(ChordError::UnknownModifier("Hyper".into()))
    );
    assert_eq!(
        Chord::parse("Ctrl+Kay"),
        Err(ChordError::UnknownKey("Kay".into()))
    );
    assert!("Mod+Z".parse::<Chord>().is_ok());
}

#[test]
fn every_named_key_reads_back_from_how_it_is_shown() {
    let named = [
        NamedKey::Enter,
        NamedKey::Backspace,
        NamedKey::Escape,
        NamedKey::Tab,
        NamedKey::Delete,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::PageUp,
        NamedKey::PageDown,
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::Space,
        NamedKey::Insert,
        NamedKey::CapsLock,
        NamedKey::ContextMenu,
    ]
    .into_iter()
    .chain(FUNCTION_KEYS);
    for key in named {
        let shortcut = Chord::new(Key::Named(key)).with_primary();
        for convention in [Mac, Pc] {
            let shown = shortcut.text(convention);
            assert_eq!(
                Chord::parse(&shown).map(|read| read.modifiers(convention)),
                Ok(shortcut.modifiers(convention)),
                "{shown}"
            );
            assert_eq!(
                Chord::parse(&shown).unwrap().key(),
                shortcut.key(),
                "{shown}"
            );
        }
    }
}

#[test]
fn every_key_of_the_keypad_reads_back_from_how_it_is_written() {
    for position in KeyPosition::ALL.iter().filter(|key| key.is_keypad()) {
        let name = position.keypad_name().expect("a name");
        let shortcut = chord(&format!("Mod+{name}"));
        assert_eq!(
            chord(&name.replace("Num", "Ctrl+Numpad")).key(),
            shortcut.key()
        );
        assert_eq!(shortcut.to_string(), format!("Mod+{name}"));
        for convention in [Mac, Pc] {
            let read = chord(&shortcut.text(convention));
            assert_eq!(read.pressed_on(), shortcut.pressed_on(), "{name}");
        }
        let typed = Chord::new(position.us_key()).with_primary();
        assert_ne!(shortcut, typed, "{name} is one key of those that type it");
        let [own, any] = [shortcut, typed].map(KeySequence::from);
        assert!(!own.begins(&any, Pc) && !any.begins(&own, Pc));
    }
    assert_eq!(chord("Num⏎"), chord("NumEnter"));
    assert_eq!(chord("NumEnter").text(Mac), "Num⏎");
    for unknown in ["Num", "NumLock", "Num77", "Numpad"] {
        assert!(Chord::parse(unknown).is_err(), "{unknown}");
    }
}

#[test]
fn a_mac_shows_symbols_in_its_own_order_and_a_pc_shows_words() {
    let redo = chord("Mod+Shift+Z");
    assert_eq!(redo.text(Mac), "⇧⌘Z");
    assert_eq!(redo.text(Pc), "Ctrl+Shift+Z");
    assert_eq!(redo.keys(Mac), ["⇧", "⌘", "Z"]);
    assert_eq!(redo.keys(Pc), ["Ctrl", "Shift", "Z"]);

    let every = chord("Shift+Cmd+Alt+Ctrl+K");
    assert_eq!(every.text(Mac), "⌃⌥⇧⌘K");
    assert_eq!(every.text(Pc), "Ctrl+Alt+Shift+Meta+K");

    assert_eq!(
        chord("Ctrl+K").text(Mac),
        "⌃K",
        "an explicit Ctrl stays Ctrl"
    );
    assert_eq!(chord("Alt+↑").text(Mac), "⌥↑");
    assert_eq!(chord("Alt+↑").text(Pc), "Alt+↑");
    assert_eq!(chord("Mod+Enter").text(Mac), "⌘⏎");
    assert_eq!(chord("Mod+Enter").text(Pc), "Ctrl+Enter");
    assert_eq!(chord("Ctrl++").text(Pc), "Ctrl++");
    assert_eq!(chord("Shift+F5").text(Mac), "⇧F5");
    assert_eq!(chord("?").text(Pc), "?");
}

#[test]
fn mod_matches_command_on_a_mac_and_ctrl_elsewhere() {
    let undo = chord("Mod+Z");
    let z = Key::Char('z');
    assert!(undo.matches(&press(z.clone(), held(false, false, false, true)), Mac));
    assert!(!undo.matches(&press(z.clone(), held(true, false, false, false)), Mac));
    assert!(undo.matches(&press(z.clone(), held(true, false, false, false)), Pc));
    assert!(!undo.matches(&press(z.clone(), held(false, false, false, true)), Pc));
    assert!(!undo.matches(&press(z.clone(), NONE), Pc));
}

#[test]
fn a_letter_matches_in_either_case_with_shift_exactly_as_written() {
    let redo = chord("Mod+Shift+Z");
    let undo = chord("Mod+Z");
    let shifted = held(true, false, true, false);
    assert!(redo.matches(&press(Key::Char('Z'), shifted), Pc));
    assert!(redo.matches(&press(Key::Char('z'), shifted), Pc));
    assert!(!undo.matches(&press(Key::Char('Z'), shifted), Pc));
    assert!(
        undo.matches(&press(Key::Char('Z'), held(true, false, false, false)), Pc),
        "Caps Lock"
    );
}

#[test]
fn a_symbol_matches_whatever_shift_it_took_to_type_it() {
    assert!(chord("?").matches(&press(Key::Char('?'), held(false, false, true, false)), Pc));
    assert!(chord("?").matches(&press(Key::Char('?'), NONE), Pc));
    assert!(!chord("/").matches(&press(Key::Char('?'), held(false, false, true, false)), Pc));
    assert!(chord("Alt+=").matches(&press(Key::Char('='), held(false, true, true, false)), Mac));
    assert!(
        !chord("Alt+Shift+1").matches(&press(Key::Char('1'), held(false, true, false, false)), Pc)
    );
}

#[test]
fn ctrl_alt_and_command_are_never_extra() {
    let find = chord("Mod+K");
    assert!(!find.matches(&press(Key::Char('k'), held(true, true, false, false)), Pc));
    assert!(!chord("Alt+S").matches(&press(Key::Char('s'), held(true, true, false, false)), Pc));
    assert!(!chord("K").matches(&press(Key::Char('k'), held(false, false, false, true)), Mac));
}

#[test]
fn a_named_key_matches_with_shift_exactly_as_written() {
    let up = chord("Alt+↑");
    let arrow = Key::Named(NamedKey::ArrowUp);
    assert!(up.matches(&press(arrow.clone(), held(false, true, false, false)), Pc));
    assert!(!up.matches(&press(arrow.clone(), held(false, true, true, false)), Pc));
    assert!(!up.matches(
        &press(
            Key::Named(NamedKey::ArrowDown),
            held(false, true, false, false)
        ),
        Pc
    ));
}

#[test]
fn the_primary_modifier_held_is_the_conventions_own() {
    let ctrl = held(true, false, false, false);
    let command = held(false, false, false, true);
    assert!(ctrl.is_primary(Pc));
    assert!(!command.is_primary(Pc));
    assert!(command.is_primary(Mac));
    assert!(!ctrl.is_primary(Mac));
}

#[test]
fn a_browser_on_an_apple_system_has_a_mac_keyboard() {
    for name in [
        "MacIntel",
        "macOS",
        "Macintosh",
        "iPhone",
        "iPad",
        "iPod touch",
    ] {
        assert_eq!(KeyboardConvention::of_platform_name(name), Mac, "{name}");
    }
    for name in [
        "Win32",
        "Windows",
        "Linux x86_64",
        "Android",
        "Chrome OS",
        "",
    ] {
        assert_eq!(KeyboardConvention::of_platform_name(name), Pc, "{name}");
    }
}

#[test]
fn the_aria_form_names_keys_as_ui_events_does_and_resolves_mod_per_platform() {
    let redo = chord("Mod+Shift+Z");
    assert_eq!(redo.aria(Pc), "Control+Shift+Z");
    assert_eq!(redo.aria(Mac), "Shift+Meta+Z");

    let every = chord("Meta+Alt+Shift+Ctrl+k");
    assert_eq!(every.aria(Pc), "Control+Alt+Shift+Meta+K");
    assert_eq!(every.aria(Mac), every.aria(Pc));

    assert_eq!(chord("Mod+Enter").aria(Pc), "Control+Enter");
    assert_eq!(chord("Alt+↑").aria(Mac), "Alt+ArrowUp");
    assert_eq!(chord("PageDown").aria(Pc), "PageDown");
    assert_eq!(chord("Shift+F5").aria(Pc), "Shift+F5");
    assert_eq!(chord("Mod+Space").aria(Pc), "Control+Space");
    assert_eq!(chord("Ctrl++").aria(Pc), "Control+Plus");
    assert_eq!(chord("Ctrl+NumAdd").aria(Pc), "Control+Plus");
    assert_eq!(chord("Ctrl+Num7").aria(Pc), "Control+7");
    assert_eq!(chord("Menu").aria(Pc), "ContextMenu");
    assert_eq!(chord("Esc").aria(Pc), "Escape");
}

fn sequence(text: &str) -> KeySequence {
    KeySequence::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[test]
fn a_sequence_reads_its_steps_in_the_order_they_are_pressed() {
    let steps: Vec<Chord> = sequence("Mod+K S").steps().cloned().collect();
    assert_eq!(steps, [chord("Mod+K"), chord("S")]);
    let spaced: Vec<Chord> = sequence(" Ctrl + K  Ctrl + + ").steps().cloned().collect();
    assert_eq!(spaced, [chord("Ctrl+K"), chord("Ctrl++")]);
}

#[test]
fn only_a_sequence_of_one_step_is_a_chord() {
    assert_eq!(sequence("Mod+Z").chord(), Some(&chord("Mod+Z")));
    assert_eq!(sequence("Mod+K S").chord(), None);
    assert_eq!(KeySequence::from(chord("F5")), sequence("F5"));
}

#[test]
fn a_sequence_is_written_step_after_step_as_the_platform_writes_each() {
    assert_eq!(sequence("Mod+K Shift+S").text(Pc), "Ctrl+K Shift+S");
    assert_eq!(sequence("Mod+K Shift+S").text(Mac), "⌘K ⇧S");
}

#[test]
fn text_that_names_no_sequence_says_which_step_and_why() {
    assert_eq!(KeySequence::parse(" "), Err(KeySequenceError::Empty));
    assert_eq!(
        KeySequence::parse("Mod+K Kay"),
        Err(KeySequenceError::Step {
            step: "Kay".into(),
            error: ChordError::UnknownKey("Kay".into()),
        })
    );
}

#[test]
fn a_sequence_begins_itself_and_whatever_goes_on_from_it() {
    let ctrl_k = sequence("Ctrl+K");
    assert!(ctrl_k.begins(&sequence("Ctrl+K S"), Pc));
    assert!(ctrl_k.begins(&ctrl_k, Pc));
    assert!(!sequence("Ctrl+K S").begins(&ctrl_k, Pc));
    assert!(!sequence("Ctrl+K S").begins(&sequence("Ctrl+K T"), Pc));
    assert!(sequence("Mod+K").begins(&ctrl_k, Pc));
    assert!(!sequence("Mod+K").begins(&ctrl_k, Mac));
}

#[test]
fn a_sequence_built_chord_by_chord_is_the_one_its_text_names() {
    let built = KeySequence::from(chord("Mod+K")).then(chord("S"));
    assert_eq!(built, sequence("Mod+K S"));
}

#[test]
fn modifiers_are_read_without_a_key_their_primary_one_resolved() {
    let shift = ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    };
    assert_eq!(
        ModifiersState::parse("Shift", KeyboardConvention::Pc),
        Ok(shift)
    );
    let pc = ModifiersState::parse("Mod+Shift", KeyboardConvention::Pc).unwrap();
    assert!(pc.is_ctrl && pc.is_shift && !pc.is_meta);
    let mac = ModifiersState::parse("Mod", KeyboardConvention::Mac).unwrap();
    assert!(mac.is_meta && !mac.is_ctrl);
    assert_eq!(
        ModifiersState::parse("Hyper", KeyboardConvention::Pc),
        Err(ChordError::UnknownModifier("Hyper".to_string()))
    );
    assert_eq!(
        ModifiersState::parse(" ", KeyboardConvention::Pc),
        Err(ChordError::Empty)
    );
}

#[test]
fn every_key_reads_back_from_its_portable_text() {
    let characters = crate::member_keys().chain("éßñлω€".chars().map(Key::Char));
    let named = [NamedKey::Insert, NamedKey::ContextMenu]
        .into_iter()
        .chain(FUNCTION_KEYS)
        .map(Key::Named);
    for key in characters.chain(named) {
        let plain = Chord::new(key);
        let held = plain.clone().with_primary().with_shift().with_alt();
        for written in [plain, held.clone(), held.with_ctrl().with_meta()] {
            let text = written.to_string();
            assert_eq!(text.parse(), Ok(written), "{text}");
        }
    }
}

#[test]
fn a_sequence_is_written_portably_and_reads_back() {
    for text in [
        "Mod+Shift+Z",
        "Mod+K S",
        "Ctrl+Plus Plus",
        "Alt+Left",
        "Space",
    ] {
        let keys: KeySequence = text.parse().expect("a sequence");
        assert_eq!(keys.to_string(), text);
    }
    assert_eq!(chord("Ctrl++"), chord("Ctrl+Plus"));
    assert_eq!(
        Chord::new(Key::Char(' ')),
        chord("Space"),
        "the space bar is one key"
    );
}

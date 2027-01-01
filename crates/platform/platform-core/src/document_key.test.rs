use KeyboardConvention::{Mac, Pc};

use super::*;
use crate::Chord;

const NONE: ModifiersState = ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};

fn reported<'a>(key: &'a str, code: &'a str, key_code: u32) -> DocumentKey<'a> {
    DocumentKey {
        key,
        code,
        key_code,
        modifiers: NONE,
        is_alt_graph: false,
        is_repeat: false,
    }
}

const ALT: ModifiersState = ModifiersState {
    is_alt: true,
    ..NONE
};

const CTRL_ALT: ModifiersState = ModifiersState {
    is_ctrl: true,
    ..ALT
};

fn runs(chord: &str, key: DocumentKey, convention: KeyboardConvention) -> bool {
    let press = key.press(convention).expect("a key that types something");
    Chord::parse(chord)
        .expect("a chord")
        .matches(&press, convention)
}

#[test]
fn a_key_is_the_character_typed_and_the_position_it_was_typed_at() {
    let press = reported("л", "KeyK", 75).press(Pc).expect("a press");
    assert_eq!(press.key, Key::Char('л'));
    assert_eq!(press.position, Some(KeyPosition::KeyK));
    assert_eq!(press.unmodified, None);
    assert!(!press.is_repeat && !press.is_alt_graph);
}

/// A browser says what a key of the keypad types, and by its `code` that it is the keypad's.
#[test]
fn a_key_of_the_keypad_is_what_it_types_struck_on_the_keypad() {
    let enter = Key::Named(NamedKey::Enter);
    for (key, code, typed, position) in [
        ("7", "Numpad7", Key::Char('7'), KeyPosition::Numpad7),
        (
            ",",
            "NumpadDecimal",
            Key::Char(','),
            KeyPosition::NumpadDecimal,
        ),
        ("Enter", "NumpadEnter", enter, KeyPosition::NumpadEnter),
    ] {
        let press = reported(key, code, 0).press(Pc).expect("a press");
        assert_eq!((press.key, press.position), (typed, Some(position)));
    }
    assert!(runs("Num7", reported("7", "Numpad7", 103), Pc));
    assert!(!runs("Num7", reported("Home", "Numpad7", 36), Pc));
    assert!(runs("Home", reported("Home", "Numpad7", 36), Pc));
}

#[test]
fn a_key_with_no_keyboard_behind_it_has_no_position() {
    let press = reported("л", "", 0).press(Pc).expect("a press");
    assert_eq!(press.position, None);
}

#[test]
fn a_key_held_down_says_it_repeats() {
    let held = DocumentKey {
        is_repeat: true,
        ..reported("a", "KeyA", 65)
    };
    assert!(held.press(Pc).expect("a press").is_repeat);
}

/// Option composes a character of its own, and on a layout that is not the US one only `keyCode` says which letter the key prints: `Q` sits where a US keyboard has `A` on a French Mac.
#[test]
fn a_mac_s_option_chord_runs_the_letter_the_key_prints() {
    let q = DocumentKey {
        modifiers: ALT,
        ..reported("‡", "KeyA", 81)
    };
    assert!(runs("Alt+Q", q, Mac));
    assert!(!runs("Alt+A", q, Mac));
}

#[test]
fn a_mac_s_option_is_never_alt_graph() {
    let q = DocumentKey {
        modifiers: ALT,
        is_alt_graph: true,
        ..reported("œ", "KeyQ", 81)
    };
    assert!(runs("Alt+Q", q, Mac));
    assert!(q.modifiers(Mac).is_alt);
}

#[test]
fn a_character_typed_with_alt_graph_holds_no_ctrl_and_no_alt() {
    let at = DocumentKey {
        modifiers: CTRL_ALT,
        is_alt_graph: true,
        ..reported("@", "KeyQ", 81)
    };
    assert_eq!(at.modifiers(Pc), NONE);
    let press = at.press(Pc).expect("a press");
    assert!(press.is_alt_graph);
    assert_eq!(press.modifiers, NONE);
    assert!(!runs("Ctrl+Alt+Q", at, Pc));
}

#[test]
fn ctrl_and_alt_held_by_a_person_are_a_chord() {
    let q = DocumentKey {
        modifiers: CTRL_ALT,
        ..reported("q", "KeyQ", 81)
    };
    assert_eq!(q.modifiers(Pc), CTRL_ALT);
    assert!(runs("Ctrl+Alt+Q", q, Pc));
}

#[test]
fn a_modifier_alone_is_no_press() {
    for name in ["Shift", "Control", "Alt", "Meta", "AltGraph"] {
        let modifier = reported(name, "", 0);
        assert!(modifier.is_modifier(), "{name}");
        assert_eq!(modifier.press(Pc), None, "{name}");
    }
    assert!(!reported("CapsLock", "CapsLock", 20).is_modifier());
}

#[test]
fn a_named_key_is_named() {
    for (name, key) in [
        ("Enter", NamedKey::Enter),
        (" ", NamedKey::Space),
        ("F12", NamedKey::F12),
        ("ContextMenu", NamedKey::ContextMenu),
    ] {
        assert_eq!(reported(name, "", 0).key(), Some(Key::Named(key)));
    }
    assert_eq!(reported("MediaPlayPause", "", 0).key(), None);
}

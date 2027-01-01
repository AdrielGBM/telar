use super::*;

#[test]
fn a_document_s_code_names_the_key_that_writes_its_character_in_the_us() {
    for (code, character) in [
        ("KeyT", 't'),
        ("Digit1", '1'),
        ("Equal", '='),
        ("Minus", '-'),
        ("Backslash", '\\'),
    ] {
        assert_eq!(
            KeyPosition::of_dom_code(code).map(KeyPosition::us_key),
            Some(Key::Char(character)),
            "{code}"
        );
    }
}

#[test]
fn a_code_that_writes_nothing_names_no_position() {
    for code in [
        "",
        "ArrowUp",
        "Enter",
        "ShiftLeft",
        "NumLock",
        "IntlBackslash",
        "KeyAB",
        "Key",
    ] {
        assert_eq!(KeyPosition::of_dom_code(code), None, "{code}");
    }
}

#[test]
fn no_two_positions_on_the_keypad_or_off_it_type_the_same() {
    for (at, position) in KeyPosition::ALL.iter().enumerate() {
        let twin = KeyPosition::ALL[at + 1..].iter().find(|other| {
            other.us_key() == position.us_key() && other.is_keypad() == position.is_keypad()
        });
        assert_eq!(twin, None, "{position:?}");
    }
}

#[test]
fn a_key_struck_on_the_keypad_is_the_one_that_types_it() {
    for position in KeyPosition::ALL.iter().filter(|key| key.is_keypad()) {
        assert_eq!(KeyPosition::of_keypad(&position.us_key()), Some(*position));
        assert_eq!(
            KeyPosition::of_dom_code(&format!("{position:?}")),
            Some(*position)
        );
    }
    assert_eq!(
        KeyPosition::of_keypad(&Key::Char(',')),
        Some(KeyPosition::NumpadDecimal),
        "a locale may write its decimals with a comma"
    );
    assert_eq!(KeyPosition::of_keypad(&Key::Named(NamedKey::Home)), None);
}

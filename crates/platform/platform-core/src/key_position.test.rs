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
            KeyPosition::of_dom_code(code).map(KeyPosition::us_character),
            Some(character),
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
        "Numpad1",
        "IntlBackslash",
        "KeyAB",
        "Key",
    ] {
        assert_eq!(KeyPosition::of_dom_code(code), None, "{code}");
    }
}

#[test]
fn no_two_positions_write_the_same_character() {
    for (at, position) in KeyPosition::ALL.iter().enumerate() {
        let twin = KeyPosition::ALL[at + 1..]
            .iter()
            .find(|other| other.us_character() == position.us_character());
        assert_eq!(twin, None, "{position:?}");
    }
}

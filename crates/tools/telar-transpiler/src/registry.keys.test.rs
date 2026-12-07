use super::*;

#[test]
fn every_key_name_is_one_the_runtime_reads() {
    for (name, _) in KEY_VALUES {
        assert!(
            semantics_core::ConsumedKeys::named(name).is_some(),
            "`{name}` is offered but `ConsumedKeys` does not read it"
        );
    }
    for (name, _) in MODIFIER_VALUES {
        assert!(
            semantics_core::ChordModifiers::named(name).is_some(),
            "`{name}` is offered but `ChordModifiers` does not read it"
        );
    }
}

#[test]
fn every_key_and_chord_the_runtime_writes_can_be_named() {
    use semantics_core::{ChordModifiers, ConsumedKeys};
    let keys = ('!'..='~')
        .map(ConsumedKeys::character)
        .chain((1..=12).map(ConsumedKeys::function_key))
        .fold(
            ConsumedKeys::SCROLLING
                | ConsumedKeys::TAB
                | ConsumedKeys::ENTER
                | ConsumedKeys::BACKSPACE,
            ConsumedKeys::with,
        );
    let all = keys
        | keys.chord(ChordModifiers::ALT)
        | keys.chord(ChordModifiers::CTRL | ChordModifiers::SHIFT | ChordModifiers::META);
    for name in all.to_names().split(' ') {
        assert!(
            key_expression(name).is_some(),
            "`{name}` has no spelling here"
        );
    }
}

#[test]
fn a_chord_is_its_key_s_constant_made_a_chord() {
    assert_eq!(
        key_expression("ctrl+alt+home").as_deref(),
        Some(
            "::telar::ConsumedKeys::HOME.chord(::telar::ChordModifiers::CTRL | ::telar::ChordModifiers::ALT)"
        )
    );
    assert_eq!(key_expression("hyper+home"), None);
}

#[test]
fn the_attribute_is_offered_on_a_box_and_a_field() {
    assert!(attr_spec("box", "consumes_keys").is_some_and(|spec| spec.doc.is_some()));
    assert!(attr_spec("input", "consumes_keys").is_some_and(|spec| spec.doc.is_some()));
}

#[test]
fn a_character_or_a_function_key_is_spelled_as_the_set_of_it() {
    assert_eq!(
        key_expression("alt+digit1").as_deref(),
        Some("::telar::ConsumedKeys::character('1').chord(::telar::ChordModifiers::ALT)")
    );
    assert_eq!(
        key_expression("apostrophe").as_deref(),
        Some("::telar::ConsumedKeys::character('\\'')")
    );
    assert_eq!(
        key_expression("backslash").as_deref(),
        Some("::telar::ConsumedKeys::character('\\\\')")
    );
    assert_eq!(
        key_expression("shift+f10").as_deref(),
        Some("::telar::ConsumedKeys::function_key(10).chord(::telar::ChordModifiers::SHIFT)")
    );
    for unknown in ["f0", "f13", "f05", "digit", "K", "hyper+k"] {
        assert_eq!(key_expression(unknown), None, "{unknown}");
    }
}

#[test]
fn the_shortcut_table_s_keys_are_offered_on_a_box() {
    assert!(attr_spec("box", "shortcut_keys").is_some_and(|spec| spec.doc.is_some()));
}

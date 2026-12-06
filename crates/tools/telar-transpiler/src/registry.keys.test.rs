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
    let keys =
        ConsumedKeys::SCROLLING | ConsumedKeys::TAB | ConsumedKeys::ENTER | ConsumedKeys::BACKSPACE;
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
fn the_attribute_is_offered_on_a_box() {
    assert!(attr_spec("box", "consumes_keys").is_some_and(|spec| spec.doc.is_some()));
}

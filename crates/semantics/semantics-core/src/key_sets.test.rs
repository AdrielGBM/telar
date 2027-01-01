use super::*;
use crate::Role;

fn named(key: NamedKey) -> Key {
    Key::Named(key)
}

fn keeps(keys: ConsumedKeys, key: &Key, modifiers: ModifiersState) -> bool {
    let press = KeyPress::typed(key.clone()).with_modifiers(modifiers);
    consumes(keys, &press, KeyboardConvention::Pc)
}

fn alone(keys: ConsumedKeys, key: &Key) -> bool {
    keeps(keys, key, ModifiersState::default())
}

const fn holding(shift: bool, ctrl: bool, alt: bool, meta: bool) -> ModifiersState {
    ModifiersState {
        is_shift: shift,
        is_ctrl: ctrl,
        is_alt: alt,
        is_meta: meta,
    }
}

const SHIFT: ModifiersState = holding(true, false, false, false);
const CTRL: ModifiersState = holding(false, true, false, false);
const ALT: ModifiersState = holding(false, false, true, false);

#[test]
fn a_character_is_kept_only_by_a_set_that_names_it() {
    assert!(!alone(ConsumedKeys::SCROLLING, &Key::Char('a')));
    assert!(alone(ConsumedKeys::character('a'), &Key::Char('A')));
    assert!(!alone(
        Role::MultilineTextInput.consumed_keys(),
        &Key::Char('a')
    ));
}

#[test]
fn a_key_no_host_acts_on_is_never_kept() {
    assert!(key_member(&named(NamedKey::Insert)).is_empty());
    assert!(key_member(&named(NamedKey::F13)).is_empty());
    assert!(key_member(&Key::Char('é')).is_empty());
}

#[test]
fn a_slider_keeps_its_arrows_paging_and_edges_and_lets_tab_and_space_through() {
    let keys = Role::Slider.consumed_keys();
    for key in [
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::PageUp,
        NamedKey::PageDown,
        NamedKey::Home,
        NamedKey::End,
    ] {
        assert!(alone(keys, &named(key.clone())), "{key:?}");
    }
    assert!(!alone(keys, &named(NamedKey::Tab)));
    assert!(!alone(keys, &named(NamedKey::Space)));
}

#[test]
fn a_button_keeps_what_presses_it() {
    let keys = Role::Button.consumed_keys();
    assert!(alone(keys, &named(NamedKey::Space)));
    assert!(alone(keys, &named(NamedKey::Enter)));
    assert!(!alone(keys, &named(NamedKey::ArrowDown)));
}

#[test]
fn a_text_field_keeps_its_caret_keys_but_not_tab() {
    let keys = Role::TextInput.consumed_keys();
    for key in [
        NamedKey::ArrowLeft,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::Space,
        NamedKey::Backspace,
    ] {
        assert!(alone(keys, &named(key.clone())), "{key:?}");
    }
    assert!(!alone(keys, &named(NamedKey::Tab)));
}

#[test]
fn nothing_focused_keeps_nothing() {
    for key in [NamedKey::Tab, NamedKey::Space, NamedKey::PageDown] {
        assert!(!alone(ConsumedKeys::EMPTY, &named(key)));
    }
}

#[test]
fn a_key_is_kept_with_shift_held_too() {
    let keys = Role::TextInput.consumed_keys();
    assert!(keeps(keys, &named(NamedKey::ArrowLeft), SHIFT));
    assert!(keeps(keys, &named(NamedKey::End), SHIFT));
}

#[test]
fn a_key_held_with_alt_is_the_host_s_unless_the_box_names_that_chord() {
    let shift_alt = holding(true, false, true, false);
    for keys in [
        Role::ScrollArea.consumed_keys(),
        Role::Tree.consumed_keys(),
        Role::Tab.consumed_keys() | ConsumedKeys::HORIZONTAL_ARROWS,
        Role::TextInput.consumed_keys(),
    ] {
        for key in [NamedKey::ArrowLeft, NamedKey::ArrowRight, NamedKey::Home] {
            assert!(!keeps(keys, &named(key.clone()), ALT), "{keys:?} {key:?}");
            assert!(
                !keeps(keys, &named(key.clone()), shift_alt),
                "{keys:?} {key:?}"
            );
        }
    }
}

#[test]
fn a_slider_keeps_alt_with_its_arrows_for_a_finer_step_and_nothing_else() {
    let keys = Role::Slider.consumed_keys();
    let left = named(NamedKey::ArrowLeft);
    assert!(keeps(keys, &left, ALT));
    assert!(keeps(keys, &left, holding(true, false, true, false)));
    assert!(!keeps(keys, &named(NamedKey::PageUp), ALT));
    assert!(!keeps(keys, &named(NamedKey::Home), ALT));
}

#[test]
fn a_combobox_keeps_alt_with_up_and_down_which_open_and_shut_its_list() {
    for keys in [
        Role::ComboBox.consumed_keys(),
        Role::EditableComboBox.consumed_keys(),
    ] {
        assert!(keeps(keys, &named(NamedKey::ArrowDown), ALT));
        assert!(keeps(keys, &named(NamedKey::ArrowUp), ALT));
        assert!(!keeps(keys, &named(NamedKey::Home), ALT));
    }
}

#[test]
fn a_key_held_with_ctrl_or_meta_is_the_host_s_command() {
    let keys = Role::Slider.consumed_keys();
    let down = named(NamedKey::ArrowDown);
    assert!(!keeps(keys, &down, CTRL));
    assert!(!keeps(keys, &down, holding(false, false, false, true)));
    assert!(!keeps(keys, &down, holding(true, true, true, false)));
}

#[test]
fn a_chord_is_kept_with_exactly_its_modifiers() {
    let keys = ConsumedKeys::EDGES.chord(ChordModifiers::ALT);
    let home = named(NamedKey::Home);
    assert!(keeps(keys, &home, ALT));
    assert!(keeps(keys, &named(NamedKey::End), ALT));
    assert!(!keeps(keys, &home, ModifiersState::default()));
    assert!(!keeps(keys, &home, SHIFT));
    assert!(!keeps(keys, &home, holding(true, false, true, false)));
    assert!(!keeps(keys, &home, holding(false, true, true, false)));
    assert!(!keeps(keys, &named(NamedKey::ArrowUp), ALT));
}

#[test]
fn a_chord_the_box_names_keeps_even_ctrl_from_the_host() {
    let keys = ConsumedKeys::HOME.chord(ChordModifiers::CTRL);
    let home = named(NamedKey::Home);
    assert!(keeps(keys, &home, CTRL));
    assert!(!keeps(keys, &home, ModifiersState::default()));
    assert!(!keeps(keys, &named(NamedKey::End), CTRL));
}

#[test]
fn a_chord_of_several_modifiers_needs_all_of_them() {
    let keys = ConsumedKeys::ARROW_DOWN.chord(ChordModifiers::SHIFT | ChordModifiers::ALT);
    let down = named(NamedKey::ArrowDown);
    assert!(keeps(keys, &down, holding(true, false, true, false)));
    assert!(!keeps(keys, &down, ALT));
    assert!(!keeps(keys, &down, SHIFT));
}

const META: ModifiersState = holding(false, false, false, true);

fn chord(text: &str, convention: KeyboardConvention) -> ConsumedKeys {
    Chord::parse(text)
        .expect("a chord")
        .consumed_keys(convention)
}

#[test]
fn every_member_key_is_a_key_of_its_own() {
    let members: Vec<ConsumedKeys> = member_keys().map(|key| key_member(&key)).collect();
    assert_eq!(members.len(), 14 + 12 + 94 - 26);
    let all = members.iter().fold(ConsumedKeys::EMPTY, |all, key| {
        assert!(!all.intersects(*key), "{}", key.to_names());
        all | *key
    });
    assert!(all.contains(
        ConsumedKeys::SCROLLING
            | ConsumedKeys::TAB
            | ConsumedKeys::BACKSPACE
            | ConsumedKeys::ESCAPE
            | ConsumedKeys::DELETE
            | ConsumedKeys::CHARACTERS
    ));
}

#[test]
fn a_chord_keeps_the_presses_it_matches_and_no_other_chord() {
    for convention in [KeyboardConvention::Pc, KeyboardConvention::Mac] {
        for text in [
            "Alt+←",
            "Alt+1",
            "Alt+S",
            "Alt+Shift+G",
            "Mod+K",
            "Ctrl+Shift+I",
            "/",
            "?",
            "Alt+=",
            "Alt++",
            "Alt+-",
            "Shift+F10",
            "F5",
        ] {
            let parsed = Chord::parse(text).expect("a chord");
            let keys = parsed.consumed_keys(convention);
            assert!(!keys.is_empty(), "{text}");
            for key in member_keys() {
                for bits in 0..16u8 {
                    let modifiers =
                        holding(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
                    let typed = match (&key, modifiers.is_shift) {
                        (Key::Char(c), true) if c.is_ascii_lowercase() => {
                            Key::Char(c.to_ascii_uppercase())
                        }
                        _ => key.clone(),
                    };
                    let press = KeyPress::typed(typed.clone()).with_modifiers(modifiers);
                    if parsed.matches(&press, convention) {
                        assert!(
                            consumes(keys, &press, convention),
                            "{text} keeps {typed:?} with {modifiers:?}"
                        );
                    } else if !modifiers.is_plain() {
                        assert!(
                            !consumes(keys, &press, convention),
                            "{text} leaves {typed:?} with {modifiers:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn the_primary_modifier_is_kept_as_the_convention_holds_it() {
    let k = Key::Char('k');
    assert!(keeps(chord("Mod+K", KeyboardConvention::Pc), &k, CTRL));
    assert!(!keeps(chord("Mod+K", KeyboardConvention::Pc), &k, META));
    assert!(keeps(chord("Mod+K", KeyboardConvention::Mac), &k, META));
    assert!(!keeps(chord("Mod+K", KeyboardConvention::Mac), &k, CTRL));
}

#[test]
fn a_symbol_chord_is_kept_however_shift_typed_it_and_a_letter_chord_only_as_named() {
    let plus = chord("Alt++", KeyboardConvention::Pc);
    assert!(keeps(plus, &Key::Char('+'), ALT));
    assert!(keeps(
        plus,
        &Key::Char('+'),
        holding(true, false, true, false)
    ));
    let grid = chord("Alt+G", KeyboardConvention::Pc);
    assert!(keeps(grid, &Key::Char('g'), ALT));
    assert!(!keeps(
        grid,
        &Key::Char('G'),
        holding(true, false, true, false)
    ));
}

#[test]
fn a_chord_on_a_key_no_host_acts_on_keeps_nothing() {
    assert!(chord("Alt+Insert", KeyboardConvention::Pc).is_empty());
}

/// A host is told no more than what a key types, so the browser leaves the keypad's plus to the app that zooms with it.
#[test]
fn a_chord_on_the_keypad_is_kept_as_what_its_key_types() {
    let pc = KeyboardConvention::Pc;
    let zoom = KeyPress::typed(Key::Char('+'))
        .with_modifiers(CTRL)
        .with_position(crate::KeyPosition::NumpadAdd);
    assert!(consumes(chord("Ctrl+NumAdd", pc), &zoom, pc));
    assert!(!consumes(chord("Ctrl+NumSubtract", pc), &zoom, pc));
}

#[test]
fn a_chord_is_kept_on_a_press_that_only_stands_for_it() {
    let composed = KeyPress::typed(Key::Char('ß'))
        .with_modifiers(ALT)
        .with_unmodified(Key::Char('s'));
    let cyrillic = KeyPress::typed(Key::Char('л'))
        .with_modifiers(CTRL)
        .with_position(crate::KeyPosition::KeyK);
    let mac = KeyboardConvention::Mac;
    assert!(consumes(chord("Alt+S", mac), &composed, mac));
    let pc = KeyboardConvention::Pc;
    assert!(consumes(chord("Ctrl+K", pc), &cyrillic, pc));
    assert!(!consumes(chord("Ctrl+J", pc), &cyrillic, pc));
}

#[test]
fn a_symbol_typed_with_shift_leaves_the_host_the_chord_of_the_key_under_it() {
    let pc = KeyboardConvention::Pc;
    let question = KeyPress::typed(Key::Char('?'))
        .with_modifiers(holding(true, false, true, false))
        .with_unmodified(Key::Char('/'));
    assert!(consumes(chord("Alt+?", pc), &question, pc));
    assert!(consumes(chord("Alt+Shift+/", pc), &question, pc));
    assert!(!consumes(chord("Alt+/", pc), &question, pc));
}

#[test]
fn escape_and_delete_are_kept_as_a_box_declares_them() {
    assert_eq!(key_member(&named(NamedKey::Escape)), ConsumedKeys::ESCAPE);
    assert_eq!(key_member(&named(NamedKey::Delete)), ConsumedKeys::DELETE);
    let field = ConsumedKeys::DELETE | ConsumedKeys::DELETE.chord(ChordModifiers::CTRL);
    assert!(keeps(field, &named(NamedKey::Delete), CTRL));
    assert!(!keeps(field, &named(NamedKey::Delete), ALT));
}

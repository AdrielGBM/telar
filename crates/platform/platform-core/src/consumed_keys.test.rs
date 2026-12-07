use super::*;
use crate::Role;

fn named(key: NamedKey) -> Key {
    Key::Named(key)
}

fn alone(keys: ConsumedKeys, key: &Key) -> bool {
    consumes(keys, key, ModifiersState::default())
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
fn a_character_is_never_kept_from_the_host() {
    assert!(!alone(ConsumedKeys::SCROLLING, &Key::Char('a')));
    assert!(!alone(
        Role::MultilineTextInput.consumed_keys(),
        &Key::Char(' ')
    ));
}

#[test]
fn a_key_no_host_acts_on_is_never_kept() {
    assert!(key_member(&named(NamedKey::Escape)).is_empty());
    assert!(key_member(&named(NamedKey::F5)).is_empty());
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
    assert!(alone(keys, &named(NamedKey::NumpadEnter)));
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
    assert!(consumes(keys, &named(NamedKey::ArrowLeft), SHIFT));
    assert!(consumes(keys, &named(NamedKey::End), SHIFT));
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
            assert!(
                !consumes(keys, &named(key.clone()), ALT),
                "{keys:?} {key:?}"
            );
            assert!(
                !consumes(keys, &named(key.clone()), shift_alt),
                "{keys:?} {key:?}"
            );
        }
    }
}

#[test]
fn a_slider_keeps_alt_with_its_arrows_for_a_finer_step_and_nothing_else() {
    let keys = Role::Slider.consumed_keys();
    let left = named(NamedKey::ArrowLeft);
    assert!(consumes(keys, &left, ALT));
    assert!(consumes(keys, &left, holding(true, false, true, false)));
    assert!(!consumes(keys, &named(NamedKey::PageUp), ALT));
    assert!(!consumes(keys, &named(NamedKey::Home), ALT));
}

#[test]
fn a_combobox_keeps_alt_with_up_and_down_which_open_and_shut_its_list() {
    for keys in [
        Role::ComboBox.consumed_keys(),
        Role::EditableComboBox.consumed_keys(),
    ] {
        assert!(consumes(keys, &named(NamedKey::ArrowDown), ALT));
        assert!(consumes(keys, &named(NamedKey::ArrowUp), ALT));
        assert!(!consumes(keys, &named(NamedKey::Home), ALT));
    }
}

#[test]
fn a_key_held_with_ctrl_or_meta_is_the_host_s_command() {
    let keys = Role::Slider.consumed_keys();
    let down = named(NamedKey::ArrowDown);
    assert!(!consumes(keys, &down, CTRL));
    assert!(!consumes(keys, &down, holding(false, false, false, true)));
    assert!(!consumes(keys, &down, holding(true, true, true, false)));
}

#[test]
fn a_chord_is_kept_with_exactly_its_modifiers() {
    let keys = ConsumedKeys::EDGES.chord(ChordModifiers::ALT);
    let home = named(NamedKey::Home);
    assert!(consumes(keys, &home, ALT));
    assert!(consumes(keys, &named(NamedKey::End), ALT));
    assert!(!consumes(keys, &home, ModifiersState::default()));
    assert!(!consumes(keys, &home, SHIFT));
    assert!(!consumes(keys, &home, holding(true, false, true, false)));
    assert!(!consumes(keys, &home, holding(false, true, true, false)));
    assert!(!consumes(keys, &named(NamedKey::ArrowUp), ALT));
}

#[test]
fn a_chord_the_box_names_keeps_even_ctrl_from_the_host() {
    let keys = ConsumedKeys::HOME.chord(ChordModifiers::CTRL);
    let home = named(NamedKey::Home);
    assert!(consumes(keys, &home, CTRL));
    assert!(!consumes(keys, &home, ModifiersState::default()));
    assert!(!consumes(keys, &named(NamedKey::End), CTRL));
}

#[test]
fn a_chord_of_several_modifiers_needs_all_of_them() {
    let keys = ConsumedKeys::ARROW_DOWN.chord(ChordModifiers::SHIFT | ChordModifiers::ALT);
    let down = named(NamedKey::ArrowDown);
    assert!(consumes(keys, &down, holding(true, false, true, false)));
    assert!(!consumes(keys, &down, ALT));
    assert!(!consumes(keys, &down, SHIFT));
}

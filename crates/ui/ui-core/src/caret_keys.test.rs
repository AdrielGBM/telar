use platform_core::{ConsumedKeys, KeyPress, consumes, key_member};

use super::*;
use crate::focus::text_edits;

const CARET_KEYS: [NamedKey; 8] = [
    NamedKey::ArrowLeft,
    NamedKey::ArrowRight,
    NamedKey::ArrowUp,
    NamedKey::ArrowDown,
    NamedKey::Home,
    NamedKey::End,
    NamedKey::Backspace,
    NamedKey::Delete,
];

const PLAIN: ModifiersState = ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};

fn holding(ctrl: bool, alt: bool, meta: bool, shift: bool) -> ModifiersState {
    ModifiersState {
        is_shift: shift,
        is_ctrl: ctrl,
        is_alt: alt,
        is_meta: meta,
    }
}

fn read(key: NamedKey, mods: ModifiersState, convention: KeyboardConvention) -> Option<CaretKey> {
    CaretKey::of(&Key::Named(key), &mods, convention)
}

/// The modifier a convention moves and deletes by word with.
fn word(convention: KeyboardConvention, shift: bool) -> ModifiersState {
    match convention {
        KeyboardConvention::Mac => holding(false, true, false, shift),
        KeyboardConvention::Pc => holding(true, false, false, shift),
    }
}

const CONVENTIONS: [KeyboardConvention; 2] = [KeyboardConvention::Mac, KeyboardConvention::Pc];

#[test]
fn option_on_a_mac_and_ctrl_elsewhere_move_and_delete_by_word() {
    for convention in CONVENTIONS {
        for shift in [false, true] {
            let mods = word(convention, shift);
            assert_eq!(
                read(NamedKey::ArrowLeft, mods, convention),
                Some(CaretKey::Move(Reach::Word, TextWay::Back)),
                "{convention:?} shift {shift}"
            );
            assert_eq!(
                read(NamedKey::ArrowRight, mods, convention),
                Some(CaretKey::Move(Reach::Word, TextWay::On)),
                "{convention:?} shift {shift}"
            );
        }
        let mods = word(convention, false);
        assert_eq!(
            read(NamedKey::Backspace, mods, convention),
            Some(CaretKey::Delete(TextDeletion::Word(TextWay::Back)))
        );
        assert_eq!(
            read(NamedKey::Delete, mods, convention),
            Some(CaretKey::Delete(TextDeletion::Word(TextWay::On)))
        );
        let shifted = word(convention, true);
        assert_eq!(read(NamedKey::Backspace, shifted, convention), None);
        assert_eq!(read(NamedKey::Delete, shifted, convention), None);
    }
}

#[test]
fn the_other_convention_s_word_modifier_is_not_a_word_move() {
    let mac_word = word(KeyboardConvention::Mac, false);
    let pc_word = word(KeyboardConvention::Pc, false);
    for key in [
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::Backspace,
        NamedKey::Delete,
    ] {
        assert_eq!(
            read(key.clone(), mac_word, KeyboardConvention::Pc),
            None,
            "{key:?}"
        );
        assert_eq!(
            read(key.clone(), pc_word, KeyboardConvention::Mac),
            None,
            "{key:?}"
        );
    }
}

#[test]
fn alone_the_keys_step_by_a_cluster_or_a_row_and_go_to_the_ends_of_the_row() {
    for convention in CONVENTIONS {
        let cases = [
            (
                NamedKey::ArrowLeft,
                CaretKey::Move(Reach::Cluster, TextWay::Back),
            ),
            (
                NamedKey::ArrowRight,
                CaretKey::Move(Reach::Cluster, TextWay::On),
            ),
            (NamedKey::ArrowUp, CaretKey::Move(Reach::Row, TextWay::Back)),
            (NamedKey::ArrowDown, CaretKey::Move(Reach::Row, TextWay::On)),
            (
                NamedKey::Home,
                CaretKey::Move(Reach::RowEdge, TextWay::Back),
            ),
            (NamedKey::End, CaretKey::Move(Reach::RowEdge, TextWay::On)),
            (
                NamedKey::Backspace,
                CaretKey::Delete(TextDeletion::Cluster(TextWay::Back)),
            ),
            (
                NamedKey::Delete,
                CaretKey::Delete(TextDeletion::Cluster(TextWay::On)),
            ),
        ];
        for (key, pressed) in cases {
            assert_eq!(
                read(key.clone(), PLAIN, convention),
                Some(pressed),
                "{key:?}"
            );
            let shifted = holding(false, false, false, true);
            assert_eq!(
                read(key.clone(), shifted, convention),
                Some(pressed),
                "{key:?}"
            );
        }
    }
}

#[test]
fn command_on_a_mac_goes_to_the_ends_of_the_row_and_of_the_text_and_deletes_to_the_row_s_start() {
    let mac = KeyboardConvention::Mac;
    let command = holding(false, false, true, false);
    let cases = [
        (
            NamedKey::ArrowLeft,
            CaretKey::Move(Reach::RowEdge, TextWay::Back),
        ),
        (
            NamedKey::ArrowRight,
            CaretKey::Move(Reach::RowEdge, TextWay::On),
        ),
        (
            NamedKey::ArrowUp,
            CaretKey::Move(Reach::TextEdge, TextWay::Back),
        ),
        (
            NamedKey::ArrowDown,
            CaretKey::Move(Reach::TextEdge, TextWay::On),
        ),
        (
            NamedKey::Home,
            CaretKey::Move(Reach::TextEdge, TextWay::Back),
        ),
        (NamedKey::End, CaretKey::Move(Reach::TextEdge, TextWay::On)),
        (
            NamedKey::Backspace,
            CaretKey::Delete(TextDeletion::RowStart),
        ),
    ];
    for (key, pressed) in cases {
        assert_eq!(read(key.clone(), command, mac), Some(pressed), "{key:?}");
    }
    assert_eq!(read(NamedKey::Delete, command, mac), None);
}

#[test]
fn ctrl_elsewhere_goes_to_the_ends_of_the_text_with_home_and_end_only() {
    let pc = KeyboardConvention::Pc;
    let ctrl = holding(true, false, false, false);
    assert_eq!(
        read(NamedKey::Home, ctrl, pc),
        Some(CaretKey::Move(Reach::TextEdge, TextWay::Back))
    );
    assert_eq!(
        read(NamedKey::End, ctrl, pc),
        Some(CaretKey::Move(Reach::TextEdge, TextWay::On))
    );
    assert_eq!(read(NamedKey::ArrowUp, ctrl, pc), None);
    assert_eq!(read(NamedKey::ArrowDown, ctrl, pc), None);
}

#[test]
fn alt_with_a_caret_key_is_not_answered_on_the_pc_convention() {
    let pc = KeyboardConvention::Pc;
    for key in CARET_KEYS {
        for shift in [false, true] {
            let alt = holding(false, true, false, shift);
            assert_eq!(read(key.clone(), alt, pc), None, "{key:?} shift {shift}");
        }
    }
    let declared = text_edits(pc);
    for names in ["alt+left", "alt+right", "alt+backspace", "alt+shift+left"] {
        assert!(
            !declared.intersects(ConsumedKeys::from_names(names)),
            "{names} stays the host's"
        );
    }
}

#[test]
fn the_declared_chords_name_the_moves_and_deletions_by_word_of_each_convention() {
    let mac = text_edits(KeyboardConvention::Mac);
    let pc = text_edits(KeyboardConvention::Pc);
    let mac_word = "alt+left alt+right alt+shift+left alt+shift+right alt+backspace";
    let pc_word = "ctrl+left ctrl+right ctrl+shift+left ctrl+shift+right ctrl+backspace";
    assert!(mac.contains(ConsumedKeys::from_names(mac_word)));
    assert!(pc.contains(ConsumedKeys::from_names(pc_word)));
    assert!(!mac.intersects(ConsumedKeys::from_names(pc_word)));
    assert!(!pc.intersects(ConsumedKeys::from_names(mac_word)));
    assert!(mac.contains(ConsumedKeys::from_names(
        "meta+left meta+shift+right meta+up meta+shift+down meta+home meta+end meta+backspace"
    )));
    assert!(pc.contains(ConsumedKeys::from_names(
        "ctrl+home ctrl+end ctrl+shift+home ctrl+shift+end"
    )));
    assert!(!mac.intersects(ConsumedKeys::from_names(
        "alt+up alt+down alt+home alt+shift+backspace meta+shift+backspace"
    )));
    assert!(!pc.intersects(ConsumedKeys::from_names(
        "ctrl+up ctrl+down ctrl+shift+backspace meta+left"
    )));
}

/// A chord a field keeps is one the browser's default never runs on, so the editor has to answer every one it keeps and keep every one it answers: a chord answered and not declared is applied twice in a document, once by the browser's own editing of its text entry, and one declared and not answered does nothing at all.
#[test]
fn a_chord_is_kept_exactly_when_the_editor_answers_it() {
    for convention in CONVENTIONS {
        let declared = text_edits(convention);
        for held in 0..16u8 {
            let mods = ModifiersState {
                is_shift: held & 1 != 0,
                is_ctrl: held & 2 != 0,
                is_alt: held & 4 != 0,
                is_meta: held & 8 != 0,
            };
            if mods.is_plain() {
                continue;
            }
            for key in CARET_KEYS.into_iter().map(Key::Named) {
                let answered = CaretKey::of(&key, &mods, convention).is_some();
                let declarable = !key_member(&key).is_empty();
                assert_eq!(
                    consumes(
                        declared,
                        &KeyPress::typed(key.clone()).with_modifiers(mods),
                        convention
                    ),
                    answered && declarable,
                    "{convention:?} {key:?} {mods:?}"
                );
            }
        }
    }
}

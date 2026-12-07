use super::*;

const PLAIN: ModifiersState = ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};

#[test]
fn each_deletion_a_browser_reports_is_the_field_s_deletion_of_as_much() {
    for (kind, asked) in [
        (
            "deleteContentBackward",
            TextDeletion::Cluster(TextWay::Back),
        ),
        ("deleteContentForward", TextDeletion::Cluster(TextWay::On)),
        ("deleteWordBackward", TextDeletion::Word(TextWay::Back)),
        ("deleteWordForward", TextDeletion::Word(TextWay::On)),
        ("deleteSoftLineBackward", TextDeletion::RowStart),
        ("deleteByCut", TextDeletion::Selection),
    ] {
        assert_eq!(deletion(kind), Some(asked), "{kind}");
    }
}

#[test]
fn an_edit_that_deletes_nothing_asks_for_no_deletion() {
    for kind in [
        "insertText",
        "insertLineBreak",
        "historyUndo",
        "deleteCompositionText",
    ] {
        assert_eq!(deletion(kind), None, "{kind}");
    }
}

#[test]
fn the_clipboard_chords_are_the_primary_modifier_alone_with_c_x_or_v() {
    use KeyboardConvention::{Mac, Pc};
    let command = ModifiersState {
        is_meta: true,
        ..PLAIN
    };
    let ctrl = ModifiersState {
        is_ctrl: true,
        ..PLAIN
    };
    for key in ["c", "x", "v", "V"] {
        assert!(is_clipboard_chord(key, command, Mac), "{key}");
        assert!(is_clipboard_chord(key, ctrl, Pc), "{key}");
        assert!(!is_clipboard_chord(key, ctrl, Mac), "{key}");
        assert!(!is_clipboard_chord(key, PLAIN, Pc), "{key}");
        for more in [
            ModifiersState {
                is_shift: true,
                ..ctrl
            },
            ModifiersState {
                is_alt: true,
                ..ctrl
            },
        ] {
            assert!(
                !is_clipboard_chord(key, more, Pc),
                "{key} with {more:?} is free for the app and the browser"
            );
        }
    }
    assert!(
        !is_clipboard_chord("a", ctrl, Pc),
        "select-all is the field's"
    );
}

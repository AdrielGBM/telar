//! What the document's entry makes of the edits a browser reports as edits rather than as keys: a deletion from a soft keyboard, a menu or a cut, which the field takes as a deletion request, and the clipboard chords the browser's own copy, cut and paste answer on the entry.

use platform_core::{KeyboardConvention, ModifiersState, TextDeletion, TextWay};

/// The deletion a `beforeinput` of `input_type` asks the field for, or `None` for an input type that deletes nothing: a cluster or a word either way, back to the row's start, or the selection a cut has just copied.
pub(crate) fn deletion(input_type: &str) -> Option<TextDeletion> {
    Some(match input_type {
        "deleteContentBackward" => TextDeletion::Cluster(TextWay::Back),
        "deleteContentForward" => TextDeletion::Cluster(TextWay::On),
        "deleteWordBackward" => TextDeletion::Word(TextWay::Back),
        "deleteWordForward" => TextDeletion::Word(TextWay::On),
        "deleteSoftLineBackward" => TextDeletion::RowStart,
        "deleteByCut" => TextDeletion::Selection,
        _ => return None,
    })
}

/// Whether `key`, pressed with `modifiers` under `convention`, is a chord the browser copies, cuts or pastes the entry's selection on that the field answers the same way: C, X or V with the primary modifier alone held.
pub(crate) fn is_clipboard_chord(
    key: &str,
    modifiers: ModifiersState,
    convention: KeyboardConvention,
) -> bool {
    modifiers == convention.primary()
        && ["c", "x", "v"]
            .iter()
            .any(|letter| key.eq_ignore_ascii_case(letter))
}

#[cfg(test)]
#[path = "browser_edits.test.rs"]
mod tests;

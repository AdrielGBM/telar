//! [`CaretKey`]: what a caret key or a deletion key pressed in an editor asks of it under the keyboard convention in force, which is also what a field keeps of those keys ([`focus::text_edits`](crate::focus::text_edits)).

use platform_core::{Key, KeyboardConvention, ModifiersState, NamedKey, TextDeletion, TextWay};

/// How far a caret key moves the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// One grapheme cluster.
    Cluster,
    /// To the start of the word before or the end of the word after, past the spaces, line breaks and punctuation between.
    Word,
    /// To the start or the end of the row on screen the caret is on.
    RowEdge,
    /// One row up or down, at the x the run of vertical moves began at.
    Row,
    /// To the start or the end of the whole text.
    TextEdge,
}

/// What a press of a caret key or of a deletion key asks of an editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaretKey {
    /// Moves the caret, extending the selection while Shift is held.
    Move(Reach, TextWay),
    /// Deletes the selection, or with nothing selected as much as it says.
    Delete(TextDeletion),
}

impl CaretKey {
    /// What `key` pressed with `mods` asks of an editor under `convention`, or `None` for a key that is neither a caret key nor a deletion key, or a chord of one the editor does not answer and leaves to the host and the app's shortcuts.
    ///
    /// Alone or with Shift, the arrows step by a cluster or a row, Home and End go to the ends of the row, and Backspace and Delete take a cluster. The word modifier (Option on a Mac, Ctrl elsewhere) with the side arrows moves by word, and with Backspace or Delete deletes one. The primary modifier with Home or End goes to the ends of the text; on a Mac, Command with the side arrows goes to the ends of the row, with the vertical arrows to the ends of the text, and with Backspace deletes back to the start of the row. A deletion chord is answered without Shift only.
    pub(crate) fn of(
        key: &Key,
        mods: &ModifiersState,
        convention: KeyboardConvention,
    ) -> Option<Self> {
        use KeyboardConvention::{Mac, Pc};
        use NamedKey::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Backspace, Delete, End, Home};
        const PLAIN: (bool, bool, bool) = (false, false, false);
        const CTRL: (bool, bool, bool) = (true, false, false);
        const ALT: (bool, bool, bool) = (false, true, false);
        const META: (bool, bool, bool) = (false, false, true);
        let Key::Named(named) = key else {
            return None;
        };
        let held = (mods.is_ctrl, mods.is_alt, mods.is_meta);
        let by_word = matches!((convention, held), (Mac, ALT) | (Pc, CTRL));
        let way = match named {
            ArrowLeft | ArrowUp | Home | Backspace => TextWay::Back,
            _ => TextWay::On,
        };
        let pressed = match (convention, held, named) {
            (_, PLAIN, ArrowLeft | ArrowRight) => Self::Move(Reach::Cluster, way),
            (_, PLAIN, ArrowUp | ArrowDown) => Self::Move(Reach::Row, way),
            (_, PLAIN, Home | End) => Self::Move(Reach::RowEdge, way),
            (_, PLAIN, Backspace | Delete) => Self::Delete(TextDeletion::Cluster(way)),
            (_, _, ArrowLeft | ArrowRight) if by_word => Self::Move(Reach::Word, way),
            (_, _, Backspace | Delete) if by_word && !mods.is_shift => {
                Self::Delete(TextDeletion::Word(way))
            }
            (Mac, META, Home | End | ArrowUp | ArrowDown) | (Pc, CTRL, Home | End) => {
                Self::Move(Reach::TextEdge, way)
            }
            (Mac, META, ArrowLeft | ArrowRight) => Self::Move(Reach::RowEdge, way),
            (Mac, META, Backspace) if !mods.is_shift => Self::Delete(TextDeletion::RowStart),
            _ => return None,
        };
        Some(pressed)
    }
}

#[cfg(test)]
#[path = "caret_keys.test.rs"]
mod tests;

//! [`CaretKey`]: what a caret key or a deletion key pressed in an editor asks of it under the keyboard convention in force, and [`answered_chords`], the chords of them an editor declares it keeps.

use platform_core::{
    ChordModifiers, ConsumedKeys, Key, KeyboardConvention, ModifiersState, NamedKey, key_member,
};

/// Which way along the text a caret key moves the caret, or a deletion key deletes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// Toward the start of the text.
    Back,
    /// Toward its end.
    On,
}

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

/// How much a deletion key takes when nothing is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Deletion {
    /// One grapheme cluster that way.
    Cluster(Way),
    /// Back to the start of the word before, or on to the end of the word after, the spaces, line breaks and punctuation between included.
    Word(Way),
    /// Back to the start of the row on screen, or the cluster before the caret when it stands there.
    RowStart,
}

/// What a press of a caret key or of a deletion key asks of an editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaretKey {
    /// Moves the caret, extending the selection while Shift is held.
    Move(Reach, Way),
    /// Deletes the selection, or with nothing selected as much as it says.
    Delete(Deletion),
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
            ArrowLeft | ArrowUp | Home | Backspace => Way::Back,
            _ => Way::On,
        };
        let pressed = match (convention, held, named) {
            (_, PLAIN, ArrowLeft | ArrowRight) => Self::Move(Reach::Cluster, way),
            (_, PLAIN, ArrowUp | ArrowDown) => Self::Move(Reach::Row, way),
            (_, PLAIN, Home | End) => Self::Move(Reach::RowEdge, way),
            (_, PLAIN, Backspace | Delete) => Self::Delete(Deletion::Cluster(way)),
            (_, _, ArrowLeft | ArrowRight) if by_word => Self::Move(Reach::Word, way),
            (_, _, Backspace | Delete) if by_word && !mods.is_shift => {
                Self::Delete(Deletion::Word(way))
            }
            (Mac, META, Home | End | ArrowUp | ArrowDown) | (Pc, CTRL, Home | End) => {
                Self::Move(Reach::TextEdge, way)
            }
            (Mac, META, ArrowLeft | ArrowRight) => Self::Move(Reach::RowEdge, way),
            (Mac, META, Backspace) if !mods.is_shift => Self::Delete(Deletion::RowStart),
            _ => return None,
        };
        Some(pressed)
    }
}

/// The caret keys and deletion keys an editor reads, the ones [`CaretKey::of`] answers.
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

/// The chords of its caret keys and deletion keys an editor answers under `convention`, as a box declares them, so a host hands back exactly the chords the editor leaves: Option with the side arrows and Backspace on a Mac, and Command with the arrows, Home, End and Backspace; Ctrl with the side arrows, Home, End and Backspace elsewhere. A key no `ConsumedKeys` member stands for adds nothing to it.
pub(crate) fn answered_chords(convention: KeyboardConvention) -> ConsumedKeys {
    let mut answered = ConsumedKeys::EMPTY;
    for chord in every_chord() {
        let mods = ModifiersState {
            is_shift: chord.contains(ChordModifiers::SHIFT),
            is_ctrl: chord.contains(ChordModifiers::CTRL),
            is_alt: chord.contains(ChordModifiers::ALT),
            is_meta: chord.contains(ChordModifiers::META),
        };
        // Shift alone varies a key of the set rather than make a chord of it.
        if mods.is_plain() {
            continue;
        }
        for key in CARET_KEYS.into_iter().map(Key::Named) {
            if CaretKey::of(&key, &mods, convention).is_some() {
                answered = answered.with(key_member(&key).chord(chord));
            }
        }
    }
    answered
}

/// Every combination of modifiers a chord can hold, each of the four held or not, less the one where none is.
fn every_chord() -> Vec<ChordModifiers> {
    let each = [
        ChordModifiers::SHIFT,
        ChordModifiers::CTRL,
        ChordModifiers::ALT,
        ChordModifiers::META,
    ];
    each.into_iter().fold(Vec::new(), |mut chords, modifier| {
        let with_it: Vec<ChordModifiers> =
            chords.iter().map(|chord| chord.with(modifier)).collect();
        chords.push(modifier);
        chords.extend(with_it);
        chords
    })
}

#[cfg(test)]
#[path = "caret_keys.test.rs"]
mod tests;

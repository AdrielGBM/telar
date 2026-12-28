//! [`DocumentKey`]: what a document says of a key going down or coming up, and the press it makes of it.

use crate::{Key, KeyPosition, KeyPress, KeyboardConvention, ModifiersState, NamedKey};

/// A keyboard event of a document, field by field as `KeyboardEvent` names them, so whatever hears one reads it the same way.
#[derive(Debug, Clone, Copy)]
pub struct DocumentKey<'a> {
    /// `key`: what the key types under the modifiers held, or its name.
    pub key: &'a str,
    /// `code`: which key it is, named after what a US keyboard has there; empty for a key with no keyboard behind it.
    pub code: &'a str,
    /// `keyCode`, the one field that says which letter a key prints while Option has it type another character.
    pub key_code: u32,
    /// `shiftKey`, `ctrlKey`, `altKey` and `metaKey`.
    pub modifiers: ModifiersState,
    /// `getModifierState("AltGraph")`.
    pub is_alt_graph: bool,
    /// `repeat`.
    pub is_repeat: bool,
}

impl DocumentKey<'_> {
    /// The key, or `None` for one this has no spelling for, a modifier alone among them.
    ///
    /// Read from `key` rather than `code`, because it is the character the person meant: it already accounts for the layout and the modifiers, so a French keyboard's `;` arrives as `;` and not as `Comma`.
    pub fn key(&self) -> Option<Key> {
        let named = |k| Some(Key::Named(k));
        match self.key {
            "Enter" => named(NamedKey::Enter),
            "Backspace" => named(NamedKey::Backspace),
            "Escape" => named(NamedKey::Escape),
            "Tab" => named(NamedKey::Tab),
            "Delete" => named(NamedKey::Delete),
            "Home" => named(NamedKey::Home),
            "End" => named(NamedKey::End),
            "PageUp" => named(NamedKey::PageUp),
            "PageDown" => named(NamedKey::PageDown),
            "ArrowUp" => named(NamedKey::ArrowUp),
            "ArrowDown" => named(NamedKey::ArrowDown),
            "ArrowLeft" => named(NamedKey::ArrowLeft),
            "ArrowRight" => named(NamedKey::ArrowRight),
            "Insert" => named(NamedKey::Insert),
            "CapsLock" => named(NamedKey::CapsLock),
            "ContextMenu" => named(NamedKey::ContextMenu),
            " " => named(NamedKey::Space),
            _ => {
                if let Some(n) = self
                    .key
                    .strip_prefix('F')
                    .and_then(|n| n.parse::<u8>().ok())
                {
                    return function_key(n);
                }
                // Everything else that is exactly one character is that character. A longer `key` is a name this does not map — "AltGraph", "MediaPlayPause" — and inventing a `Char` for it would type it.
                let mut chars = self.key.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Some(Key::Char(c)),
                    _ => None,
                }
            }
        }
    }

    /// The modifiers a person holds, under the `convention` of the keyboard: without the Ctrl and Alt some systems report for `AltGr`.
    pub fn modifiers(&self, convention: KeyboardConvention) -> ModifiersState {
        match self.holds_alt_graph(convention) {
            true => self.modifiers.without_alt_graph(),
            false => self.modifiers,
        }
    }

    /// Whether this is a modifier going down or coming up by itself, which types nothing and changes only what is held.
    pub fn is_modifier(&self) -> bool {
        matches!(self.key, "Shift" | "Control" | "Alt" | "Meta" | "AltGraph")
    }

    /// The press this is under the `convention` of the keyboard, for a key going down that [`key`](Self::key) can name.
    pub fn press(&self, convention: KeyboardConvention) -> Option<KeyPress> {
        let press = KeyPress {
            unmodified: self.letter_under_option(convention),
            position: KeyPosition::of_dom_code(self.code),
            is_repeat: self.is_repeat,
            ..KeyPress::typed(self.key()?).with_modifiers(self.modifiers)
        };
        Some(match self.holds_alt_graph(convention) {
            true => press.through_alt_graph(),
            false => press,
        })
    }

    /// Whether `AltGr` is held. A Mac has no such key, and some browsers report Option as it.
    fn holds_alt_graph(&self, convention: KeyboardConvention) -> bool {
        self.is_alt_graph && convention == KeyboardConvention::Pc
    }

    /// The letter a Mac's key prints while Option has it type another character. Letters alone: what `keyCode` says of a symbol differs from one browser to the next.
    fn letter_under_option(&self, convention: KeyboardConvention) -> Option<Key> {
        let letter = u8::try_from(self.key_code)
            .ok()
            .filter(u8::is_ascii_uppercase)?;
        (convention == KeyboardConvention::Mac && self.modifiers.is_alt)
            .then(|| Key::Char(char::from(letter).to_ascii_lowercase()))
    }
}

fn function_key(n: u8) -> Option<Key> {
    const KEYS: [NamedKey; 24] = [
        NamedKey::F1,
        NamedKey::F2,
        NamedKey::F3,
        NamedKey::F4,
        NamedKey::F5,
        NamedKey::F6,
        NamedKey::F7,
        NamedKey::F8,
        NamedKey::F9,
        NamedKey::F10,
        NamedKey::F11,
        NamedKey::F12,
        NamedKey::F13,
        NamedKey::F14,
        NamedKey::F15,
        NamedKey::F16,
        NamedKey::F17,
        NamedKey::F18,
        NamedKey::F19,
        NamedKey::F20,
        NamedKey::F21,
        NamedKey::F22,
        NamedKey::F23,
        NamedKey::F24,
    ];
    KEYS.get(n.checked_sub(1)? as usize)
        .cloned()
        .map(Key::Named)
}

#[cfg(test)]
#[path = "document_key.test.rs"]
mod tests;

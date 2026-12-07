//! Reading a focused box's [`ConsumedKeys`] against the keys a backend actually receives.

use crate::{Key, ModifiersState, NamedKey};

pub use semantics_core::{ChordModifiers, ConsumedKeys};

/// The attribute a document backend writes a focusable box's consumed keys to, and the attribute its platform reads them from inside the key listener, where waiting a frame for the app would be too late to keep the host's default action from running.
pub const CONSUMED_KEYS_ATTRIBUTE: &str = "data-telar-keys";

/// The attribute a document backend writes a focusable box's identity to, so a focus move the host made on its own can be reported as the box it landed on.
pub const FOCUS_BOX_ATTRIBUTE: &str = "data-telar-focus";

/// The member of [`ConsumedKeys`] that stands for `key`; empty for a key no host acts on by default.
pub fn key_member(key: &Key) -> ConsumedKeys {
    let Key::Named(named) = key else {
        return ConsumedKeys::EMPTY;
    };
    match named {
        NamedKey::Tab => ConsumedKeys::TAB,
        NamedKey::Space => ConsumedKeys::SPACE,
        NamedKey::Enter | NamedKey::NumpadEnter => ConsumedKeys::ENTER,
        NamedKey::Backspace => ConsumedKeys::BACKSPACE,
        NamedKey::ArrowUp => ConsumedKeys::ARROW_UP,
        NamedKey::ArrowDown => ConsumedKeys::ARROW_DOWN,
        NamedKey::ArrowLeft => ConsumedKeys::ARROW_LEFT,
        NamedKey::ArrowRight => ConsumedKeys::ARROW_RIGHT,
        NamedKey::PageUp => ConsumedKeys::PAGE_UP,
        NamedKey::PageDown => ConsumedKeys::PAGE_DOWN,
        NamedKey::Home => ConsumedKeys::HOME,
        NamedKey::End => ConsumedKeys::END,
        _ => ConsumedKeys::EMPTY,
    }
}

impl ModifiersState {
    /// Whether a key pressed with these modifiers held is still the key itself rather than a chord of it: nothing held, or Shift alone, which only varies what the key does (extends a selection, steps further). Ctrl, Alt and Meta make it a chord, which a box keeps, and should answer, only where it names that chord.
    pub fn is_plain(&self) -> bool {
        !(self.is_ctrl || self.is_alt || self.is_meta)
    }
}

/// Whether a box declaring `keys` keeps a press of `key` with `modifiers` held for itself: as a key of the set while the press [is plain](ModifiersState::is_plain), or as a chord of the set with exactly these modifiers.
pub fn consumes(keys: ConsumedKeys, key: &Key, modifiers: ModifiersState) -> bool {
    let member = key_member(key);
    let as_key = modifiers.is_plain() && keys.intersects(member);
    as_key || held(modifiers).is_some_and(|held| keys.intersects(member.chord(held)))
}

fn held(modifiers: ModifiersState) -> Option<ChordModifiers> {
    [
        (modifiers.is_shift, ChordModifiers::SHIFT),
        (modifiers.is_ctrl, ChordModifiers::CTRL),
        (modifiers.is_alt, ChordModifiers::ALT),
        (modifiers.is_meta, ChordModifiers::META),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .map(|(_, modifier)| modifier)
    .reduce(ChordModifiers::with)
}

#[cfg(test)]
#[path = "consumed_keys.test.rs"]
mod tests;

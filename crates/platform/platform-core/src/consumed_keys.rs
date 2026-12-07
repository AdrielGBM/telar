//! Reading the [`ConsumedKeys`] a box declares against the keys a backend actually receives.

use crate::{Chord, Key, KeyboardConvention, ModifiersState, NamedKey};

pub use semantics_core::{ChordModifiers, ConsumedKeys};

/// The attribute a document backend writes a focusable box's consumed keys to, and the attribute its platform reads them from inside the key listener, where waiting a frame for the app would be too late to keep the host's default action from running.
pub const CONSUMED_KEYS_ATTRIBUTE: &str = "data-telar-keys";

/// The attribute a document backend writes a focusable box's identity to, so a focus move the host made on its own can be reported as the box it landed on.
pub const FOCUS_BOX_ATTRIBUTE: &str = "data-telar-focus";

const FUNCTION_KEYS: [NamedKey; 12] = [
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
];

const NAMED_KEYS: [NamedKey; 14] = [
    NamedKey::Tab,
    NamedKey::Space,
    NamedKey::Enter,
    NamedKey::Backspace,
    NamedKey::ArrowUp,
    NamedKey::ArrowDown,
    NamedKey::ArrowLeft,
    NamedKey::ArrowRight,
    NamedKey::PageUp,
    NamedKey::PageDown,
    NamedKey::Home,
    NamedKey::End,
    NamedKey::Escape,
    NamedKey::Delete,
];

/// The member of [`ConsumedKeys`] that stands for `key`; empty for a key no host acts on by default.
pub fn key_member(key: &Key) -> ConsumedKeys {
    let named = match key {
        Key::Char(c) => return ConsumedKeys::character(*c),
        Key::Named(named) => named,
    };
    if let Some(at) = FUNCTION_KEYS.iter().position(|function| function == named) {
        return ConsumedKeys::function_key(at as u8 + 1);
    }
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
        NamedKey::Escape => ConsumedKeys::ESCAPE,
        NamedKey::Delete => ConsumedKeys::DELETE,
        _ => ConsumedKeys::EMPTY,
    }
}

/// One key for each member a [`ConsumedKeys`] can hold, as a backend reports it: the named keys, the function keys, then every printable ASCII character but the capitals, which are their letters' keys.
pub fn member_keys() -> impl Iterator<Item = Key> {
    let named = NAMED_KEYS.into_iter().chain(FUNCTION_KEYS).map(Key::Named);
    let characters = ('!'..='~')
        .filter(|c| !c.is_ascii_uppercase())
        .map(Key::Char);
    named.chain(characters)
}

impl ModifiersState {
    /// Whether a key pressed with these modifiers held is still the key itself rather than a chord of it: nothing held, or Shift alone, which only varies what the key does (extends a selection, steps further). Ctrl, Alt and Meta make it a chord, which a box keeps, and should answer, only where it names that chord.
    pub fn is_plain(&self) -> bool {
        !(self.is_ctrl || self.is_alt || self.is_meta)
    }

    /// Every combination of Shift, Ctrl, Alt and Meta held, nothing held among them.
    pub fn every() -> impl Iterator<Item = Self> {
        (0..16u8).map(|held| Self {
            is_shift: held & 1 != 0,
            is_ctrl: held & 2 != 0,
            is_alt: held & 4 != 0,
            is_meta: held & 8 != 0,
        })
    }
}

/// The key a press is matched against shortcuts and declared keys by: with Alt held, `unmodified`, what the layout makes of the physical key with no modifier applied, since the layout may have composed the press into another character (Option+S is `ß` on a Mac); otherwise the key the press reported.
pub fn chord_key<'a>(
    key: &'a Key,
    unmodified: Option<&'a Key>,
    modifiers: ModifiersState,
) -> &'a Key {
    match (modifiers.is_alt, unmodified) {
        (true, Some(unmodified)) => unmodified,
        _ => key,
    }
}

/// Whether a box declaring `keys` keeps a press of `key` with `modifiers` held: as a key of the set while the press [is plain](ModifiersState::is_plain), or as a chord of the set with exactly these modifiers. `key` is the one [`chord_key`] reads.
pub fn consumes(keys: ConsumedKeys, key: &Key, modifiers: ModifiersState) -> bool {
    keys.intersects(press_keys(key, modifiers))
}

/// The keys that keep a press of `key` with `modifiers` held: the key itself while the press [is plain](ModifiersState::is_plain), which a set keeps alone or with Shift alike, and with Shift held the chord of it too; otherwise only the chord of exactly these modifiers.
pub fn press_keys(key: &Key, modifiers: ModifiersState) -> ConsumedKeys {
    let member = key_member(key);
    let chord = held(modifiers).map_or(ConsumedKeys::EMPTY, |held| member.chord(held));
    match modifiers.is_plain() {
        true => member | chord,
        false => chord,
    }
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

impl Chord {
    /// The keys a shortcut table answering this chord keeps from the host under `convention`, so that every press [`matches`](Self::matches) reads as the chord is kept and as little else as a set can say.
    ///
    /// A character other than a letter is matched whether or not Shift typed it, unless the chord names Shift, so both are kept; a chord holding no modifier but Shift at most is kept as the key, which a set keeps alone and with Shift alike. Empty for a chord on a key no host acts on by default.
    pub fn consumed_keys(&self, convention: KeyboardConvention) -> ConsumedKeys {
        let member = key_member(self.key());
        let held = self.modifiers(convention);
        let kept = |modifiers: ModifiersState| match self::held(modifiers) {
            None => member,
            Some(held) => member.chord(held),
        };
        if self.shift_counts() || held.is_plain() {
            return kept(held);
        }
        let with = |shift| ModifiersState {
            is_shift: shift,
            ..held
        };
        kept(with(false)) | kept(with(true))
    }
}

/// What an application keeps from the host it shares the keyboard with, as it reports after every frame through [`Window::set_kept_keys`](crate::Window::set_kept_keys).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeptKeys {
    /// The keys and chords the focused control keeps for itself, for a platform that cannot ask the focused control before it decides about a key.
    pub focused: ConsumedKeys,
    /// The keys and chords the application's shortcut tables answer wherever focus is.
    pub shortcuts: ConsumedKeys,
}

#[cfg(test)]
#[path = "consumed_keys.test.rs"]
mod tests;

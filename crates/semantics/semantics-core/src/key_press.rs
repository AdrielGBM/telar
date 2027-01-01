//! [`KeyPress`]: a key going down as a platform reports it, and the [readings](KeyPress::readings) a shortcut is matched against.

use crate::chord::fold;
use crate::{Chord, Delivery, Key, KeyPosition, KeyboardConvention, ModifiersState, NamedKey};

/// A key going down, with everything the platform knows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPress {
    /// What the key types under the modifiers held, so Option+T on a Mac is `†` and the keypad's 7 is `7` with Num Lock on and `Home` with it off.
    pub key: Key,
    /// The modifiers held when the key went down, without the Ctrl and Alt some systems hold for `AltGr`: see [`through_alt_graph`](Self::through_alt_graph).
    pub modifiers: ModifiersState,
    /// What the layout makes of the same key with no modifier held, or `None` where the platform cannot tell.
    pub unmodified: Option<Key>,
    /// Which key it was, or `None` where the platform cannot tell or the key neither writes on a US keyboard nor is the keypad's.
    pub position: Option<KeyPosition>,
    /// Whether the key was already down and the system is repeating it.
    pub is_repeat: bool,
    /// Whether `AltGr` is held, the modifier many layouts type a third character of each key with.
    pub is_alt_graph: bool,
    /// Whether the element holding the keyboard saw the key first and acts on it by itself.
    pub delivery: Delivery,
}

impl KeyPress {
    /// A press that types `key` with no modifier held, delivered to the app alone, of which nothing else is known.
    pub fn typed(key: Key) -> Self {
        Self {
            key,
            modifiers: ModifiersState::default(),
            unmodified: None,
            position: None,
            is_repeat: false,
            is_alt_graph: false,
            delivery: Delivery::Direct,
        }
    }

    /// This press with `modifiers` held.
    pub fn with_modifiers(self, modifiers: ModifiersState) -> Self {
        Self { modifiers, ..self }
    }

    /// This press of a key that types `unmodified` with no modifier held, `None` where nothing says.
    pub fn with_unmodified(self, unmodified: impl Into<Option<Key>>) -> Self {
        Self {
            unmodified: unmodified.into(),
            ..self
        }
    }

    /// This press of the key at `position`, `None` where nothing says.
    pub fn with_position(self, position: impl Into<Option<KeyPosition>>) -> Self {
        Self {
            position: position.into(),
            ..self
        }
    }

    /// This press as `delivery` says it reached the app.
    pub fn with_delivery(self, delivery: Delivery) -> Self {
        Self { delivery, ..self }
    }

    /// This press as the system repeating a key still down.
    pub fn repeated(self) -> Self {
        Self {
            is_repeat: true,
            ..self
        }
    }

    /// This press with `AltGr` held, whose modifiers lose the Ctrl and Alt a system without a key of its own for it reports in its place.
    pub fn through_alt_graph(self) -> Self {
        Self {
            modifiers: self.modifiers.without_alt_graph(),
            is_alt_graph: true,
            ..self
        }
    }

    /// The ways this press can be read as a shortcut under `convention`, the surest first. Whoever holds several chords tries them all on one reading before going on to the next, as [`first_match`](Self::first_match) does, so a chord the key really prints never loses to one it only stands for.
    ///
    /// First, for a key of the keypad that types what it does with Num Lock on, that key, which only a chord naming it (`Num7`) is. Then what the key types. With Alt held, the key without modifiers comes before it, since Alt may have composed another character, and with Shift held after it, so `Ctrl+Shift+1` is found where Shift types `!`. A Mac leaves Shift out of a symbol typed with Command and composes one typed with Option, so there the symbol a US keyboard writes with Shift is read too, on a key that prints what a US one does. With `AltGr` held only what the key types is read, and only where `AltGr` changed it.
    ///
    /// Last the [position](KeyPosition) on a US keyboard, and only where the key prints nothing a shortcut can name: a letter of another script; a key of the digit row that types no digit; an accented letter where a US keyboard has punctuation, with Ctrl or Command held; or a character Alt composed on a platform that cannot tell what from.
    pub fn readings(
        &self,
        convention: KeyboardConvention,
    ) -> impl Iterator<Item = KeyReading> + use<> {
        let typed = KeyReading {
            key: fold(self.key.clone()),
            keypad: None,
            modifiers: self.modifiers,
            is_shift_spent: self.modifiers.is_shift
                && matches!(self.key, Key::Char(c) if !c.is_alphabetic())
                && self.unmodified.as_ref() != Some(&self.key),
        };
        let unspent = |key: Key| KeyReading {
            key: fold(key),
            keypad: None,
            modifiers: self.modifiers,
            is_shift_spent: false,
        };
        let mut readings: Vec<KeyReading> = Vec::with_capacity(5);
        if self.is_alt_graph {
            let changed = self.unmodified.clone().map(fold).as_ref() != Some(&typed.key);
            if changed || matches!(self.key, Key::Named(_)) {
                readings.push(typed);
            }
            return readings.into_iter();
        }
        readings.extend(self.keypad_key().map(|position| KeyReading {
            keypad: Some(position),
            ..unspent(position.us_key())
        }));
        let plain = self.unmodified.clone().map(unspent);
        let shifted = self.symbol_hidden_by_a_mac(convention);
        let candidates = match (self.modifiers.is_alt, shifted) {
            (true, shifted) => [plain, shifted, Some(typed)],
            (false, Some(shifted)) => [Some(shifted), Some(unspent(self.key.clone())), None],
            (false, None) => [Some(typed), plain.filter(|_| self.modifiers.is_shift), None],
        };
        let positional = self.position_standing_in().map(|c| unspent(Key::Char(c)));
        for reading in candidates.into_iter().chain([positional]).flatten() {
            let is_known = readings.iter().any(|known| {
                (&known.key, known.keypad) == (&reading.key, reading.keypad)
                    && known.is_shift_spent >= reading.is_shift_spent
            });
            if !is_known {
                readings.push(reading);
            }
        }
        readings.into_iter()
    }

    /// What the first of `bindings` this press runs under `convention` is bound to: each chord is tried on one [reading](Self::readings) of the press before any is on the next.
    pub fn first_match<T>(
        &self,
        bindings: impl IntoIterator<Item = (Chord, T)>,
        convention: KeyboardConvention,
    ) -> Option<T> {
        let mut bindings: Vec<(Chord, T)> = bindings.into_iter().collect();
        let at = self.readings(convention).find_map(|reading| {
            bindings
                .iter()
                .position(|(chord, _)| chord.names(&reading, convention))
        })?;
        Some(bindings.swap_remove(at).1)
    }

    /// The chord to keep for this press, as a person records a shortcut by pressing it: one that [matches](Chord::matches) the press under `convention` and means the same under the other, the primary modifier as `Mod`. `None` for what no shortcut can be: a character typed with `AltGr`, and a lock key.
    ///
    /// It names the key by what it prints with no modifier where the platform says, so `Ctrl+Shift+1` rather than `Ctrl+!`, a key of the keypad as that key, `Num7`, and a letter of another script by the Latin one a US keyboard has there.
    pub fn chord(&self, convention: KeyboardConvention) -> Option<Chord> {
        if self.is_alt_graph || self.key == Key::Named(NamedKey::CapsLock) {
            return None;
        }
        let held = self.modifiers;
        let is_shortcut = held.is_ctrl || held.is_alt || held.is_meta;
        let names_it = |reading: &&KeyReading| match reading.key {
            Key::Char(c) => !self.is_of_another_script(c) && !self.is_composed(c),
            Key::Named(_) => true,
        };
        let readings: Vec<KeyReading> = self.readings(convention).collect();
        let reading = readings
            .iter()
            .filter(names_it)
            .find(|reading| !(is_shortcut && reading.is_shift_spent))
            .or_else(|| readings.iter().find(names_it))
            .or(readings.first())?;
        Some(reading.chord(convention))
    }

    /// The key of the keypad this is a press of, while it types what it does with Num Lock on: with it off the key is the arrow or the `Home` it types, as any other that types the same.
    fn keypad_key(&self) -> Option<KeyPosition> {
        let types_its_own = matches!(self.key, Key::Char(_) | Key::Named(NamedKey::Enter));
        self.position
            .filter(|position| types_its_own && position.is_keypad())
    }

    /// The character a US keyboard writes on this key.
    fn us_character(&self) -> Option<char> {
        match self.position?.us_key() {
            Key::Char(c) => Some(c),
            Key::Named(_) => None,
        }
    }

    fn is_of_another_script(&self, printed: char) -> bool {
        printed.is_alphabetic() && !is_latin(printed)
    }

    /// Whether Alt composed `typed` where nothing says what from.
    fn is_composed(&self, typed: char) -> bool {
        self.modifiers.is_alt && self.unmodified.is_none() && !typed.is_ascii()
    }

    /// The symbol Shift writes on this key where a Mac reports it as if Shift were up, under Command, or composed into another character, under Option: known only on a key that prints what a US keyboard does.
    fn symbol_hidden_by_a_mac(&self, convention: KeyboardConvention) -> Option<KeyReading> {
        let held = self.modifiers;
        if convention != KeyboardConvention::Mac
            || !held.is_shift
            || !(held.is_alt || held.is_meta)
            || self.keypad_key().is_some()
        {
            return None;
        }
        let us = self.us_character();
        let plain = match (&self.unmodified, &self.key) {
            (Some(Key::Char(plain)), _) => *plain,
            (None, Key::Char(_)) if held.is_alt => us?,
            (None, Key::Char(typed)) => *typed,
            _ => return None,
        };
        if us.is_some_and(|us| us != plain) || (!held.is_alt && self.key != Key::Char(plain)) {
            return None;
        }
        us_symbol_with_shift(plain).map(|symbol| KeyReading {
            key: Key::Char(symbol),
            keypad: None,
            modifiers: held,
            is_shift_spent: true,
        })
    }

    /// What a US keyboard writes on this key, where the layout in force prints nothing on it a shortcut can name.
    fn position_standing_in(&self) -> Option<char> {
        let us = self.us_character()?;
        let Key::Char(typed) = self.key else {
            return None;
        };
        let printed = match self.unmodified {
            Some(Key::Char(plain)) => plain,
            _ => typed,
        };
        if [typed, printed].iter().any(char::is_ascii_alphabetic) {
            return None;
        }
        let held = self.modifiers;
        let is_digit_key_without_its_digit =
            us.is_ascii_digit() && ![typed, printed].iter().any(char::is_ascii_digit);
        let is_accented_over_punctuation =
            (held.is_ctrl || held.is_meta) && us.is_ascii_punctuation() && printed.is_alphabetic();
        (self.is_of_another_script(printed)
            || is_digit_key_without_its_digit
            || is_accented_over_punctuation
            || self.is_composed(typed))
        .then_some(us)
    }
}

/// One way a [`KeyPress`] can be read as a shortcut, as [`KeyPress::readings`] lists them; [`Chord::names`] says whether a chord is it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyReading {
    pub(crate) key: Key,
    /// The key of the keypad the press is read as, for the reading that is that key and not what it types.
    pub(crate) keypad: Option<KeyPosition>,
    pub(crate) modifiers: ModifiersState,
    /// Whether Shift went into typing the key, so a chord need not name it.
    pub(crate) is_shift_spent: bool,
}

impl KeyReading {
    /// The key read, a letter in lower case.
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// The modifiers held with it.
    pub fn modifiers(&self) -> ModifiersState {
        self.modifiers
    }

    /// The chord that is this reading under `convention`, and means the same under the other: the primary modifier as `Mod`, and Shift only where it did not go into typing the key.
    pub fn chord(&self, convention: KeyboardConvention) -> Chord {
        let held = self.modifiers;
        let mut chord = match self.keypad {
            Some(position) => Chord::on_keypad(position),
            None => Chord::new(self.key.clone()),
        };
        let primary = convention.primary();
        if held.is_primary(convention) {
            chord = chord.with_primary();
        }
        if held.is_ctrl && !primary.is_ctrl {
            chord = chord.with_ctrl();
        }
        if held.is_meta && !primary.is_meta {
            chord = chord.with_meta();
        }
        if held.is_alt {
            chord = chord.with_alt();
        }
        if held.is_shift && !self.is_shift_spent {
            chord = chord.with_shift();
        }
        chord
    }
}

impl ModifiersState {
    /// These modifiers read while `AltGr` is held: without Ctrl and Alt where both are, which is how a system without a key of its own for `AltGr` reports it. Ctrl alone is a Ctrl somebody holds.
    pub fn without_alt_graph(self) -> Self {
        let stands_for_alt_graph = self.is_ctrl && self.is_alt;
        Self {
            is_ctrl: self.is_ctrl && !stands_for_alt_graph,
            is_alt: self.is_alt && !stands_for_alt_graph,
            ..self
        }
    }
}

/// What a US keyboard writes with Shift on the key that writes the punctuation `symbol`; `None` for anything else, a digit included, since layouts put digits and symbols on that row both ways round.
fn us_symbol_with_shift(symbol: char) -> Option<char> {
    Some(match symbol {
        '`' => '~',
        '-' => '_',
        '=' => '+',
        '[' => '{',
        ']' => '}',
        '\\' => '|',
        ';' => ':',
        '\'' => '"',
        ',' => '<',
        '.' => '>',
        '/' => '?',
        _ => return None,
    })
}

/// Whether the letter `c` is of the Latin script, with or without a mark, by the blocks Unicode keeps it in.
fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(
            c,
            '\u{aa}'..='\u{2af}' | '\u{1e00}'..='\u{1eff}' | '\u{2c60}'..='\u{2c7f}' | '\u{a722}'..='\u{a7ff}' | '\u{fb00}'..='\u{fb06}'
        )
}

#[cfg(test)]
#[path = "key_press.test.rs"]
mod tests;

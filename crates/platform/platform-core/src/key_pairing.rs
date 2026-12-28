//! [`KeyPairing`]: the key a release names, taken from the press the same physical key made.

use crate::{Key, KeyPress};

/// Remembers which [`Key`] each physical key produced as it went down, so its release names that key and not whatever the layout would make of it now.
///
/// A layout maps a physical key through the modifiers held at the moment it asks. With a level-three shift (`AltGr`) let go before the key it modified, the release maps to the key's plain level — `º` where the press was `\` — and anything that pairs releases with presses by [`Key`], as `key_held` does, keeps the `\` down for ever. The physical key is the one thing a press and its release always share, so a backend that has one (a keycode, a scancode, a DOM `code`) reports both halves through this and the pair stays a pair.
///
/// `C` is whatever the backend identifies a physical key by. A handful of keys are down at once, so the record is a short list rather than a map.
#[derive(Debug, Clone)]
pub struct KeyPairing<C> {
    down: Vec<(C, Key)>,
}

impl<C> Default for KeyPairing<C> {
    fn default() -> Self {
        Self { down: Vec::new() }
    }
}

impl<C: PartialEq> KeyPairing<C> {
    /// What to report for `code` going down as `press`.
    ///
    /// A repeat reports the key its hold began as: one hold is one key, whatever the modifiers have done since. A press of a key already down that is no repeat means its release never came, as a Mac never sends one for a key let go under Command, so the key it was is let go and the press is taken as it is.
    pub fn press(&mut self, code: C, press: KeyPress) -> PairedPress {
        let mut lost = None;
        let mut press = press;
        match self.down.iter_mut().find(|(down, _)| *down == code) {
            Some((_, first)) if press.is_repeat => press.key = first.clone(),
            Some((_, first)) => lost = Some(std::mem::replace(first, press.key.clone())),
            None => self.down.push((code, press.key.clone())),
        }
        PairedPress { lost, press }
    }

    /// The key to report for `code` coming up: what its press reported, or `key` — the layout's reading now, which may be no key at all — for a release whose press this never saw.
    pub fn release(&mut self, code: &C, key: Option<Key>) -> Option<Key> {
        match self.down.iter().position(|(down, _)| down == code) {
            Some(at) => Some(self.down.swap_remove(at).1),
            None => key,
        }
    }

    /// Lets go of every key down and gives them back to report as released, for a surface that keeps the keyboard while something keeps their releases from it.
    pub fn release_all(&mut self) -> Vec<Key> {
        self.down.drain(..).map(|(_, key)| key).collect()
    }

    /// Forgets every key down, for a surface that lost the keyboard: the releases for them will go to whoever has it now.
    pub fn clear(&mut self) {
        self.down.clear();
    }
}

/// What a key going down is reported as; see [`KeyPairing::press`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedPress {
    /// The key to report as released first, where the same physical key was down and its release never came.
    pub lost: Option<Key>,
    /// The press to report.
    pub press: KeyPress,
}

#[cfg(test)]
#[path = "key_pairing.test.rs"]
mod tests;

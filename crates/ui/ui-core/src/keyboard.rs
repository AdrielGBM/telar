//! The keyboard as state rather than as events.
//!
//! Widgets are written against events — a press arrives, a handler runs — and that is the right shape for a button. It is the wrong shape for two other questions that come up constantly:
//!
//! - *"was `Shift` down when that click happened?"* A pointer event carries no modifiers, and a bare `Shift` press produces no key event to have tracked, so the answer exists nowhere in the event stream.
//! - *"is `ArrowUp` held **right now**?"* Asked once per frame by anything that acts for as long as a key is down rather than at the moment it went down — a camera orbiting, a value stepping, a sprite walking.
//!
//! Both are answered by keeping the state as the events go past, which is what this does. The modifier half is fed by [`Event::ModifiersChanged`], which the platform layer re-sends on focus changes — so it stays right across the alt-tab-mid-chord case that reconstruction gets wrong.

use std::cell::RefCell;

use platform_core::{Chord, Event, Key, KeyPress, ModifiersState};
use rustc_hash::FxHashSet;
use ui_tree::Kept;

#[derive(Default)]
struct Keyboard {
    modifiers: ModifiersState,
    held: FxHashSet<Key>,
    pressed: FxHashSet<Key>,
    dispatched: Option<KeyPress>,
    /// The keys held that a field typed, which a tool is never told.
    withheld: Kept<RefCell<FxHashSet<Key>>>,
}

reactive_core::dropless_thread_local! {
    static KEYBOARD: released Keyboard = Keyboard::default();
}

/// Records what `event` says about the keyboard. The runner calls this for every event before dispatch.
pub fn observe(event: &Event) {
    if matches!(event, Event::KeyPressed(_)) {
        crate::link::reader_moved();
    }
    KEYBOARD.with(|k| {
        let mut k = k.borrow_mut();
        k.dispatched = match event {
            Event::KeyPressed(press) => Some(press.clone()),
            _ => None,
        };
        match event {
            Event::ModifiersChanged { modifiers } => k.modifiers = *modifiers,
            Event::KeyPressed(press) => {
                k.modifiers = press.modifiers;
                k.held.insert(press.key.clone());
                if !press.is_repeat {
                    k.pressed.insert(press.key.clone());
                    k.withheld.read(|withheld| {
                        withheld.borrow_mut().remove(&press.key);
                    });
                }
            }
            Event::KeyReleased { key, modifiers } => {
                k.modifiers = *modifiers;
                k.held.remove(key);
                k.withheld.read(|withheld| {
                    withheld.borrow_mut().remove(key);
                });
            }
            // A window that loses focus never sends the releases for what was held, and letting them rot would leave whatever they drive running.
            Event::FocusChanged { is_focused: false } => {
                k.held.clear();
                k.withheld.read(|withheld| withheld.borrow_mut().clear());
                k.pressed.clear();
                k.modifiers = ModifiersState::default();
            }
            _ => {}
        }
    });
}

/// Forgets the presses that belong to the frame just finished. The runner calls this once per frame, after dispatch, so [`key_pressed`] answers for exactly one frame.
pub fn end_frame() {
    KEYBOARD.with(|k| {
        let mut k = k.borrow_mut();
        k.pressed.clear();
        k.dispatched = None;
    });
}

/// The modifier keys held right now.
///
/// Authoritative rather than reconstructed: it comes from the platform's own reading, including the one it re-sends when the window regains focus. Read it inside a pointer handler to tell a plain click from a `Shift`-click.
pub fn modifiers() -> ModifiersState {
    KEYBOARD.with(|k| k.borrow().modifiers)
}

/// Whether `key` is down right now, however long it has been down.
///
/// A release lets go of the key its press reported, which the backend pairs by physical key ([`platform_core::KeyPairing`]), so a `\` typed through `AltGr` comes up with its key even when `AltGr` came up first. Losing the window's focus lets go of everything.
pub fn key_held(key: &Key) -> bool {
    KEYBOARD.with(|k| k.borrow().held.contains(key))
}

/// The key press being dispatched, with everything the platform said of it; `None` while anything else is.
///
/// What a table of shortcuts matches its chords against, with [`KeyPress::first_match`]; a control that answers one asks [`chord_pressed`].
pub fn peek_key_press() -> Option<KeyPress> {
    KEYBOARD.with(|k| k.borrow().dispatched.clone())
}

/// Whether the key press being dispatched is `chord` under the active surface's keyboard convention, as [`Chord::matches`] reads it.
pub fn chord_pressed(chord: &Chord) -> bool {
    peek_key_press()
        .is_some_and(|press| chord.matches(&press, platform_core::keyboard_convention()))
}

/// Which of `letters` `press` is with the primary modifier alone held, under the active surface's keyboard convention.
pub(crate) fn letter_with_primary(press: &KeyPress, letters: &[char]) -> Option<char> {
    let chords = letters
        .iter()
        .map(|&letter| (Chord::new(Key::Char(letter)).with_primary(), letter));
    press.first_match(chords, platform_core::keyboard_convention())
}

/// Keeps `key`, which a field typed, from being told to a tool until it is pressed anew.
pub(crate) fn withhold(key: &Key) {
    KEYBOARD.with(|k| {
        k.borrow().withheld.read(|withheld| {
            withheld.borrow_mut().insert(key.clone());
        });
    });
}

/// Whether a field typed `key` as it was last pressed.
pub(crate) fn is_withheld(key: &Key) -> bool {
    let mut is_withheld = false;
    KEYBOARD.with(|k| {
        k.borrow()
            .withheld
            .read(|withheld| is_withheld = withheld.borrow().contains(key));
    });
    is_withheld
}

/// The keys held right now, as a tool may be told of them. See [`peek_held_keys`].
#[cfg(feature = "panels")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeldKeys {
    /// The modifiers.
    pub modifiers: ModifiersState,
    /// The others, in no order, but for those a field typed.
    pub keys: Vec<Key>,
    /// How many of those a field typed.
    pub withheld: usize,
}

/// The keys held right now.
#[cfg(feature = "panels")]
pub fn peek_held_keys() -> HeldKeys {
    KEYBOARD.with(|k| {
        let k = k.borrow();
        let mut told = HeldKeys {
            modifiers: k.modifiers,
            ..HeldKeys::default()
        };
        k.withheld.read(|withheld| {
            let withheld = withheld.borrow();
            let (typed, keys) = k
                .held
                .iter()
                .cloned()
                .partition(|key| withheld.contains(key));
            let typed: Vec<Key> = typed;
            told.keys = keys;
            told.withheld = typed.len();
        });
        told
    })
}

/// Whether `key` went down during this frame. False for a key the OS is repeating, which is what makes it the one to drive a once-per-press action while [`key_held`] drives a continuous one.
pub fn key_pressed(key: &Key) -> bool {
    KEYBOARD.with(|k| k.borrow().pressed.contains(key))
}

/// Drops all keyboard state; parallels the other per-tree resets on teardown and hot reload.
pub fn reset() {
    KEYBOARD.with(|k| *k.borrow_mut() = Keyboard::default());
}

#[cfg(test)]
#[path = "keyboard.test.rs"]
mod tests;

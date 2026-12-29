//! The sequence of chords a surface is in the middle of: what was pressed of it so far, and how long the next chord is waited for.

use std::time::Duration;

use platform_core::{Event, Key, KeyReading, KeySequence};
use reactive_core::{RwSignal, Timer, run_after, signal};

/// How long a surface waits for the next chord of a sequence until [`set_sequence_timeout`] says otherwise.
const TIMEOUT: Duration = Duration::from_secs(1);

struct Pending {
    pressed: Vec<KeyReading>,
    /// Ends the sequence as it comes due, `None` where nothing does.
    _wait: Option<Timer>,
}

/// The key a sequence took last, whose repeats are its own until it comes up: typing them would leave in a field what was a shortcut.
struct Taken {
    key: Key,
    after: Vec<KeyReading>,
}

struct PendingKeys {
    pending: Option<Pending>,
    taken: Option<Taken>,
    shown: RwSignal<Option<KeySequence>>,
    timeout: RwSignal<Option<Duration>>,
}

impl PendingKeys {
    fn new() -> Self {
        Self {
            pending: None,
            taken: None,
            shown: signal(None),
            timeout: signal(Some(TIMEOUT)),
        }
    }
}

reactive_core::surface_local! {
    /// The sequence the active surface is in the middle of.
    slot PENDING_KEYS: PendingKeys = PendingKeys::new();
    access with_pending_keys, with_pending_keys_ref;
    context PendingKeysContext;
}

/// The chords pressed so far of the [sequence](KeySequence) the active surface waits for the rest of, read reactively: `Mod+K` between the two steps of `Mod+K S`, `None` when it waits for none.
pub fn use_pending_keys() -> Option<KeySequence> {
    with_pending_keys_ref(|keys| keys.shown).get()
}

/// How long the active surface waits for the next chord of a sequence, read reactively. See [`set_sequence_timeout`].
pub fn use_sequence_timeout() -> Option<Duration> {
    with_pending_keys_ref(|keys| keys.timeout).get()
}

/// Sets how long the active surface waits for each next chord of a sequence, a second until this is called; `None` waits until a key, a press of the pointer or a move of the focus ends it, for a person who needs longer than any time an application could guess.
pub fn set_sequence_timeout(timeout: Option<Duration>) {
    with_pending_keys_ref(|keys| keys.timeout).set_if_changed(timeout);
}

/// What was pressed of the sequence the active surface is in the middle of; `None` when it is in none.
pub(crate) fn pressed() -> Option<Vec<KeyReading>> {
    with_pending_keys_ref(|keys| Some(keys.pending.as_ref()?.pressed.clone()))
}

/// Whether the active surface is in the middle of a sequence.
pub(crate) fn is_pending() -> bool {
    with_pending_keys_ref(|keys| keys.pending.is_some())
}

/// What had been pressed as a sequence took `key`, while `key` has not come up since.
pub(crate) fn taken_after(key: &Key) -> Option<Vec<KeyReading>> {
    with_pending_keys_ref(|keys| {
        let taken = keys.taken.as_ref().filter(|taken| taken.key == *key)?;
        Some(taken.after.clone())
    })
}

/// Notes that a sequence took `key` once `after` had been pressed.
pub(crate) fn take(key: &Key, after: Vec<KeyReading>) {
    let key = key.clone();
    with_pending_keys(|keys| keys.taken = Some(Taken { key, after }));
}

/// Waits for the chord that follows `pressed`, shown as `so_far`.
pub(crate) fn wait_after(pressed: Vec<KeyReading>, so_far: KeySequence) {
    let timeout = with_pending_keys_ref(|keys| keys.timeout).peek();
    let pending = Pending {
        pressed,
        _wait: timeout.map(|timeout| run_after(timeout, end)),
    };
    let (shown, ended) = with_pending_keys(|keys| (keys.shown, keys.pending.replace(pending)));
    drop(ended);
    shown.set(Some(so_far));
}

/// Ends the sequence the active surface is in the middle of, running nothing.
pub(crate) fn end() {
    let (shown, ended) = with_pending_keys(|keys| (keys.shown, keys.pending.take()));
    if ended.is_some() {
        shown.set(None);
    }
}

/// Ends the sequence on what leaves it behind: a press of the pointer, or the window losing the keyboard. Forgets the key it took once that comes up.
pub(crate) fn follow(event: &Event) {
    match event {
        Event::PointerPressed { .. } => end(),
        Event::FocusChanged { is_focused: false } => {
            end();
            with_pending_keys(|keys| keys.taken = None);
        }
        Event::KeyReleased { key, .. } => with_pending_keys(|keys| {
            if keys.taken.as_ref().is_some_and(|taken| taken.key == *key) {
                keys.taken = None;
            }
        }),
        Event::KeyPressed(press) if !press.is_repeat => {
            with_pending_keys(|keys| keys.taken = None);
        }
        _ => {}
    }
}

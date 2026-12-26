//! [`effect`]: a closure re-run whenever a signal it read changes.

use crate::runtime;

/// Runs `f` now, and again whenever a signal it read changes, for as long as the owner active at this call lives: disposing that owner stops it. To stop an effect on its own, run it inside an [`owner_scope`](crate::owner_scope) and dispose that scope.
///
/// An effect that writes a signal it read runs again, whatever it wrote: `level.set(level.get().min(10))`, or sorting a list in place, never settles, even once the value stays the same, and the flush panics as endless. Write only when there is something to change, `if level.get() > 10 { level.set(10) }`, or read with [`peek`](crate::RwSignal::peek) what the effect is not to follow.
#[cfg_attr(debug_assertions, track_caller)]
pub fn effect(f: impl Fn() + 'static) {
    let id = runtime::register_effect(Box::new(f));
    runtime::run_effect(id);
}

/// Runs `f` without following what it reads: inside an effect or a view, a value read once on purpose.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    runtime::untracked(f)
}

/// Runs `f` outside any effect, answering what it returned and whether it read any signal on the way: whether the value has to be worked out again when what it read changes, or never can change.
pub fn reads_state<R>(f: impl FnOnce() -> R) -> (R, bool) {
    runtime::reads_state(f)
}

/// What `f` works out when nothing it read can ever change it, and `None` when it read state: the value is let go, for whoever asked works it out again each time it is needed. What it read is nobody else's to follow, so it counts for no [`reads_state`] around it.
pub fn without_state<R>(f: impl FnOnce() -> R) -> Option<R> {
    let (value, read) = runtime::untracked(|| runtime::reads_state(f));
    (!read).then_some(value)
}

#[cfg(test)]
#[path = "effect.test.rs"]
mod tests;

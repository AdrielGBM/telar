//! What crosses to a host sharing the keyboard: which keys the app keeps from it.

use semantics_core::ConsumedKeys;

/// The attribute a document backend writes a focusable box's consumed keys to, and the attribute its platform reads them from inside the key listener, where waiting a frame for the app would be too late to keep the host's default action from running.
pub const CONSUMED_KEYS_ATTRIBUTE: &str = "data-telar-keys";

/// The attribute a document backend writes a focusable box's identity to, so a focus move the host made on its own can be reported as the box it landed on.
pub const FOCUS_BOX_ATTRIBUTE: &str = "data-telar-focus";

/// What an application keeps from the host it shares the keyboard with, as it reports after every frame through [`Window::set_consumed_keys`](crate::Window::set_consumed_keys).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceConsumedKeys {
    /// The keys and chords the focused control keeps for itself, for a platform that cannot ask the focused control before it decides about a key.
    pub focused: ConsumedKeys,
    /// The keys and chords the application's shortcut tables answer wherever focus is.
    pub commands: ConsumedKeys,
}

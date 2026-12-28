//! The [`KeyboardConvention`] of each surface: which platform's keyboard its shortcuts are shown and matched for.

use semantics_core::KeyboardConvention;

reactive_local::surface_local! {
    /// The keyboard convention of one surface.
    slot KEYBOARD: KeyboardConvention = KeyboardConvention::native();
    access with_keyboard, with_keyboard_ref;
    context KeyboardConventionContext;
}

/// The convention shortcuts are shown and matched in on the active surface: the one its platform reported, [`KeyboardConvention::native`] until one is set.
pub fn keyboard_convention() -> KeyboardConvention {
    with_keyboard_ref(|convention| *convention)
}

/// Sets the convention of the active surface, as whatever hosts it puts the surface on its platform's conventions.
pub fn set_keyboard_convention(convention: KeyboardConvention) {
    with_keyboard(|current| *current = convention);
}

#[cfg(test)]
#[path = "keyboard_convention.test.rs"]
mod tests;

//! Where the field that holds the keyboard has its caret, for the platform to hand to the input method composing into it.

use platform_core::ImeTarget;

/// The caret of the field that holds the keyboard, where the surface shows it, or `None` while no field does. Read without subscribing, once a frame has drawn the field: a runner hands it to [`Window::set_ime_target`](platform_core::Window::set_ime_target) whenever it changes.
pub fn peek_ime_target() -> Option<ImeTarget> {
    let (node, source) = crate::focus::focused_ime_target()?;
    let local = source()?;
    let caret = crate::input_region::surface_rect(node, local.caret)?;
    Some(ImeTarget { caret, ..local })
}

#[cfg(test)]
#[path = "ime_target.test.rs"]
mod tests;

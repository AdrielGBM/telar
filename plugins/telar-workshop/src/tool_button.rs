//! [`tool_button`]: the button the workshop's own chrome is drawn with.

use telar::{LayoutError, LayoutItem, Reactive, Tone, Variant};
use telar_components::{ButtonProps, button};

/// A button of the workshop's chrome: ghost, in the ink of the panel it sits on, so it reads as part of the chrome and never as a call to act on the preview. Every other prop is the caller's.
pub(crate) fn tool_button(props: ButtonProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    button(ButtonProps {
        variant: Variant::Ghost,
        tone: Reactive::default_to(|| Tone::Ink),
        ..props
    })
}

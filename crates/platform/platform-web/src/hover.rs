//! Whether the page's primary pointer can hover, as the `hover` media feature answers it.

use platform_core::PointerHover;

/// The query whose `change` event reports the primary pointer gaining or losing hover, as a mouse is plugged into a tablet.
pub const HOVER_QUERY: &str = "(hover: hover)";

/// Whether the page's primary pointer can hover now.
pub fn read() -> PointerHover {
    hover_of(crate::preferences::matches(HOVER_QUERY))
}

/// What the `hover` query answered as a [`PointerHover`]: a browser that does not know the feature is taken to be pointed at with a mouse.
pub fn hover_of(answer: Option<bool>) -> PointerHover {
    match answer {
        Some(false) => PointerHover::Unavailable,
        Some(true) | None => PointerHover::Available,
    }
}

//! The bar over the workshop, and who frames the window it stands in.

telar::rsx_modules!();

use telar_devtools::WORKBENCH_GRID;

const HEIGHT: f32 = 40.0;
const GAP: f32 = WORKBENCH_GRID * 2.0;
/// The widest the command menu's trigger grows, in a window with room to spare.
pub(crate) const FIND_WIDTH: f32 = WORKBENCH_GRID * 60.0;

/// Who frames the window the workshop is shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    /// A desktop window without decorations, framed by the workshop: the top bar moves and maximizes it and holds its controls, and its borders resize it.
    Own,
    /// A browser page or a phone's screen, framed by whatever it is shown in.
    Host,
}

impl Frame {
    pub(crate) const CURRENT: Self = if cfg!(any(target_arch = "wasm32", target_os = "android")) {
        Self::Host
    } else {
        Self::Own
    };
}

#[cfg(test)]
#[path = "top_bar.test.rs"]
mod tests;

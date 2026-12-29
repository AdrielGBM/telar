//! Where a panel stands: floating while the surface is wide, beside the control it opened from or, for a dialog, centered over the page, and while it is narrow on a sheet, a drawer's panel pinned below over a scrim. [`Presentation::now`] says which for every `popover`, `select`, `color_input`, `menu`, `context_menu`, submenu and held `hover_card` alike, and for a `dialog` that becomes a drawer when narrow, and [`standing`](crate::shared::standing) moves a panel that is open from one to the other as the surface crosses the theme's `breakpoint_narrow`.

use telar::{use_context, use_surface_width, use_theme_tokens};

/// How a panel stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Presentation {
    /// Floating over the page: beside the control it opened from, or centered, as a dialog is.
    Floating,
    /// On a sheet pinned to the bottom of the window.
    Sheet,
}

impl Presentation {
    /// How a panel that follows the surface's width stands now: on a sheet while the surface is narrower than the theme's `breakpoint_narrow`, else floating. Read reactively, so a panel open as the surface is resized across it changes its stand.
    pub(crate) fn now() -> Self {
        match use_surface_width() < use_theme_tokens().breakpoint_narrow() {
            true => Self::Sheet,
            false => Self::Floating,
        }
    }
}

/// What a control built inside a panel opened from a control finds in force: it may come to stand on a sheet, where it takes the sheet's whole width.
#[derive(Clone, Copy, telar::Context)]
pub(crate) struct OnPanel;

/// Whether a control built here stands on a sheet now, where it takes the sheet's whole width rather than the width it prefers. Asks once, as it is called, whether it is inside a panel, and then follows the surface reactively, as the panel moves between its sheet and beside its control.
pub(crate) fn filling() -> impl Fn() -> bool + Clone + 'static {
    let on_panel = use_context::<OnPanel>().is_some();
    move || on_panel && Presentation::now() == Presentation::Sheet
}

/// Where the scrim behind a panel standing as the surface says dims the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scrim {
    /// Only behind the sheet: a panel floating beside its control leaves the page as it is.
    OnSheet,
    /// Nowhere: a panel beside a page still in use, on its sheet too.
    Never,
    /// Behind the panel in either form: a dialog dims the page centered over it as it does on its sheet.
    Always,
}

#[cfg(test)]
#[path = "sheet.test.rs"]
mod tests;

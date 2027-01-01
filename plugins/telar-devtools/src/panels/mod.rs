//! The inspection panels the overlay and the workshop both mount over an [`Inspection`](crate::Inspection): the component inspector with its box model, the accessibility tree with what the checks found, the toggles for the outline and the measure, and the marks they draw over what is inspected. Beside them, the state panel shows through [`Panels`](crate::Panels) what plugins and the application hold that is on no screen.
//!
//! Each is built in the workbench theme from `telar-components` widgets and reads nothing but what it is given, so a host places them wherever its chrome has room.

telar::rsx_modules!();

mod accessibility;
mod inspector;
mod marks;
mod told;
mod tree_menu;

pub use accessibility_panel::{AccessibilityPanelProps, accessibility_panel};
pub use inspection_marks::{InspectionMarksProps, inspection_marks};
pub use inspection_toggles::{InspectionTogglesProps, inspection_toggles};
pub use inspector_panel::{InspectorPanelProps, inspector_panel};
pub use state_panel::{StatePanelProps, state_panel};

pub(crate) use accessibility::{READER_ROW, VIOLATIONS_ROW};

use telar::{RwSignal, on_cleanup};

/// Counts a panel in `mounted` for as long as the scope building it lives.
fn count_mounted(mounted: RwSignal<u32>) {
    mounted.update(|count| *count += 1);
    on_cleanup(move || mounted.update(|count| *count = count.saturating_sub(1)));
}

/// A number as a measurement reads: whole where it is whole, one decimal where it is not.
pub(crate) fn number(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

#[cfg(test)]
#[path = "panels.test.rs"]
mod tests;

#[cfg(test)]
#[path = "state_panel.test.rs"]
mod state_panel_tests;

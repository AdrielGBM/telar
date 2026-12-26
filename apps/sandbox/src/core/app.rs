//! The guide's root: the sections read, kept across a hot reload and followed by the address, inside the shell.

use crate::core::contents::{Guide, Section};
use crate::core::shell::{ShellProps, shell};
use crate::core::theme::theme;
use telar::{App, Children, Color, LayoutItem, hot_signal, reset_layout_runtime};
use telar_navigate::Navigator;

/// The guide's root component.
pub struct SandboxRoot;

impl App for SandboxRoot {
    fn root(&self) -> Box<dyn LayoutItem> {
        reset_layout_runtime();
        let read = hot_signal("sandbox::sections", vec![Section::Flex]);
        let guide = Navigator::from_signal(read, Section::Flex).follow_location();
        Children::one(move || shell(ShellProps::props().guide(guide).build()))
            .build_with(Guide(guide))
            .expect("the shell builds")
            .remove(0)
    }

    fn clear_color(&self) -> Option<Color> {
        Some(theme().background)
    }
}

#[cfg(test)]
#[path = "app.test.rs"]
mod tests;

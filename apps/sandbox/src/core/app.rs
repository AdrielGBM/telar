//! The guide's root: the section being read, kept across a hot reload, inside the shell.

use crate::core::contents::Section;
use crate::core::shell::{ShellProps, shell};
use crate::core::theme::theme;
use telar::{App, Color, LayoutItem, hot_signal, reset_layout_runtime};

/// The guide's root component.
pub struct SandboxRoot;

impl App for SandboxRoot {
    fn root(&self) -> Box<dyn LayoutItem> {
        reset_layout_runtime();
        let chosen = hot_signal("sandbox::section", Some(Section::Flex));
        shell(ShellProps::props().chosen(chosen).build()).expect("the shell builds")
    }

    fn clear_color(&self) -> Option<Color> {
        Some(theme().background)
    }
}

#[cfg(test)]
#[path = "app.test.rs"]
mod tests;

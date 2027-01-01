//! The snippets that show, in a panel with nothing to show, how a preview fills it.

use telar_components::CodeLanguage;

/// A snippet showing how a preview fills the panel, captioned with the language it is written in.
#[derive(Clone, Copy)]
pub(crate) struct Example {
    pub(crate) language: Snippet,
    pub(crate) code: &'static str,
}

/// The languages a preview is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Snippet {
    Rust,
    Rsx,
}

impl Snippet {
    pub(crate) fn caption(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Rsx => ".rsx",
        }
    }

    pub(crate) fn code(self) -> CodeLanguage {
        match self {
            Self::Rust => CodeLanguage::Rust,
            Self::Rsx => CodeLanguage::Rsx,
        }
    }
}

#[cfg(test)]
#[path = "empty_state.test.rs"]
mod tests;

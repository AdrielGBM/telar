//! [`BuildReport`]: why a rebuild `cargo telar dev` made did not compile, as the running app is told it.
//!
//! Structured rather than the compiler's text, so the app can show one error at a time, point at the line and columns of the `.rsx` it came from and open it there, while the text stays for whoever wants the compiler's own words.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// A rebuild that did not compile: each error the compiler gave, in the order it gave them, and its whole output as text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildReport {
    /// Each error, in the order the compiler gave them; empty when only [`text`](Self::text) describes the failure.
    pub errors: Vec<BuildError>,
    /// The compiler's output as a terminal shows it, without its colors.
    pub text: String,
}

impl BuildReport {
    /// A report with no error to point at: a failure only text describes.
    pub fn from_text(text: impl Into<String>) -> Self {
        Self {
            errors: Vec::new(),
            text: text.into(),
        }
    }
}

/// One error the compiler gave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildError {
    /// The compiler's message for the error.
    pub message: String,
    /// Where it is, in the file a person wrote: the `.rsx` for code generated from one. `None` for an error about no file, such as a crate that could not be found.
    pub at: Option<SourceSpot>,
    /// The lines around it, as the file reads now.
    pub excerpt: Option<SourceExcerpt>,
    /// What the compiler added under it, in its order.
    pub notes: Vec<BuildNote>,
}

/// A place in a source file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSpot {
    /// The file as the workspace names it, relative to its root where it is inside it.
    pub file: String,
    /// 1-based.
    pub line: u32,
    /// The characters of the line it is about, counted from 1, the end not included. `None` where the columns cannot be trusted, as on a line the transpiler rewrote.
    pub columns: Option<Range<u32>>,
}

/// Consecutive lines of a source file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceExcerpt {
    /// The 1-based number of the first of them.
    pub first_line: u32,
    /// The lines, without their line endings.
    pub lines: Vec<String>,
}

/// A line the compiler hung off an error: a `help` that often says what to do about it, or a `note`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildNote {
    /// Whether it is a help or a note.
    pub kind: NoteKind,
    /// What the compiler said.
    pub message: String,
}

/// What a [`BuildNote`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteKind {
    /// Advice, often what to do about the error.
    Help,
    /// Context about the error.
    Note,
}

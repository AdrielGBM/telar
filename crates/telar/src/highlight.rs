//! What tells the parts of a source shown on screen apart. The classification of a `.rsx` or Rust source that colors it, as `telar-parser` gives it to the editor, republished for a plugin that shows code: a reading that goes on from any place an earlier one told, so a source that changes is read again from the last place before the change.

use std::ops::Range;

pub use telar_macros::rsx_source;
pub use telar_parser::{SyntaxKind, SyntaxStep, read_rsx, read_rust};

/// A `.rsx` file of an application as text, for a guide that shows the source of what it draws. [`rsx_source!`] reads one as the application compiles.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RsxSource {
    /// The file, as written.
    pub text: &'static str,
    /// The bytes of [`text`](Self::text) where the markup names a handle bare, handing it on or writing to it, with no `$` for [`read_rsx`] to tell it by.
    pub handles: &'static [Range<usize>],
}

impl RsxSource {
    /// `text`, whose markup names a handle at each of `handles`.
    pub const fn new(text: &'static str, handles: &'static [Range<usize>]) -> Self {
        Self { text, handles }
    }
}

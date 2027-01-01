//! Canonical formatter for `.rsx` documents.
//!
//! A `.rsx` file is reformatted section by section:
//! - `[logic]` runs through `rustfmt`, so imports get reordered and long statements wrap exactly like a `.rs` file. The zone is statement-level Rust (`let` bindings live at its top level), which is not a valid item on its own, so it is wrapped in a synthetic `fn { ... }` before formatting and unwrapped afterwards. The inline default of a prop, `name: Type = expr`, is no Rust: it is formatted on its own, as the `let` it reads like, and put back.
//! - `[style]` and `[view]` are re-emitted from the parsed AST in a canonical shape: 4-space indentation, single-space token separators, and one blank line between style classes.
//! - The preview sections are re-emitted the same way: a `[previews]` header keeps its prose verbatim, a `[preview]` body is formatted like `[view]`, and a `[play]` zone runs through `rustfmt` like `[logic]`.
//!
//! A zone `rustfmt` does not take keeps its text, and [`Formatted::left`] says which and why.
//!
//! Formatting is whole-document: the parsed AST is re-serialized and the backend returns it as a single replacement edit, so it never has to map edits back through the section line offsets.

mod logic;
mod rustfmt;
mod style;
mod view;

use std::fmt;

use telar_parser::{ParseError, Section, header_section, parse, with_plain_code};

pub use rustfmt::rustfmt_stdin;

use logic::format_rust_zone;
use style::format_style_section;
use view::{format_named_view, format_preview_section, format_previews_meta, format_view_section};

const INDENT: &str = "    ";

/// A `.rsx` document as [`format_document`] writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatted {
    /// The whole document.
    pub source: String,
    /// The zones of Rust in it that kept the text they had, in order.
    pub left: Vec<LeftZone>,
}

/// A zone of Rust that could not be formatted, so it was left as it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftZone {
    /// Its header: `[logic]` or `[play]`.
    pub header: &'static str,
    /// The 1-based line of the source its Rust starts on.
    pub line: usize,
    /// Why, in the words of `rustfmt` where it is the one that refused it.
    pub reason: String,
}

impl fmt::Display for LeftZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the `{}` at line {} is left as it was written: {}",
            self.header, self.line, self.reason
        )
    }
}

/// Formats a whole `.rsx` document, or answers why it does not parse. The Rust in the braces of a text is written plain first where it was escaped, which is the one thing the parser refuses that this rewrites.
pub fn format_document(source: &str) -> Result<Formatted, ParseError> {
    let source = &*with_plain_code(source);
    let doc = parse(source)?;
    let mut left = Vec::new();
    let present = present_sections(source);

    let mut sections: Vec<String> = Vec::new();

    if present.contains(&Section::Logic) || !doc.logic.source.trim().is_empty() {
        sections.push(format_rust_zone(
            "[logic]",
            &doc.logic.source,
            doc.logic.start_line,
            &mut left,
        ));
    }
    if present.contains(&Section::Style)
        || !doc.style.classes.is_empty()
        || !doc.style.imports.is_empty()
    {
        sections.push(format_style_section(&doc));
    }
    if present.contains(&Section::View) || !doc.view.nodes.is_empty() {
        sections.push(format_view_section(&doc.view.nodes));
    }
    for view in &doc.named_views {
        sections.push(format_named_view(view));
    }
    if let Some(meta) = &doc.previews_meta {
        sections.push(format_previews_meta(meta));
    }
    for preview in &doc.previews {
        sections.push(format_preview_section(preview, &mut left));
    }

    let mut source = sections.join("\n\n");
    if !source.is_empty() {
        source.push('\n');
    }
    Ok(Formatted { source, left })
}

/// Returns the section headers present in `source`, in order of first appearance, so empty-but-declared sections are preserved by the formatter.
fn present_sections(source: &str) -> Vec<Section> {
    let mut present = Vec::new();
    for line in source.lines() {
        if let Some(section) = header_section(line.trim())
            && !present.contains(&section)
        {
            present.push(section);
        }
    }
    present
}

#[cfg(test)]
#[path = "format.test.rs"]
mod tests;

#[cfg(test)]
#[path = "format.model.test.rs"]
mod model_tests;

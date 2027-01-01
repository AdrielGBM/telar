//! Hand-written parser for `.rsx` source files (Proposal 4 syntax).
//!
//! A `.rsx` file has three sections:
//! - a leading **logic** zone of verbatim Rust (a `pub struct Props` here declares the component's props),
//! - a `[style]` section of style classes,
//! - a `[view]` section describing an indentation-based node tree.
//!
//! Previews follow: an optional `[previews "Group/Title" …]` meta section with a prose body, then `[preview "Name" signals(…) …]` variants, each optionally followed by a `[play]` zone of verbatim Rust. A `*.preview.rsx` file holds only these, with no `[view]`.
//!
//! [`parse`] turns the source into an [`RsxDocument`] AST consumed by the transpiler.
//!
//! # An attribute's value
//!
//! Two rules, and no exceptions to them:
//!
//! - **`key:value`** is one token. Parentheses may nest inside it, so `fill:chip(a, b)` and `fill:linear(horizontal, a, b)` read whole; a space at depth 0 ends the value.
//! - **`key(…)`** is anything that needs a space: `cols(240 1fr)`, `stroke_width(0 0 1 0)`, `transition(fill 250ms ease_out)`, `drag_button(secondary auxiliary)`.
//!
//! # A string and the Rust in its braces
//!
//! A quoted string is words and, in each `{…}`, Rust written as it is anywhere else: `text "Hello {names.join(", ")}"`. It begins and ends on one line. One reader finds where it ends and what is Rust in it, and [`QuotedText`] is what it read. [`with_plain_code`] is what a formatter runs first, to write plain the code an older file escaped.
//!
//! The parser records *which of the five forms* it read — bare, quoted, `t"…"` for a lookup, a closure, a parenthesized spec — in [`Value`], and does not learn what any of them mean. Meaning belongs to the key schema in `telar-transpiler`'s `registry`, which also holds the closed keyword sets: a value outside one is a build error on the attribute's own line rather than a property silently dropped.
//!
//! A value's form is settled here, once, so the transpiler, the analyzer and the formatter never re-derive it from the text and cannot disagree about it.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod ast;
mod error;
mod highlight;
mod lexer;
mod literal;
mod parser;
mod text;

pub use ast::*;
pub use error::ParseError;
pub use highlight::{
    Highlight, SyntaxKind, SyntaxStep, highlight_rsx, highlight_rust, read_rsx, read_rust,
};
pub use lexer::{
    Section, find_section_at, header_section, is_named_view_header, is_preview_header,
    is_previews_header, line_sections, section_opened_by,
};
pub use literal::{comment_end, literal_end};
pub use parser::{
    ARM_ARROW_REFUSED, ControlFlowKeyword, LinePart, NamedViewHeader, clause_words,
    continued_element_line, continues_element, line_parts, match_arm_lines, parse_for_header,
    parse_named_view_header, split_arm_arrow, with_plain_code,
};
pub use text::ESCAPED_CODE_REFUSED;

/// Parses `.rsx` source text into an [`RsxDocument`].
pub fn parse(source: &str) -> Result<RsxDocument, ParseError> {
    parser::Parser::new(source).parse()
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;

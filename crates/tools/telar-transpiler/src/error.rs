//! What the transpiler reports, and the `.rsx` line it points at.

use telar_parser::ParseError;

#[derive(Debug, thiserror::Error)]
/// What the transpiler refused, and where.
pub enum TranspileError {
    #[error("rsx parse error: {0}")]
    /// The `.rsx` did not parse; the parser's error carries the line.
    Parse(#[from] ParseError),
    #[error("rsx codegen error: {0}")]
    /// The `.rsx` parsed but cannot be generated as Rust; the message says why.
    Codegen(String),
    /// The file's name has no spelling in the Rust it would be generated as.
    #[error("{0}")]
    Unnamed(#[from] telar_project::NotUtf8Path),
}

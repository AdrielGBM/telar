//! What the parser reports, and where in the `.rsx` it happened.

#[derive(Debug, thiserror::Error)]
#[error("rsx parse error at line {line}: {message}")]
/// What went wrong, and the `.rsx` line it happened on.
pub struct ParseError {
    /// What went wrong.
    pub message: String,
    /// 1-based `.rsx` line the error is reported on.
    pub line: usize,
}

//! What a diagnostic is here: a message, a severity and the `.rsx` span it points at.

use telar_parser::ParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// How bad a diagnostic is.
pub enum Severity {
    /// A problem that makes the document wrong.
    Error,
    /// A problem that leaves the document valid but suspect.
    Warning,
}

/// Source location of a [`Diagnostic`]: the 1-based line (matching the parser). The whole line is spanned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// The 1-based line number.
    pub line: usize,
}

impl Span {
    /// A span covering the whole of the given 1-based line.
    pub fn line(line: usize) -> Self {
        Self { line }
    }
}

#[derive(Debug, Clone)]
/// A message, a severity, and the `.rsx` line it points at.
pub struct Diagnostic {
    /// How bad the problem is.
    pub severity: Severity,
    /// The human-readable description of the problem.
    pub message: String,
    /// Where in the `.rsx` source the problem is.
    pub span: Span,
}

impl Diagnostic {
    /// A diagnostic of the given severity.
    pub fn new(severity: Severity, message: impl Into<String>, span: Span) -> Self {
        Self {
            severity,
            message: message.into(),
            span,
        }
    }

    /// A [`Severity::Error`] diagnostic.
    pub fn error(message: impl Into<String>, span: Span) -> Self {
        Self::new(Severity::Error, message, span)
    }

    /// A [`Severity::Warning`] diagnostic.
    pub fn warning(message: impl Into<String>, span: Span) -> Self {
        Self::new(Severity::Warning, message, span)
    }
}

impl From<&ParseError> for Diagnostic {
    fn from(err: &ParseError) -> Self {
        Diagnostic::error(err.message.clone(), Span::line(err.line))
    }
}

impl From<ParseError> for Diagnostic {
    fn from(err: ParseError) -> Self {
        Diagnostic::from(&err)
    }
}

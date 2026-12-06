//! What can go wrong laying a tree out.

#[derive(Debug, thiserror::Error)]
/// What can go wrong creating, mutating or computing a layout tree.
pub enum LayoutError {
    /// The layout engine refused the operation, or the node no longer exists; the message says which.
    #[error("layout error: {0}")]
    Engine(String),
}

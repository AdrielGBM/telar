//! What can go wrong laying a tree out.

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
/// What can go wrong creating, mutating or computing a layout tree.
pub enum LayoutError {
    /// The layout engine refused the operation, or the node no longer exists; the message says which.
    #[error("layout error: {0}")]
    Engine(String),
    /// A layout style declared something the node it was given to has nothing to apply it to, so it would have been dropped without a word: room inside a box that holds nothing, or how to place boxes on one that places none.
    #[error("`{declared}` does nothing on {on}: {instead}")]
    Idle {
        /// The builder of the style that declared it.
        declared: &'static str,
        /// The kind of node the style was given to.
        on: &'static str,
        /// What to write in its place.
        instead: &'static str,
    },
}

//! What a renderer reports when it cannot be built or cannot draw.

#[derive(Debug, thiserror::Error)]
/// A renderer could not be built, or could not draw a frame.
pub enum RendererError {
    /// The rendering surface could not be created.
    #[error("surface creation failed: {0}")]
    Surface(String),
    /// The rendering surface could not be resized.
    #[error("surface resize failed: {0}")]
    Resize(String),
    /// A finished frame could not be presented.
    #[error("frame present failed: {0}")]
    Present(String),
    /// The surface has nothing to draw into just now: it was resized under the frame, its window is out of sight, or the device behind it is still being opened.
    #[error("the surface is not available: {0}")]
    SurfaceUnavailable(String),
    /// Any other failure inside the backend.
    #[error("backend error: {0}")]
    Backend(String),
    /// The machine offers no GPU adapter the backend can draw with, as distinct from one that failed while opening.
    #[error("no suitable GPU adapter found")]
    NoAdapter,
}

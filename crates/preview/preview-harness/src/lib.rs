//! Testing previews, as `cargo telar test` does in the app it builds: each preview, and each cell of its matrix, mounted on a canvas of its own, played, checked for accessibility and compared against its snapshots, with a line printed for each and `report.json` written for the run.
//!
//! What a preview is, and how one is mounted and driven, is the caller's: a [`Runner`] asks it through [`Previewed`], the canvas that gives through [`PreviewCanvas`], and what one drew through [`CanvasFrame`].

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod previewed;
pub mod snapshot;
pub mod test_run;

pub use previewed::{CanvasFrame, DeclaredFaces, PreviewCanvas, PreviewCell, Previewed};
pub use test_run::Runner;

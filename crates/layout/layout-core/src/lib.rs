//! Flexbox and grid layout over a taffy tree, addressed by node id.
//!
//! Styles are written logically — `start`/`end` rather than left/right — and resolved against the active [`Direction`](i18n_core::Direction) when the tree is computed, so one build serves LTR and RTL.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod css;
mod engine;
mod error;
mod rooms;
mod sticky;
mod style;
mod track;
mod tree;

pub use css::Css;
pub use engine::{
    Displaced, HeldBox, LayoutEngine, MeasureFn, MeasureInput, Measured, NodeId, StackingLevel,
    StickyAnchor, Walked, changed_run,
};
pub use error::LayoutError;
pub use geometry_core::Axis;
pub use rooms::Rooms;
pub use style::{
    AlignItems, AvailableSpace, JustifyContent, LayoutStyle, Margin, Occupancy, SizeDimension,
};
pub use track::TemplateTrack;

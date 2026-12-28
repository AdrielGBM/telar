//! The widget tree: components, the render nodes they emit, and the reactive segments that keep a frame's command list up to date without re-rendering what did not change.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod component;
mod dev;
mod element;
mod overlay_dispatch;
mod render_node;
mod segment;
mod tree;
mod wheel;
mod wire;

pub use component::{Component, EventResult};
pub use dev::{BuildOutcome, DevAction, DevOverlay, OverlayResponse};
pub use element::{element_capture, set_element_capture};
pub use overlay_dispatch::{
    OverlayContext, OverlaySink, dispatch_overlays, drawn_by_overlays, pass_press_on,
    register_overlay, unregister_overlay,
};
pub use render_node::{NodeVec, RenderNode};
pub use segment::{Segment, SegmentNodeInfo, SegmentRoot};
pub use tree::ComponentList;
pub use wheel::{WheelContext, set_smooth_wheel, smooth_wheel};

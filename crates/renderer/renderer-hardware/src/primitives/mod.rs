//! One pipeline per primitive, plus the vertex and instance formats they share.

pub(crate) mod image;
pub(crate) mod layer;
pub(crate) mod line;
pub(crate) mod path;
pub(crate) mod rect;
pub(crate) mod text;

mod clip;
mod fill;
mod instance_pipeline;
mod pipeline;
mod viewport;

pub(crate) use clip::{CLIP_GROUP, Clip};
pub(crate) use fill::{EncodedFill, STOPS, encode_fill_style};
pub(crate) use instance_pipeline::{InstancePipeline, upload_instances};
pub(crate) use pipeline::{PassLayouts, create_render_pipeline};
pub(crate) use viewport::{Viewport, create_viewport_buffer};

/// The area an instance's quad covers, in the logical pixels its viewport maps: nothing it draws lands outside it.
pub(crate) trait PaintedArea {
    fn painted_area(&self) -> geometry_core::Rect;
}

fn area_of(dest_rect: [f32; 4]) -> geometry_core::Rect {
    let [x, y, width, height] = dest_rect;
    geometry_core::Rect::new(x, y, width, height)
}

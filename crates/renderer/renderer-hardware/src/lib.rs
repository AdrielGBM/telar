//! The wgpu backend: instanced pipelines per primitive, layers rendered into pooled textures, and a per-frame damage path that repaints only what changed.
//!
//! A frame drawn over part of the one before it shows what the same frame drawn from scratch shows. Neither shows a command exactly as written where a matrix asks for what this renderer does not draw:
//!
//! - A text is never turned or stretched. Under a matrix that does, it stays upright, starts where the matrix takes the corner of its box and is laid out at the size the matrix makes it on average, as [`Transform::scale`](geometry_core::Transform::scale) answers it.
//! - A picture fills the bounds of the box a matrix that turns or skews makes of its own.
//! - A line and the shadow of a path are as thick and as blurred along one axis as along the other, by that same average, under a matrix that stretches one more than the other.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

#[cfg(all(target_arch = "wasm32", target_feature = "atomics"))]
compile_error!(
    "telar-renderer-hardware enables wgpu's `fragile-send-sync-non-atomic-wasm`, which is only sound without wasm `atomics`; drop `+atomics` from the wasm target features"
);

mod blur;
mod caches;
mod composite;
mod config;
pub mod gpu;
mod pass;
mod primitives;
pub(crate) mod renderer;
#[cfg(feature = "testing")]
pub mod testing;

pub use config::HardwareRendererConfig;
pub use renderer::HardwareRenderer;

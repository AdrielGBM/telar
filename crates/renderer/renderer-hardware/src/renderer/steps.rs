//! Draw steps and the layer boundaries between them — what the command list becomes before it is executed.

use std::ops::Range;

use geometry_core::{Rect, Transform};
use renderer_core::{BackdropBlur, BlendMode, Raster};

use super::Attachment;
use crate::primitives::PaintedArea;
use crate::primitives::image::{ImageInstance, Wrap};

/// What a run of image quads must share to draw in one call: the texture, its filter and its addressing.
pub(super) type ImageBatchKey = (u64, Raster, Wrap);

/// A run of instances drawn by one call, and the area their quads cover.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Batch {
    pub(super) start: u32,
    pub(super) end: u32,
    pub(super) area: Rect,
}

impl Batch {
    fn of<I: PaintedArea>(instances: &[I], start: u32) -> Self {
        let area = instances[start as usize..]
            .iter()
            .map(PaintedArea::painted_area)
            .reduce(Rect::union)
            .expect("a batch is flushed only once it holds an instance");
        Self {
            start,
            end: instances.len() as u32,
            area,
        }
    }

    pub(super) fn instances(&self) -> Range<u32> {
        self.start..self.end
    }
}

// Recorded every frame, once per layer boundary; boxing `Boundary` would put a heap allocation on each of them in the hot path.
#[allow(clippy::large_enum_variant)]
pub(super) enum DrawStep {
    RectBatch(Batch),
    TextBatch(Batch),
    LineBatch(Batch),
    ImageBatch {
        batch: Batch,
        bind_group: wgpu::BindGroup,
        key: ImageBatchKey,
    },
    PathDraw {
        index_start: u32,
        index_end: u32,
    },
    SetScissor {
        rect: Option<Rect>,
    },
    // Binds the rounded clip later draws in this attachment are masked by, so a non-nested rounded `PushClip` masks corners in-shader instead of allocating a mini-layer.
    SetShaderClip {
        clip: wgpu::BindGroup,
    },
    // One payload, so `build_segments` can move it into a `Segment` rather than repacking it into a second set of variants that has to be kept identical.
    Boundary(Boundary),
    ShadowPlaceholder {
        op_index: usize,
    },
    CompositeShadow {
        bind_group: wgpu::BindGroup,
    },
}

// Built for every layer of every frame; boxing the `BeginLayer` views to shrink it would add two heap allocations per layer in the hot path.
#[allow(clippy::large_enum_variant)]
pub(super) enum Boundary {
    BeginLayer {
        msaa_texture: wgpu::Texture,
        msaa_view: wgpu::TextureView,
        resolve_texture: wgpu::Texture,
        resolve_view: wgpu::TextureView,
        viewport_bind_group: wgpu::BindGroup,
        attachment: Attachment,
        /// Its area already on the surface, in logical pixels.
        backdrop_blur: Option<BackdropBlur>,
    },
    EndLayerComposite {
        /// `None` for a mask source, which is kept rather than composited: the layer it applies to reads it.
        bind_group: Option<wgpu::BindGroup>,
        /// For a layer shown through a mask, the source it is shown through, bound at group 2.
        mask: Option<wgpu::BindGroup>,
        // `Some` when the resolved layer texture should be cached; `None` for layers that must not be (backdrop blur, round-clip).
        cache_hash: Option<u64>,
        // Applied during the composite blit so the layer respects parent clip rects. `None` is the full target.
        scissor: Option<Rect>,
        blend: BlendMode,
    },
    // Already cached, composited directly without a render pass.
    PrerenderedLayer {
        bind_group: wgpu::BindGroup,
        // Applied during the composite blit so the layer respects parent clip rects. `None` is the full target.
        scissor: Option<Rect>,
        blend: BlendMode,
    },
}

/// A mask source once it has been drawn, waiting for the layer it applies to.
pub(super) enum MaskSource {
    /// It covered nothing, so the layer it applies to shows nothing.
    Empty,
    Drawn {
        view: wgpu::TextureView,
        rect: [f32; 4],
        uv_scale: [f32; 2],
    },
}

pub(super) struct LayerAccum {
    pub(super) opacity: f32,
    /// Its area already on the surface, in logical pixels.
    pub(super) backdrop_blur: Option<BackdropBlur>,
    pub(super) blend: BlendMode,
    pub(super) begin_step_index: usize,
    /// What all it holds paints, whether or not the frame draws it again.
    pub(super) bounds: Option<Rect>,
    /// What the paths drawn again in it cover, whole.
    pub(super) outlined: Option<Rect>,
    /// The matrix it was opened under.
    pub(super) matrix: Transform,
    /// The clip it was opened in.
    pub(super) clip: Option<Rect>,
    pub(super) command_start: usize,
    pub(super) instance_start: u32,
    pub(super) text_instance_start: u32,
    pub(super) line_instance_start: u32,
    pub(super) image_instance_start: u32,
    pub(super) mask: renderer_core::LayerMask,
    /// For a layer a mask applies to, the source it is shown through.
    pub(super) source: Option<MaskSource>,
}

impl LayerAccum {
    pub(super) fn extend(&mut self, rect: Rect) {
        self.bounds = renderer_core::extend_bounds(self.bounds, rect);
    }
}

impl DrawStep {
    fn batch(&self) -> Option<&Batch> {
        match self {
            DrawStep::RectBatch(batch)
            | DrawStep::TextBatch(batch)
            | DrawStep::LineBatch(batch)
            | DrawStep::ImageBatch { batch, .. } => Some(batch),
            _ => None,
        }
    }

    fn batch_mut(&mut self) -> Option<&mut Batch> {
        match self {
            DrawStep::RectBatch(batch)
            | DrawStep::TextBatch(batch)
            | DrawStep::LineBatch(batch)
            | DrawStep::ImageBatch { batch, .. } => Some(batch),
            _ => None,
        }
    }

    /// Whether `later` draws through the same pipeline and bindings, so it can follow `self` without changing either.
    fn draws_like(&self, later: &DrawStep) -> bool {
        match (self, later) {
            (DrawStep::RectBatch(_), DrawStep::RectBatch(_))
            | (DrawStep::TextBatch(_), DrawStep::TextBatch(_))
            | (DrawStep::LineBatch(_), DrawStep::LineBatch(_)) => true,
            (DrawStep::ImageBatch { key: a, .. }, DrawStep::ImageBatch { key: b, .. }) => a == b,
            _ => false,
        }
    }
}

// A quad edge that rounding puts on a sample point paints one pixel past its area, so areas this close are treated as overlapping.
const OVERLAP_MARGIN: f32 = 1.0;

fn overlaps(a: Rect, b: Rect) -> bool {
    Rect::new(
        a.x - OVERLAP_MARGIN,
        a.y - OVERLAP_MARGIN,
        a.width + 2.0 * OVERLAP_MARGIN,
        a.height + 2.0 * OVERLAP_MARGIN,
    )
    .overlaps(b)
}

/// Moves each batch back beside the latest one that draws like it, merging the two when their instances are contiguous, but never past a batch whose area it overlaps: a draw passes only draws it shares no pixels with, so paint order holds wherever it shows. A list of N rect-plus-label rows takes 2 draw calls rather than 2N.
///
/// Any other step ends the run batches may move within. `scratch` is reused from frame to frame and comes back empty.
pub(super) fn merge_batches(steps: &mut Vec<DrawStep>, scratch: &mut Vec<DrawStep>) {
    scratch.clear();
    scratch.reserve(steps.len());
    let mut run_start = 0;
    for step in steps.drain(..) {
        match step.batch().map(|batch| batch.area) {
            Some(area) => place_batch(scratch, run_start, step, area),
            None => {
                scratch.push(step);
                run_start = scratch.len();
            }
        }
    }
    std::mem::swap(steps, scratch);
}

fn place_batch(placed: &mut Vec<DrawStep>, run_start: usize, step: DrawStep, area: Rect) {
    for i in (run_start..placed.len()).rev() {
        if placed[i].draws_like(&step) {
            let later = *step.batch().expect("only batches are placed");
            let earlier = placed[i].batch_mut().expect("only batches are placed");
            if earlier.end == later.start {
                earlier.end = later.end;
                earlier.area = earlier.area.union(later.area);
            } else {
                placed.insert(i + 1, step);
            }
            return;
        }
        if placed[i]
            .batch()
            .is_some_and(|batch| overlaps(batch.area, area))
        {
            break;
        }
    }
    placed.push(step);
}

#[inline]
pub(super) fn flush_batch<I: PaintedArea>(
    pending_steps: &mut Vec<DrawStep>,
    batch_start: &mut Option<u32>,
    instances: &[I],
    variant: fn(Batch) -> DrawStep,
) {
    if let Some(start) = batch_start.take()
        && instances.len() as u32 > start
    {
        pending_steps.push(variant(Batch::of(instances, start)));
    }
}

#[inline]
pub(super) fn flush_image_batch(
    pending_steps: &mut Vec<DrawStep>,
    batch_image_start: &mut Option<u32>,
    batch_image_bind_group: &mut Option<wgpu::BindGroup>,
    batch_image_key: &mut Option<ImageBatchKey>,
    pending_image_instances: &[ImageInstance],
) {
    if let (Some(start), Some(bind_group), Some(key)) = (
        batch_image_start.take(),
        batch_image_bind_group.take(),
        *batch_image_key,
    ) && pending_image_instances.len() as u32 > start
    {
        pending_steps.push(DrawStep::ImageBatch {
            batch: Batch::of(pending_image_instances, start),
            bind_group,
            key,
        });
    }
}

#[cfg(test)]
#[path = "steps.test.rs"]
mod tests;

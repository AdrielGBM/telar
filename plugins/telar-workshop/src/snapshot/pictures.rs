//! The pictures the Snapshot panel compares — the golden, the one captured and where they differ — read from the files the test run left.

use std::path::Path;
use std::sync::Arc;

use telar::preview::snapshot::SnapshotResult;
use telar::{ImageData, Rect};
use tiny_skia::Pixmap;

/// The pictures of one snapshot that could be read.
#[derive(Clone)]
pub(crate) struct Pictures {
    /// The golden as it is on disk now.
    pub(super) baseline: Option<Arc<ImageData>>,
    /// What the run captured, while it is not the golden.
    pub(super) current: Option<Arc<ImageData>>,
    pub(super) diff: Option<Arc<ImageData>>,
}

impl Pictures {
    pub(super) fn of(result: &SnapshotResult) -> Self {
        let png = result.png.as_ref();
        Self {
            baseline: png.and_then(|png| decode(&png.golden)),
            current: png.and_then(|png| png.actual.as_deref()).and_then(decode),
            diff: png.and_then(|png| png.diff.as_deref()).and_then(decode),
        }
    }

    /// Whether there is a golden and a picture captured to set against each other.
    pub(super) fn comparable(&self) -> bool {
        self.baseline.is_some() && self.current.is_some()
    }
}

fn decode(path: &Path) -> Option<Arc<ImageData>> {
    let bytes = std::fs::read(path).ok()?;
    let pixmap = Pixmap::decode_png(&bytes).ok()?;
    let (width, height) = (pixmap.width(), pixmap.height());
    ImageData::from_premultiplied(pixmap.take(), width, height)
        .ok()
        .map(Arc::new)
}

/// Where a picture `intrinsic` pixels large lands when contained in `area`, centered.
pub(super) fn contained((width, height): (f32, f32), area: Rect) -> Rect {
    if width <= 0.0 || height <= 0.0 {
        return Rect::new(0.0, 0.0, area.width, area.height);
    }
    let scale = (area.width / width).min(area.height / height);
    let (shown_width, shown_height) = (width * scale, height * scale);
    Rect::new(
        (area.width - shown_width) / 2.0,
        (area.height - shown_height) / 2.0,
        shown_width,
        shown_height,
    )
}

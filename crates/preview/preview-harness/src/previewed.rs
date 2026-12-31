//! What a run asks of the previews it tests.

use geometry_core::Color;
use platform_core::AccessViolation;
use renderer_core::{DrawCommand, FontAsset};
use semantics_core::{Direction, LocaleTag};

use crate::snapshot::SnapshotAt;
use crate::test_run::{PlayStepReport, PreviewReport};

/// A preview a run tests: what names it, the cells of its matrix, and a canvas of it whenever the run asks for one.
pub trait Previewed {
    /// What a matrix is expanded against: the ones the package names, its modes and its locales.
    type Matrices;
    /// One cell of the preview's matrix.
    type Cell: PreviewCell;
    /// The canvas the preview is mounted on.
    type Canvas: PreviewCanvas;

    /// The preview's id, which its cells' ids start with.
    fn id(&self) -> &str;

    /// What a report says the preview is, before any of its cells was checked.
    fn listing(&self) -> PreviewReport;

    /// Which moments of its play the preview's snapshots keep, or `None` for a preview with no play.
    fn played(&self) -> Option<SnapshotAt>;

    /// Every cell of the preview's matrix, or why the matrix has none to give; `None` for a preview with no matrix.
    fn cells(&self, matrices: &Self::Matrices) -> Option<Result<Vec<Self::Cell>, String>>;

    /// Builds the preview and lays it out on a canvas of its own, as it opens or in `cell`, or says why it cannot be.
    fn mount(&self, cell: Option<&Self::Cell>) -> Result<Self::Canvas, String>;
}

/// One cell of a preview's matrix.
pub trait PreviewCell {
    /// `<preview-id>--<axis>=<value>…`, in axis order.
    fn id(&self) -> &str;

    /// The cell's axis and value pairs, in axis order.
    fn coordinates(&self) -> Vec<(String, String)>;
}

/// A mounted preview, freed when it drops.
pub trait PreviewCanvas {
    /// What the canvas drew at one moment.
    type Frame: CanvasFrame;

    /// The canvas as it stands now.
    fn frame(&self) -> Self::Frame;

    /// Runs the preview's play, or says why it stopped before its end.
    fn play(&mut self) -> Result<(), String>;

    /// Each step the play took so far, in the order run.
    fn steps(&self) -> Vec<PlayStepReport>;

    /// What checking the canvas for accessibility finds as it stands now.
    fn check_a11y(&self) -> Vec<AccessViolation>;
}

/// What a canvas drew at one moment, with the environment it drew it in.
pub trait CanvasFrame {
    /// The draw commands of the frame, in paint order.
    fn commands(&self) -> &[DrawCommand];

    /// The width and height of the canvas, in pixels at one per logical pixel.
    fn size(&self) -> [u32; 2];

    /// The reading direction the canvas was drawn in.
    fn direction(&self) -> Direction;

    /// The language the canvas is in, where it has one.
    fn lang(&self) -> Option<&LocaleTag>;

    /// What shows behind everything the commands draw, where it is known.
    fn background(&self) -> Option<Color>;

    /// The frame drawn on the CPU rasterizer at its [`size`](Self::size), over its background or over nothing, encoded as a PNG, or why it cannot be.
    fn to_png(&self) -> Result<Vec<u8>, String>;
}

/// The faces a package declares, which are the only ones its snapshots set text in.
#[derive(Clone, Default)]
pub struct DeclaredFaces {
    /// The faces.
    pub fonts: Vec<FontAsset>,
    /// The families the default face is looked for in, the first that resolves winning; empty for the family the first face answers to.
    pub families: Vec<String>,
}

[logic]
use telar::RwSignal;

use crate::canvas::guides::{self, GridCanvas};
use crate::settings::CanvasSettings;

/// The grid a canvas's page draws over its background and under the preview, so whatever the preview paints covers it, leaving the pointer to what is under it.
pub(crate) struct Props {
    pub settings: RwSignal<CanvasSettings>,
    /// The canvas it lines.
    pub canvas: GridCanvas,
}

let lines = guides::grid(props.settings, props.canvas);

[view]
col absolute:fill input_transparent
    canvas absolute:fill a11y:hidden paint:lines

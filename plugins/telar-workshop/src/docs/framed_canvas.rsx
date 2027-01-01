[logic]
use telar::Template;
use telar::preview::{PreviewContext, PreviewEntry};
use telar_devtools::use_workbench_tokens;

use crate::canvas::states::Failure;
use crate::canvas::surface_frame::{SurfaceFrameProps, surface_frame};
use crate::docs::{MIN_HEIGHT, canvas, fixed_height};
use crate::state::WorkshopState;

const BORDER: f32 = 1.0;

/// The canvas a preview of the page is mounted on, as wide as the page and as tall as what it draws; a fullscreen preview, which fills whatever it is given, at the height of its viewport.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub entry: PreviewEntry,
    pub ctx: PreviewContext,
    /// What stands in place of a preview that failed.
    pub failure: Template<Failure>,
}

let entry = props.entry;
let drawn = signal(MIN_HEIGHT);
let canvas = canvas(&props.state, entry, &props.ctx, drawn, props.failure)?;
let fixed = fixed_height(&entry);
let height = move || fixed.unwrap_or_else(|| drawn.get().max(MIN_HEIGHT));

[view]
col shrink:0 pad:BORDER height:(height() + 2.0 * BORDER) stroke:(use_workbench_tokens().border_subtle) stroke_width:$theme.border_width radius:$theme.radius_control
    surface_frame canvas:canvas grow:1 min_height:0 width:100%

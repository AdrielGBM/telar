[logic]
use std::sync::Arc;

use telar::{Clip, ImageData, ImageSource, Rect, Role, RwSignal};
use telar_components::{SliderProps, slider};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::snapshot::pictures::{Pictures, contained};
use crate::snapshot::review::CompareMode;
use crate::strings::{
    self, SNAPSHOT_BASELINE, SNAPSHOT_CURRENT, SNAPSHOT_DIFF, SNAPSHOT_NO_GOLDEN,
    SNAPSHOT_OPACITY, SNAPSHOT_SWIPE_POSITION,
};

const DIVIDER_WIDTH: f32 = 2.0;
const SLIDER_WIDTH: f32 = WORKBENCH_GRID * 30.0;

/// The golden and the picture captured set against each other, over the canvas backdrop: side by side with where they differ, the one captured over the golden at an opacity, or the golden up to a line and the one captured past it. Side by side whatever `mode` says when there is no pair to set against each other.
pub(crate) struct Props {
    pub pictures: Pictures,
    pub mode: RwSignal<CompareMode>,
    /// How much of the picture captured shows over the golden.
    pub opacity: RwSignal<f32>,
    /// How far across the picture the line stands, from 0 to 1.
    pub swipe: RwSignal<f32>,
}

let Pictures {
    baseline,
    current,
    diff,
} = props.pictures;
let pair = baseline.clone().zip(current.clone());
let (mode, opacity, swipe) = (props.mode, props.opacity, props.swipe);
let size = signal(Rect::default());
let drawn = pair.as_ref().map_or((0.0, 0.0), |(_, current)| {
    (current.width() as f32, current.height() as f32)
});
let line = move || {
    let shown = contained(drawn, size.get());
    shown.x + shown.width * swipe.get().clamp(0.0, 1.0)
};

[view]
col grow:1 basis:0 min_width:0 min_height:0
    match pair.clone()
        Some((golden, captured))
            match $mode
                CompareMode::Overlay
                    col grow:1 basis:0 min_width:0 min_height:0 gap:WORKBENCH_GRID
                        col grow:1 basis:0 min_width:0 min_height:0 fill:(use_workbench_tokens().canvas_backdrop)
                            view picture with:golden
                            box absolute:fill opacity:$opacity
                                view picture with:captured
                        slider value:opacity label:(strings::text(SNAPSHOT_OPACITY)) width:SLIDER_WIDTH
                CompareMode::Swipe
                    col grow:1 basis:0 min_width:0 min_height:0 gap:WORKBENCH_GRID
                        col grow:1 basis:0 min_width:0 min_height:0 fill:(use_workbench_tokens().canvas_backdrop) track_rect:size
                            view picture with:captured
                            box absolute inset_top:0 inset_bottom:0 inset_start:0 width:(line()) clip:(Clip::both().paint_only())
                                box absolute inset_top:0 inset_start:0 width:($size.width) height:($size.height)
                                    view picture with:golden
                            box absolute inset_top:0 inset_bottom:0 inset_start:(line() - DIVIDER_WIDTH / 2.0) width:DIVIDER_WIDTH fill:$theme.primary
                        slider value:swipe label:(strings::text(SNAPSHOT_SWIPE_POSITION)) width:SLIDER_WIDTH
                CompareMode::SideBySide
                    view side_by_side
        None
            view side_by_side

[view "side_by_side"]
row grow:1 basis:0 min_width:0 min_height:0 gap:WORKBENCH_GRID
    view captioned with:(SNAPSHOT_BASELINE, baseline.clone())
    if current.is_some()
        view captioned with:(SNAPSHOT_CURRENT, current.clone())
    if diff.is_some()
        view captioned with:(SNAPSHOT_DIFF, diff.clone())

[view "captioned" with:(key: &'static str, drawn: Option<Arc<ImageData>>)]
col grow:1 basis:0 min_width:0 min_height:0 gap:(WORKBENCH_GRID / 2.0) role:(Role::Drawing) a11y_label:(strings::text(key))
    text "{strings::text(key)}" shrink:0 font_weight:semibold color:(use_workbench_tokens().text_muted)
    if let Some(drawn) = drawn
        col grow:1 basis:0 min_width:0 min_height:0 fill:(use_workbench_tokens().canvas_backdrop)
            view picture with:drawn
    else
        col grow:1 basis:0 min_width:0 min_height:0 align:center justify:center fill:(use_workbench_tokens().canvas_backdrop)
            text "{strings::text(SNAPSHOT_NO_GOLDEN)}" color:(use_workbench_tokens().text_muted)

[view "picture" with:(drawn: Arc<ImageData>)]
image absolute:fill width:100% height:100% src:(ImageSource::Ready(Arc::clone(&drawn))) alt:"" fit:contain

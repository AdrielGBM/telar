[logic]
use telar::focus::FocusId;
use telar::{ConsumedKeys, Key, NamedKey, RovingGroup};
use telar_components::{MarkProps, mark};
use telar_devtools::{WORKBENCH_GRID, WORKBENCH_RADIUS, use_workbench_tokens};

use crate::interactions::run::{Listed, StepStatus};
use crate::interactions::step_picture::{StepPictureProps, step_picture};
use crate::interactions::{Interactions, mark_of, status_color, step_label, thumbnail_width};

const NUMBER_WIDTH: f32 = WORKBENCH_GRID * 3.0;
const MARK_WIDTH: f32 = WORKBENCH_GRID * 2.0;
const FAILED_EDGE: f32 = 3.0;
const MESSAGE_MAX_WIDTH: f32 = WORKBENCH_GRID * 90.0;
pub(super) const THUMBNAIL_HEIGHT: f32 = WORKBENCH_GRID * 12.0;

/// One step: a line with its number, how it went and what it did, which the keyboard and a reader reach it by, and under it, for a step that failed, why and the frame it left, small.
///
/// A step with a frame is a toggle that shows that frame on the canvas, as pressing the small one does.
pub(crate) struct Props {
    pub interactions: Interactions,
    /// The steps with a frame, which the arrows walk.
    pub framed: RovingGroup,
    pub listed: Listed,
}

let (interactions, group) = (props.interactions, props.framed);
let index = props.listed.index;
let step = props.listed.step().clone();
let (number, action) = ((index + 1).to_string(), step.action.clone());
let (shape, failed) = (mark_of(&step.status), step.failed());
let (status, frame) = (step.status.clone(), step.frame.clone());
let label = step_label(index, &step);
let is_framed = frame.is_some();
let picked = {
    let interactions = interactions.clone();
    memo(move || interactions.picked() == Some(index))
};
let pick = {
    let interactions = interactions.clone();
    move || interactions.pick(Some(index))
};
let held = signal(None::<FocusId>);
let roving = is_framed.then(|| {
    let member = group.claim(held, move || picked.get(), pick.clone(), ());
    (group.clone(), member)
});
let press = {
    let (interactions, pick) = (interactions.clone(), pick.clone());
    move || match picked.peek() {
        true => interactions.back_to_live(),
        false => pick(),
    }
};
let on_key = {
    let interactions = interactions.clone();
    move |key: &Key| match key {
        Key::Named(NamedKey::Escape) if interactions.picked().is_some() => {
            interactions.back_to_live();
            true
        }
        _ => false,
    }
};
let keys = move || match interactions.picked().is_some() {
    true => ConsumedKeys::ACTIVATION | ConsumedKeys::ESCAPE,
    false => ConsumedKeys::ACTIVATION,
};
let fill = move || match (picked.get(), failed) {
    (true, _) => Some(use_workbench_tokens().selection),
    (false, true) => Some(use_theme_tokens().error().with_alpha(0.1)),
    (false, false) => None,
};

[style]
use crate::styles::mono;

[view]
col gap:(WORKBENCH_GRID / 2.0) pad_x:(WORKBENCH_GRID * 1.5) pad_y:WORKBENCH_GRID radius:WORKBENCH_RADIUS fill:(fill())
        stroke:(failed.then(|| use_theme_tokens().error())) stroke_width:0 stroke_width_left:FAILED_EDGE
    if is_framed
        row align:center gap:WORKBENCH_GRID role:button roving:roving track_focus_id:held toggled:$picked a11y_label:(label())
                on_press:(move |_| press()) on_key:(move |key: &Key| on_key(key)) consumes_keys:(keys())
            view done
    else
        row align:center gap:WORKBENCH_GRID role:listitem a11y_label:(label())
            view done
    if let StepStatus::Failed(message) = status.clone()
        col align:start gap:WORKBENCH_GRID pad_start:(NUMBER_WIDTH + MARK_WIDTH + WORKBENCH_GRID * 2.0)
            text @mono "{message}" max_width:MESSAGE_MAX_WIDTH color:$theme.error
            if let Some(frame) = frame
                box width:(thumbnail_width(frame.size, THUMBNAIL_HEIGHT)) height:THUMBNAIL_HEIGHT shrink:0 fill:(use_workbench_tokens().canvas_backdrop)
                        stroke:(use_workbench_tokens().border_subtle) stroke_width:$theme.border_width radius:$theme.radius_control on_press:(move |_| pick())
                    step_picture frame:frame index:index absolute:fill

[view "done"]
text @mono "{number}" width:NUMBER_WIDTH shrink:0 color:(use_workbench_tokens().text_muted)
row align:center width:MARK_WIDTH shrink:0 color:(status_color(&status))
    mark name:shape
text @mono "{action}" grow:1 basis:0 min_width:0

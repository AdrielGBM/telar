[logic]
use telar::preview::snapshot::{Moment, SnapshotResult, SnapshotStatus};
use telar_components::{
    ButtonProps, CodeViewProps, TabProps, TabsProps, button, code_view, tab, tabs,
};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::snapshot::compared_pictures::{ComparedPicturesProps, compared_pictures};
use crate::snapshot::pictures::Pictures;
use crate::snapshot::review::{CompareMode, SnapshotReview};
use crate::snapshot::{draw_diff, found};
use crate::strings::{
    self, SNAPSHOT_ACCEPT, SNAPSHOT_ACCEPT_FAILED, SNAPSHOT_COMPARE, SNAPSHOT_DRAW_DIFF,
    SNAPSHOT_END, SNAPSHOT_MOMENT, SNAPSHOT_OVERLAY, SNAPSHOT_SIDE_BY_SIDE, SNAPSHOT_START,
    SNAPSHOT_SWIPE,
};

const MODES: [(CompareMode, &str); 3] = [
    (CompareMode::SideBySide, SNAPSHOT_SIDE_BY_SIDE),
    (CompareMode::Overlay, SNAPSHOT_OVERLAY),
    (CompareMode::Swipe, SNAPSHOT_SWIPE),
];

fn moment_key(moment: Moment) -> &'static str {
    match moment {
        Moment::Start => SNAPSHOT_START,
        Moment::End => SNAPSHOT_END,
    }
}

/// One snapshot the last test run took: what the run found of it, the pictures as they are compared, and the line diff of its draw text. Accepting it makes the picture and the draw text captured the goldens, as `cargo telar test --update-snapshots` would.
pub(crate) struct Props {
    pub review: SnapshotReview,
    pub result: SnapshotResult,
    /// Every moment of its play the run snapshotted the canvas at, which the panel picks among.
    pub moments: Vec<Moment>,
}

let (review, result, moments) = (props.review, props.result, props.moments);
let id = result.id.clone();
let pictures = Pictures::of(&result);
let drifted = result.status.is_failure();
let acceptable = result.acceptable();
let failed = result.status == SnapshotStatus::Failed;
let diff = draw_diff(&result);
let (moment, mode, opacity, swipe) = (
    review.moment(),
    review.mode(),
    review.opacity(),
    review.swipe(),
);
let failure = {
    let review = review.clone();
    memo(move || review.failure())
};

[style]
use crate::styles::mono;

[view]
col grow:1 min_width:0 min_height:0 gap:WORKBENCH_GRID pad:(WORKBENCH_GRID * 1.5)
    row wrap shrink:0 align:center gap:(WORKBENCH_GRID * 1.5)
        text @mono "{id}" min_width:0 font_weight:semibold
        row min_width:0 role:status
            text "{found(&result)}" min_width:0 color:(if drifted { $theme.error } else { use_workbench_tokens().text_muted })
        box grow:1
        if moments.len() > 1
            tabs value:moment label:(strings::text(SNAPSHOT_MOMENT))
                for at in moments.clone()
                    tab value:at label:(strings::text(moment_key(at)))
        if pictures.comparable()
            tabs value:mode label:(strings::text(SNAPSHOT_COMPARE))
                for (way, key) in MODES
                    tab value:way label:(strings::text(&key))
        if acceptable
            button label:(strings::text(SNAPSHOT_ACCEPT)) on_press:(move |_| review.accept(&id))
    row shrink:0
        if let Some(error) = $failure
            row min_width:0 role:status
                text "{strings::text_with(SNAPSHOT_ACCEPT_FAILED, &$error)}" min_width:0 color:$theme.error
    if !failed
        row grow:1 basis:0 min_width:0 min_height:0 gap:(WORKBENCH_GRID * 1.5)
            compared_pictures pictures:pictures mode:mode opacity:opacity swipe:swipe grow:1 basis:0 min_width:0 min_height:0
            if let Some(diff) = diff
                col grow:1 basis:0 min_width:0 min_height:0 gap:(WORKBENCH_GRID / 2.0)
                    text "{strings::text(SNAPSHOT_DRAW_DIFF)}" shrink:0 font_weight:semibold color:(use_workbench_tokens().text_muted)
                    scroll grow:1 basis:0 min_width:0 min_height:0 a11y_label:(strings::text(SNAPSHOT_DRAW_DIFF))
                        code_view code:(diff.code.clone()) spans:(diff.spans.clone()) line_marks:(diff.line_marks.clone()) line_numbers:false label:(strings::text(SNAPSHOT_DRAW_DIFF))

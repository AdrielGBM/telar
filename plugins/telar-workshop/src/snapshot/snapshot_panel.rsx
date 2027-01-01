[logic]
use telar::preview::snapshot::SnapshotStatus;
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::snapshot::reviewed_snapshot::{ReviewedSnapshotProps, reviewed_snapshot};
use crate::snapshot::{Shown, shown};
use crate::state::WorkshopState;
use crate::strings::{
    self, NOTHING_SELECTED, SNAPSHOT_FAILED, SNAPSHOT_NO_REPORT, SNAPSHOT_NO_REPORT_HINT,
    SNAPSHOT_NOT_TAKEN, SNAPSHOT_UNREADABLE,
};

const MESSAGE_MAX_WIDTH: f32 = WORKBENCH_GRID * 90.0;

/// The snapshot of the selected preview, or of the focused matrix cell, against its golden as the last test run found it, with what acts on it; or why there is none to show.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let state = props.state;
let review = state.snapshots().clone();
let shown = memo(move || shown(&state));
let message = |shown: &Shown| match shown {
    Shown::NothingSelected => strings::text(NOTHING_SELECTED),
    Shown::NoReport => strings::text(SNAPSHOT_NO_REPORT),
    Shown::Unreadable(error) => strings::text_with(SNAPSHOT_UNREADABLE, error),
    Shown::NotTaken => strings::text(SNAPSHOT_NOT_TAKEN),
    Shown::Found(found) => {
        let error = found.result.error.as_deref().unwrap_or_default();
        strings::text_with(SNAPSHOT_FAILED, error)
    }
};
let hint = |shown: &Shown| {
    matches!(shown, Shown::NoReport).then(|| strings::text(SNAPSHOT_NO_REPORT_HINT))
};

[style]
use crate::styles::mono;

[view]
col grow:1 min_width:0 min_height:0
    match shown.get()
        Shown::Found(found) if found.result.status != SnapshotStatus::Failed || found.moments.len() != 1
            reviewed_snapshot review:(review.clone()) result:(found.result.clone()) moments:(found.moments.clone()) grow:1 min_width:0 min_height:0
        missing
            view said with:(message(&missing), hint(&missing))

[view "said" with:(said: String, hint: Option<String>)]
col grow:1 min_width:0 min_height:0 align:center justify:center gap:WORKBENCH_GRID pad:(WORKBENCH_GRID * 2.0) role:status
    text "{said}" max_width:MESSAGE_MAX_WIDTH color:(use_workbench_tokens().text_muted)
    if let Some(hint) = hint
        text @mono "{hint}" max_width:MESSAGE_MAX_WIDTH color:(use_workbench_tokens().text_muted)

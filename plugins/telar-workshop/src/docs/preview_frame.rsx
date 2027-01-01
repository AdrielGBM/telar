[logic]
use telar::preview::PreviewEntry;

use crate::docs::MIN_HEIGHT;
use crate::docs::page_canvas::{PageCanvasProps, page_canvas};
use crate::state::WorkshopState;

/// A preview as the Docs page shows it, mounted afresh on a remount: as the page is built, or, `lazy`, the first time its place scrolls into view, and kept from then on.
pub(crate) struct Props {
    pub state: WorkshopState,
    pub entry: PreviewEntry,
    #[props(default)]
    pub lazy: bool,
}

let (state, entry) = (props.state, props.entry);
let remounts = {
    let state = state.clone();
    memo(move || state.remounts())
};
let progress = signal(0.0_f32);
let seen = signal(false);
effect(move || {
    if progress.get() > 0.0 {
        seen.set_if_changed(true);
    }
});

[view]
if props.lazy
    col min_height:MIN_HEIGHT track_view_progress:progress
        lazy when:$seen
            view mounts
else
    view mounts

[view "mounts"]
col
    match remounts.get()
        _
            page_canvas state:(state.clone()) entry:entry

[logic]
use std::time::Duration;

use crate::shared::{self, Mark, MarkProps, mark};
use telar::{ControlSize, OwnerCell, Paint, RwSignal, ScrollViewport, Timer};

/// How far a list scrolls each tick while the pointer rests on one of its ends: about a row every tenth of a second.
const STEP: f32 = 5.0;

/// How often a list scrolling under the pointer moves.
const TICK: Duration = Duration::from_millis(16);

/// Which end of a list a strip stands at.
#[derive(Clone, Copy)]
pub(crate) enum End {
    Top,
    Bottom,
}

/// How tall the strip at an end of a list of `size` is: room for its chevron and a little either side.
pub(crate) fn edge_height(size: ControlSize) -> f32 {
    shared::side_around(shared::icon_size(size), shared::gap_xs(size))
}

/// Whether `view` holds more of its list beyond its `end`, read as it scrolls and as it is laid out.
fn runs_on(view: &ScrollViewport, end: End) -> bool {
    let at = view.offset().1.get();
    match end {
        End::Top => at > 0.5,
        End::Bottom => view.max_offset_y().is_some_and(|max| at < max - 0.5),
    }
}

/// Scrolls `view` a step toward `end`, and again a tick later until it gets there or `ticking` is emptied, which it is as the list goes.
fn scroll_toward(view: ScrollViewport, end: End, ticking: OwnerCell<Option<Timer>>) {
    let (x, y) = view.peek_offset();
    let max = view.max_offset_y().unwrap_or(0.0);
    let next = match end {
        End::Top => (y - STEP).max(0.0),
        End::Bottom => (y + STEP).min(max),
    };
    view.scroll_to(x, next);
    let more = match end {
        End::Top => next > 0.0,
        End::Bottom => next < max,
    };
    let again = more.then(|| telar::run_after(TICK, move || scroll_toward(view, end, ticking)));
    ticking.update(|ticking| *ticking = again);
}

/// A strip over one end of a list while there is more of it that way, with a chevron saying so, that scrolls the list that way while the pointer rests on it: a list too long for its panel is read by the pointer without a wheel. Drawn over the list in the panel's `fill`, laid over the panel, so the rows pass under it and the list runs to the panel's edge once it is scrolled all the way; heard by no reader, whose keyboard walks the list.
pub(crate) struct Props {
    /// The view the list scrolls in, once it is built.
    pub view: RwSignal<Option<ScrollViewport>>,
    /// The end it stands at.
    pub end: End,
    /// How large the list is drawn.
    pub size: ControlSize,
    /// The panel's fill, laid over the panel.
    pub fill: Reactive<Option<Paint>>,
}

let (view, end, size) = (props.view, props.end, props.size);
let more = memo(move || view.with(|view| view.as_ref().is_some_and(|view| runs_on(view, end))));
let ticking = OwnerCell::new(None::<Timer>);
let hovered = move |resting: bool| {
    let started = view
        .peek()
        .filter(|_| resting)
        .map(|view| telar::run_after(TICK, move || scroll_toward(view, end, ticking)));
    ticking.update(|ticking| *ticking = started);
};
let shape = match end {
    End::Top => Mark::ChevronUp,
    End::Bottom => Mark::ChevronDown,
};

[view]
row absolute inset_start:0 inset_end:0 height:(edge_height(size)) align:center justify:center
        shown:$more inert:(!$more) fill:$props.fill on_hover:hovered
        color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
    mark name:shape size:size

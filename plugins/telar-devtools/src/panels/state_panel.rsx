[logic]
use telar_components::{
    EmptyStateProps, OptionProps, PaneLimit, PaneSize, SelectProps, SizedPane, SplitPaneProps,
    TextInputProps, empty_state, option, select, split_pane, text_input,
};

use super::count_mounted;
use super::opened_details::{OpenedDetailsProps, opened_details};
use super::report::{ReportProps, report};
use crate::state::{Panels, Shown};
use crate::strings::{
    self, NO_PANELS, NO_PANELS_HINT, NOT_RUNNING, NOT_RUNNING_HINT, PANEL, PANELS_UNREADABLE,
    PANELS_UNREADABLE_HINT, RESIZE_DETAILS, SEARCH,
};
use crate::workbench::WORKBENCH_GRID;

const DETAILS_MIN_HEIGHT: f32 = 96.0;
const DETAILS_MIN_WIDTH: f32 = 200.0;
const DETAILS_MAX_FRACTION: f32 = 0.7;
/// The width from which the details stand beside the rest rather than under it, as long as the panel is wider than tall.
const BESIDE_FROM: f32 = 560.0;
/// The width a field of the header asks for, under which the two stand one over the other.
const FIELD_WIDTH: f32 = 180.0;

/// One panel of a plugin's or the application's own state, chosen by name among those registered: what it says and the buttons in it, over what happened in it, with the row or the event a person opens shown whole beside them.
///
/// While one is mounted the panels are read; with none, nothing pays for them.
pub struct Props {
    /// The panels it shows.
    pub panels: Panels,
}

let panels = props.panels;
count_mounted(panels.mounted);
let shown = memo(move || panels.shown());
let choices = memo(move || panels.choices());
let laid = signal(Rect::default());
let orientation = memo(move || {
    let laid = laid.get();
    match laid.width > laid.height && laid.width >= BESIDE_FROM {
        true => Axis::Horizontal,
        false => Axis::Vertical,
    }
});

[view]
col grow:1 min_width:0 min_height:0
    if matches!($shown, Shown::Panel | Shown::Gone)
        row wrap shrink:0 gap:WORKBENCH_GRID pad_x:(WORKBENCH_GRID * 1.5) pad_y:WORKBENCH_GRID
            select value:(panels.choice()) label:(strings::text(PANEL)) label_hidden size:small basis:FIELD_WIDTH grow:1 min_width:0
                for panel in $choices key panel.key
                    option value:(panel.peek().key) label:$panel.title
            if $shown == Shown::Panel
                text_input value:panels.search label:(strings::text(SEARCH)) placeholder:(strings::text(SEARCH)) label_hidden size:small
                        on_clear:(|| {}) basis:FIELD_WIDTH grow:1 min_width:0
    col grow:1 min_width:0 min_height:0 track_rect:laid
        match $shown as shown key *shown
            Shown::Nothing
                box
            Shown::Unreadable
                empty_state title:(strings::text(PANELS_UNREADABLE)) description:(strings::text(PANELS_UNREADABLE_HINT)) size:small grow:1
            Shown::NoPanels
                empty_state title:(strings::text(NO_PANELS)) description:(strings::text(NO_PANELS_HINT)) size:small grow:1
            Shown::Gone
                empty_state title:(strings::text_with(NOT_RUNNING, &panels.title())) description:(strings::text(NOT_RUNNING_HINT)) size:small grow:1
            Shown::Panel
                match $orientation as facing key *facing
                    orientation
                        let orientation = orientation.peek()
                        let (size, min) = match orientation { Axis::Horizontal => (panels.details_width, DETAILS_MIN_WIDTH), Axis::Vertical => (panels.details_height, DETAILS_MIN_HEIGHT) }
                        split_pane orientation:orientation sized:SizedPane::Second pane_size:(PaneSize::Px(size.into())) min:(PaneLimit::Px(min))
                                max:(PaneLimit::Fraction(DETAILS_MAX_FRACTION)) collapsed:panels.details_shut label:(strings::text(RESIZE_DETAILS))
                            report slot:"first" panels:panels
                            opened_details slot:"second" panels:panels

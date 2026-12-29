[logic]
use telar::HeadingLevel;
use telar_components::{HeadingProps, heading};

use super::report_part::{ReportPartProps, report_part};
use super::report_table::{ReportTableProps, report_table};
use super::told::{found, history_columns, history_lines, parts};
use crate::state::Panels;
use crate::strings::{self, EARLIER_DROPPED, HISTORY, NOTHING_HAPPENED};
use crate::workbench::WORKBENCH_GRID;

/// What the panel chosen says, part by part, over what happened in it.
pub(crate) struct Props {
    pub panels: Panels,
}

let panels = props.panels;
let parts = memo(move || panels.blocks.with(|blocks| parts(blocks)));
let columns = memo(move || history_columns(panels));
let happened = memo(move || found(history_lines(panels, None), &panels.search.get()));
let is_empty = memo(move || panels.history.with(|history| history.entries.is_empty()));
let dropped = memo(move || panels.history.with(|history| history.dropped));

[style]
use crate::styles::muted;

[view]
scroll grow:1 min_width:0 min_height:0
    col gap:(WORKBENCH_GRID * 1.5) pad:(WORKBENCH_GRID * 1.5) min_width:0
        for part in $parts key (part.kind, part.nth)
            report_part panels:panels part:(memo(move || part.get()))
        heading text:(strings::text(HISTORY)) level:HeadingLevel::Three
        if $is_empty
            text @muted "{strings::text(NOTHING_HAPPENED)}"
        else
            report_table panels:panels label:(strings::text(HISTORY)) columns:columns lines:happened
        if $dropped > 0
            text @muted "{strings::text_with(EARLIER_DROPPED, &$dropped.to_string())}"

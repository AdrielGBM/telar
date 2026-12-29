[logic]
use telar::HeadingLevel;
use telar_components::{ButtonProps, HeadingProps, button, heading};

use super::report_controls::{ReportControlsProps, report_controls};
use super::report_facts::{ReportFactsProps, report_facts};
use super::report_part::{ReportPartProps, report_part};
use super::report_table::{ReportTableProps, report_table};
use super::told::{entry, entry_facts, history_columns, history_lines, open_row, parts};
use crate::state::{Opened, Panels};
use crate::strings::{
    self, CLOSE, DETAILS, HISTORY, NOT_THERE_NOW, NOTHING_OPENED, SHOW_ITS_ROW,
};
use crate::workbench::WORKBENCH_GRID;

/// What a person opened in a panel, shown whole: a row with what can be done to it, what it opens to and what happened to it, or one thing that happened.
pub(crate) struct Props {
    pub panels: Panels,
}

let panels = props.panels;
let row = memo(move || match panels.opened.get() {
    Some(Opened::Row(key)) => panels.blocks.with(|blocks| open_row(blocks, &key)),
    _ => None,
});
let happened = memo(move || match panels.opened.get() {
    Some(Opened::Entry(nth)) => panels.history.with(|history| entry(history, nth)),
    _ => None,
});
let facts = memo(move || match (row.get(), happened.get()) {
    (Some((cells, _)), _) => cells,
    (_, Some(entry)) => entry_facts(panels, &entry),
    _ => Vec::new(),
});
let controls = memo(move || row.get().map(|(_, controls)| controls).unwrap_or_default());
let opens_to = memo(move || {
    let opened = panels.opened.get();
    panels.detail.with(|detail| match detail {
        Some(detail) if opened == Some(Opened::Row(detail.row.clone())) => {
            parts(&detail.blocks)
        }
        _ => Vec::new(),
    })
});
let about = memo(move || match panels.opened.get() {
    Some(Opened::Row(key)) => history_lines(panels, Some(&key)),
    _ => Vec::new(),
});
let columns = memo(move || history_columns(panels));
let its_row =
    memo(move || happened.with(|entry| entry.as_ref().and_then(|entry| entry.about.clone())));

[style]
use crate::styles::muted;

[view]
scroll grow:1 min_width:0 min_height:0
    col gap:WORKBENCH_GRID pad:(WORKBENCH_GRID * 1.5) min_width:0 role:section a11y_label:(strings::text(DETAILS))
        if panels.opened.with(Option::is_none)
            text @muted "{strings::text(NOTHING_OPENED)}"
        else
            row align:center gap:WORKBENCH_GRID
                heading text:(strings::text(DETAILS)) level:HeadingLevel::Three grow:1 min_width:0
                button label:(strings::text(CLOSE)) variant:ghost tone:ink size:small on_press:(move |_| panels.open(None))
            if facts.with(Vec::is_empty)
                text @muted "{strings::text(NOT_THERE_NOW)}"
            report_facts facts:facts
            if !controls.with(Vec::is_empty)
                report_controls panels:panels controls:controls
            if let Some(key) = $its_row
                row
                    button label:(strings::text(SHOW_ITS_ROW)) variant:outline tone:ink size:small on_press:(move |_| panels.open(Some(Opened::Row(key.peek()))))
            for part in $opens_to key (part.kind, part.nth)
                report_part panels:panels part:(memo(move || part.get()))
            if !about.with(Vec::is_empty)
                heading text:(strings::text(HISTORY)) level:HeadingLevel::Three
                report_table panels:panels label:(strings::text(HISTORY)) columns:columns lines:about

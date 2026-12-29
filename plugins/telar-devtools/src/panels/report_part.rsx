[logic]
use telar::HeadingLevel;
use telar_components::{CodeViewProps, HeadingProps, code_view, heading};

use super::report_controls::{ReportControlsProps, report_controls};
use super::report_facts::{ReportFactsProps, report_facts};
use super::report_table::{ReportTableProps, report_table};
use super::report_value::{ReportValueProps, report_value};
use super::told::{self, Kind, Part};
use crate::state::Panels;

const TEXT_HEIGHT: f32 = 240.0;

/// One part of what a panel says, drawn as the kind of thing it is.
pub(crate) struct Props {
    pub panels: Panels,
    pub part: Memo<Part>,
}

let panels = props.panels;
let part = props.part;
let kind = part.peek().kind;
let label = move || {
    part.with(|part| part.under.clone())
        .unwrap_or_else(|| panels.title())
};
let left_out = memo(move || part.with(|part| told::left_out(&part.block)));

[style]
use crate::styles::muted;

[view]
col gap:(crate::workbench::WORKBENCH_GRID / 2.0) min_width:0
    match kind
        Kind::Heading
            heading text:(part.with(|part| told::heading(&part.block))) level:HeadingLevel::Three
        Kind::Facts
            report_facts facts:(memo(move || part.with(|part| told::facts(&part.block))))
        Kind::Text
            code_view label:(label()) code:(part.with(|part| told::running_text(&part.block))) wrap:true line_numbers:false max_height:TEXT_HEIGHT
        Kind::Data
            report_value label:(Reactive::of(label)) items:(memo(move || part.with(|part| told::tree_items(&part.block))))
        Kind::Table
            report_table panels:panels label:(label()) columns:(memo(move || part.with(|part| told::table_columns(&part.block))))
                    lines:(memo(move || told::found(part.with(|part| told::table_lines(&part.block)), &panels.search.get())))
        Kind::Controls
            report_controls panels:panels controls:(memo(move || part.with(|part| told::controls(&part.block))))
    if let Some(left_out) = $left_out
        text @muted "{$left_out}"

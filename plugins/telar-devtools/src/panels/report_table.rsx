[logic]
use telar::ControlSize;
use telar_components::{
    CellProps, EmptyStateProps, TableColumnProps, TableProps, TableRowProps, TableTokens, cell,
    empty_state, table, table_column, table_row,
};

use super::said::{SaidProps, said};
use super::told::{Column, Line, Said, fitted};
use crate::state::Panels;
use crate::strings::{self, NO_ROWS, NOTHING_FOUND};

const SIZE: ControlSize = ControlSize::Small;
/// How many lines are shown before the table scrolls.
const MOST_LINES: usize = 8;
/// How many lines' room the words in place of the lines take.
const LINES_WHEN_EMPTY: usize = 2;

/// Lines under a header that sorts them, of a panel's own table or of its history. Choosing one opens it.
pub(crate) struct Props {
    pub panels: Panels,
    #[props(into)]
    pub label: Reactive<String>,
    pub columns: Memo<Vec<Column>>,
    pub lines: Memo<Vec<Line>>,
}

let panels = props.panels;
let lines = props.lines;
let laid = signal(Rect::default());
let columns = memo(move || fitted(props.columns.get(), laid.get().width));
let height = move || {
    let shown = match lines.with(Vec::len) {
        0 => LINES_WHEN_EMPTY,
        count => count.min(MOST_LINES),
    };
    // Each row takes whole cells on a surface of them, so the rows are taller together than their heights added up.
    let row = telar::surface_conventions()
        .grid
        .snap_size_y(TableTokens::current().row_height(SIZE));
    row * (shown + 1) as f32
};
let nothing = move || match panels.search.with(|search| search.trim().is_empty()) {
    true => strings::text(NO_ROWS),
    false => strings::text(NOTHING_FOUND),
};

[view]
col min_width:0 track_rect:laid height:(height())
    table selection:(panels.opening()) label:$props.label size:SIZE
        for (at, column) in columns.get().into_iter().enumerate()
            table_column key:at label:(column.label.clone()) fixed:(column.fixed()) align:(column.align()) heads_rows:(column.heads_rows) sortable resizable
        for line in $lines key line.opens.clone()
            table_row
                for at in 0..$line.cells.len() key *at
                    let at = at.peek()
                    let value = memo(move || line.with(|line| line.cells.get(at).cloned()).unwrap_or_else(Said::nothing))
                    cell column:at text:$value.text value:$value.sort
                        said value:value whole:false
        empty_state slot:"empty" title:(nothing()) size:SIZE

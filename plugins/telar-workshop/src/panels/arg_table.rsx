[logic]
use std::num::NonZeroU16;

use telar::ReadSignal;
use telar::preview::host::{ArgState, Args};
use telar_components::{ButtonProps, TooltipProps, button, tooltip};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::panels::arg_editor::{ArgEditorProps, arg_editor};
use crate::panels::controls::{default_text, type_text};
use crate::panels::editors::{Binding, Editor};
use crate::panels::table_cell::{TableCellProps, table_cell};
use crate::strings::{
    self, COLUMN_DEFAULT, COLUMN_DESCRIPTION, COLUMN_NAME, COLUMN_VALUE, RESET, RESET_ARG,
};

/// As many lines as the name and the type take, so a long doc does not stretch its row.
const DOC_LINES: NonZeroU16 = NonZeroU16::new(2).unwrap();
const HEADINGS: [&str; 4] = [
    COLUMN_NAME,
    COLUMN_VALUE,
    COLUMN_DEFAULT,
    COLUMN_DESCRIPTION,
];

/// The args of a preview, one row each: its name over its type, its editor, its default, its doc and, while it holds something else, the way back to the default. Nothing until the preview reads an arg, and as tall as its rows, for what holds it to scroll.
///
/// One grid, its cells laid straight into it rather than into a box per row, so each column takes the width of its widest cell across every row. The columns never shrink below what they need, so a table too wide scrolls rather than overlapping; an editor is never cut at all, and the doc takes the rest and gives it up first.
pub(crate) struct Props {
    pub args: Args,
}

let args = props.args;
let has_args = {
    let args = args.clone();
    memo(move || !args.states().is_empty())
};

[style]
use crate::styles::mono;

[view]
col
    if $has_args
        grid cols(auto content auto minmax(160 1fr) auto)
            for (at, heading) in HEADINGS.into_iter().enumerate()
                table_cell first:(at == 0)
                    text "{strings::text(&heading)}" color:(use_workbench_tokens().text_muted)
            table_cell last
            for arg in args.states() key (arg.name, format!("{:?}", arg.control))
                view arg with:(arg, Binding::new(&args, arg))

[view "arg" with:(arg: ReadSignal<ArgState>, bound: Binding)]
let held = arg.peek()
let (name, doc) = (held.name, held.doc)
table_cell first
    col gap:(WORKBENCH_GRID / 4.0)
        text "{$arg.name}" font_weight:semibold
        text @mono "{type_text(&$arg)}" color:(use_workbench_tokens().text_muted)
arg_editor name:name state:bound.state editor:(Editor::new(&bound, held.control))
table_cell
    text @mono "{default_text(&$arg)}" color:(use_workbench_tokens().text_muted)
table_cell
    if !doc.is_empty()
        tooltip text:name description:doc grow:1 align_self:stretch
            text "{doc}" grow:1 basis:0 min_width:0 max_lines:DOC_LINES ellipsis color:(use_workbench_tokens().text_muted)
table_cell last
    row
        if $arg.edited && $arg.default.is_some()
            button label:(strings::text(RESET)) variant:ghost tone:ink a11y_label:(strings::text_with(RESET_ARG, name)) on_press:(move |_| bound.reset())

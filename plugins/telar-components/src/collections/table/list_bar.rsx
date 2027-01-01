[logic]
use crate::collections::table::header_menu::{HeaderMenuProps, header_menu};
use crate::collections::table::list_form::arrow_of;
use crate::collections::table::table_state::{Table, TableTokens, bar_lane};
use crate::controls::button::button::{ButtonProps, button};
use crate::overlays::tooltip::tooltip::{TooltipProps, tooltip};
use crate::shared::rows::RowKey;
use crate::shared::{self, MarkProps, mark};
use telar::{NodeId, Variant};

/// What stands over the rows of a table drawn as a list, in place of the header its columns have no room for: what it is called, and the button that says what orders the rows and which way, and opens the menu of every column that does.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// What it is called, drawn and not heard, since the rows under it are called so.
    pub label: Reactive<String>,
    /// Leaves it undrawn, the button alone at the end.
    pub label_hidden: bool,
    /// The box the table stands in.
    pub host: RwSignal<Option<NodeId>>,
}

let (table, label, host) = (props.table, props.label, props.host);
let label_hidden = props.label_hidden;
let size = table.size();
let inset = TableTokens::current().pad_x(size);
let sorted = Reactive::of(move || table.first_sort().map(|(_, direction)| direction));
let arrow = Reactive::of(move || sorted.get().map(arrow_of));

[view]
col shrink:0
    row align:center justify:end gap:(shared::gap_md(size)) pad_y:(shared::gap_lg(size)) pad_start:(inset) pad_end:(inset + bar_lane())
        if !label_hidden
            text "{label.get()}" a11y:hidden grow:1 shrink:1 min_width:0 max_lines:1 ellipsis text_wrap:nowrap font_size:(size.text_scale())em font_weight:$theme.font_weight_strong
        header_menu table:table host:host
            tooltip slot:"trigger" text:(table.sorted_words()) size:size
                button label:(table.order_words()) variant:(Variant::Outline) tone:ink size:size open_mark:(Template::empty())
                    row slot:"trailing" align:center
                        if let Some(arrow) = $arrow
                            mark name:arrow size:size
    box height:(shared::border_width()) fill:(shared::border())

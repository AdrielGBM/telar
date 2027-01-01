[logic]
use crate::collections::list::item::{ItemProps, ItemToggle, item};
use crate::collections::table::table_state::Table;
use crate::overlays::menu::asked_menu::{AskedMenuProps, asked_menu};
use crate::shared::rows::RowKey;
use crate::strings;
use telar::{NodeId, SortDirection};

/// What a row of a header's menu is named by, since those shown follow how the rows are sorted.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum HeaderRow {
    Ascending,
    Descending,
    Add,
    Stop,
}

/// The menu of the header it was asked for on: each way its column can sort the rows, the one it does checked, and then, where others sort them and it does not, adding it after them, or where it does, no longer sorting by it.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The box the table stands in.
    pub host: RwSignal<Option<NodeId>>,
}

let (table, host) = (props.table, props.host);
let size = table.size();
let way = move |direction| table.asked_direction().is(Some(direction));

[view]
asked_menu asked:table.header_menu owner:host size:size
    item key:HeaderRow::Ascending size:size label:(strings::text(strings::SORT_ASCENDING)) toggle:(ItemToggle::Radio) selected:(way(SortDirection::Ascending))
    item key:HeaderRow::Descending size:size label:(strings::text(strings::SORT_DESCENDING)) toggle:(ItemToggle::Radio) selected:(way(SortDirection::Descending))
    if table.asked_direction().get().is_some()
        item key:HeaderRow::Stop size:size label:(strings::text(strings::STOP_SORTING)) on_press:(move |_| table.asked_direction().set(None))
    else if table.is_sorted()
        item key:HeaderRow::Add size:size label:(strings::text(strings::ADD_TO_SORT)) on_press:(move |_| table.add_asked_to_sort())

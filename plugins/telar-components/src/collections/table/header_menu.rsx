[logic]
use crate::collections::list::item::{ItemProps, ItemToggle, item};
use crate::collections::table::column_order::{LineEnd, MoveWay};
use crate::collections::table::table_state::Table;
use crate::layout::separator::separator::{SeparatorProps, separator};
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
    Before,
    After,
    PinToStart,
    PinToEnd,
    Unpin,
    Group,
    Ungroup,
    Choose,
}

/// The menu of the header it was asked for on: for a column that sorts the rows, each way it can, the one it does checked, and then, where others sort them and it does not, adding it after them, or where it does, no longer sorting by it; for one that can be moved, moving it past the one before it or the one after, grayed where there is none; for one that can be pinned, pinning it at the edges it is not held at, and letting it go; for one the rows can be grouped by, grouping them by it inside the groups there are, or no longer; and where cells are chosen, choosing all of its.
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
    if table.asked_sorts()
        item key:HeaderRow::Ascending size:size label:(strings::text(strings::SORT_ASCENDING)) toggle:(ItemToggle::Radio) selected:(way(SortDirection::Ascending))
        item key:HeaderRow::Descending size:size label:(strings::text(strings::SORT_DESCENDING)) toggle:(ItemToggle::Radio) selected:(way(SortDirection::Descending))
        if table.asked_direction().get().is_some()
            item key:HeaderRow::Stop size:size label:(strings::text(strings::STOP_SORTING)) on_press:(move |_| table.asked_direction().set(None))
        else if table.is_sorted()
            item key:HeaderRow::Add size:size label:(strings::text(strings::ADD_TO_SORT)) on_press:(move |_| table.add_asked_to_sort())
    if table.asked_moves()
        if table.asked_sorts()
            separator
        item key:HeaderRow::Before size:size label:(strings::text(strings::MOVE_BEFORE)) disabled:(!table.can_move_asked(MoveWay::Before)) on_press:(move |_| table.move_asked(MoveWay::Before))
        item key:HeaderRow::After size:size label:(strings::text(strings::MOVE_AFTER)) disabled:(!table.can_move_asked(MoveWay::After)) on_press:(move |_| table.move_asked(MoveWay::After))
    if table.asked_pins()
        if table.asked_sorts() || table.asked_moves()
            separator
        if table.asked_edge() != Some(LineEnd::Start)
            item key:HeaderRow::PinToStart size:size label:(strings::text(strings::PIN_TO_START)) on_press:(move |_| table.pin_asked(Some(LineEnd::Start)))
        if table.asked_edge() != Some(LineEnd::End)
            item key:HeaderRow::PinToEnd size:size label:(strings::text(strings::PIN_TO_END)) on_press:(move |_| table.pin_asked(Some(LineEnd::End)))
        if table.asked_edge().is_some()
            item key:HeaderRow::Unpin size:size label:(strings::text(strings::UNPIN)) on_press:(move |_| table.pin_asked(None))
    if table.asked_groups()
        if table.asked_sorts() || table.asked_moves() || table.asked_pins()
            separator
        if table.groups_by_asked()
            item key:HeaderRow::Ungroup size:size label:(strings::text(strings::STOP_GROUPING)) on_press:(move |_| table.group_by_asked(false))
        else
            item key:HeaderRow::Group size:size label:(strings::text(strings::GROUP_BY_COLUMN)) on_press:(move |_| table.group_by_asked(true))
    if let Some(cells) = table.cells
        if table.asked_sorts() || table.asked_moves() || table.asked_pins() || table.asked_groups()
            separator
        item key:HeaderRow::Choose size:size label:(strings::text(strings::SELECT_COLUMN)) on_press:(move |_| table.choose_asked_column(cells))

[logic]
use crate::collections::list::item::{ItemProps, ItemToggle, item};
use crate::collections::table::column_order::{LineEnd, MoveWay};
use crate::collections::table::list_form::arrow_of;
use crate::collections::table::table_state::{Column, Table};
use crate::layout::separator::separator::{SeparatorProps, separator};
use crate::overlays::menu::asked_menu::{AskedMenuProps, asked_menu};
use crate::overlays::menu::menu::{MenuProps, menu};
use crate::overlays::menu::menu_panel::{SubmenuProps, submenu};
use crate::shared::rows::RowKey;
use crate::shared::{MarkProps, mark};
use crate::strings;
use telar::__markup::Leased;
use telar::{Align, NodeId, SortDirection};

/// What a row of a header's menu is named by, beside the column it is about, since those shown follow how the rows are sorted.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum HeaderRow {
    Column,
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
///
/// Dropped from a control in its `trigger` slot, over a list that draws no header, it holds each column that sorts or groups the rows, drawn in a row or not, and in each what its header's menu does to them.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The box the table stands in.
    pub host: RwSignal<Option<NodeId>>,
    /// The control the menu of every header drops from, over a list. Nothing (the default) is the menu of the one header it was asked for on.
    #[props(default)]
    pub trigger: Children,
}

let (table, host) = (props.table, props.host);
let size = table.size();
let trigger = props.trigger;
let way =
    move |about: Reactive<Option<C>>, direction| table.direction_of(about).is(Some(direction));
let asked = Reactive::of(move || table.asked_about.get());
let named =
    move |about: Reactive<Option<C>>, row: HeaderRow| (telar::untrack(|| about.get()), row);
let ordering = Reactive::of(move || {
    let orders = |column: &&Leased<Column<K, C>>| column.is_sortable() || column.is_groupable();
    table
        .every
        .with(|every| Vec::from_iter(every.iter().filter(orders).cloned()))
});

let act = move |(about, row): (Option<C>, HeaderRow)| {
    let about = Reactive::constant(about);
    match row {
        HeaderRow::Add => table.add_to_sort(about),
        HeaderRow::Stop => table.direction_of(about).set(None),
        HeaderRow::Before => table.move_asked(MoveWay::Before),
        HeaderRow::After => table.move_asked(MoveWay::After),
        HeaderRow::PinToStart => table.pin_asked(Some(LineEnd::Start)),
        HeaderRow::PinToEnd => table.pin_asked(Some(LineEnd::End)),
        HeaderRow::Unpin => table.pin_asked(None),
        HeaderRow::Group => table.group_by(about, true),
        HeaderRow::Ungroup => table.group_by(about, false),
        HeaderRow::Choose => {
            if let Some(cells) = table.cells {
                table.choose_asked_column(cells);
            }
        }
        // A radio writes which way it sorts itself, and a column only opens.
        HeaderRow::Ascending | HeaderRow::Descending | HeaderRow::Column => {}
    }
};

[view]
if trigger.is_handed()
    menu align:(Align::End) size:size on_activate:act trigger:(trigger.clone())
        for column in $ordering key (Some(column.key.clone()), HeaderRow::Column)
            let about = Reactive::constant(Some(column.peek().key.clone()))
            submenu size:size label:(column.peek().label())
                row slot:"leading"
                    if let Some(arrow) = table.direction_of(about).get().map(arrow_of)
                        mark name:arrow size:size
                view sorting with:(about)
                if table.can_sort_by(about) && table.can_group_by(about)
                    separator
                view grouping with:(about)
else
    asked_menu asked:table.header_menu owner:host size:size on_activate:act
        view sorting with:(asked)
        if table.asked_moves()
            if table.can_sort_by(asked)
                separator
            item key:(named(asked, HeaderRow::Before)) size:size label:(strings::text(strings::MOVE_BEFORE)) disabled:(!table.can_move_asked(MoveWay::Before))
            item key:(named(asked, HeaderRow::After)) size:size label:(strings::text(strings::MOVE_AFTER)) disabled:(!table.can_move_asked(MoveWay::After))
        if table.asked_pins()
            if table.can_sort_by(asked) || table.asked_moves()
                separator
            if table.asked_edge() != Some(LineEnd::Start)
                item key:(named(asked, HeaderRow::PinToStart)) size:size label:(strings::text(strings::PIN_TO_START))
            if table.asked_edge() != Some(LineEnd::End)
                item key:(named(asked, HeaderRow::PinToEnd)) size:size label:(strings::text(strings::PIN_TO_END))
            if table.asked_edge().is_some()
                item key:(named(asked, HeaderRow::Unpin)) size:size label:(strings::text(strings::UNPIN))
        if table.can_group_by(asked)
            if table.can_sort_by(asked) || table.asked_moves() || table.asked_pins()
                separator
        view grouping with:(asked)
        if table.cells.is_some()
            if table.can_sort_by(asked) || table.asked_moves() || table.asked_pins() || table.can_group_by(asked)
                separator
            item key:(named(asked, HeaderRow::Choose)) size:size label:(strings::text(strings::SELECT_COLUMN))

[view "sorting" with:(about: Reactive<Option<C>>)]
if table.can_sort_by(about)
    item key:(named(about, HeaderRow::Ascending)) size:size label:(strings::text(strings::SORT_ASCENDING)) toggle:(ItemToggle::Radio) selected:(way(about, SortDirection::Ascending))
    item key:(named(about, HeaderRow::Descending)) size:size label:(strings::text(strings::SORT_DESCENDING)) toggle:(ItemToggle::Radio) selected:(way(about, SortDirection::Descending))
    if table.direction_of(about).get().is_some()
        item key:(named(about, HeaderRow::Stop)) size:size label:(strings::text(strings::STOP_SORTING))
    else if table.is_sorted()
        item key:(named(about, HeaderRow::Add)) size:size label:(strings::text(strings::ADD_TO_SORT))

[view "grouping" with:(about: Reactive<Option<C>>)]
if table.can_group_by(about)
    if table.groups_by(about)
        item key:(named(about, HeaderRow::Ungroup)) size:size label:(strings::text(strings::STOP_GROUPING))
    else
        item key:(named(about, HeaderRow::Group)) size:size label:(strings::text(strings::GROUP_BY_COLUMN))

[logic]
use crate::collections::table::column_order::LineEnd;
use crate::collections::table::table_state::{Column, Table, TableTokens};
use crate::shared;
use crate::shared::rows::RowKey;
use telar::__markup::Leased;
use telar::{Border, Color, Direction, ShapeStyle};

/// What a cell pinned at an edge of the view stands on, drawn under what it shows: the table's surface, which nothing scrolled under it shows through, washed as its row or the cell is, and on the innermost a line along its inner edge while something is scrolled under it. The one at the edge runs on under the lane of the scroll's bar.
pub(crate) struct Props<K: RowKey, C: RowKey> {
    /// The table.
    pub table: Table<K, C>,
    /// The cell's column.
    pub column: Leased<Column<K, C>>,
    /// What the row or the cell is washed with.
    #[props(some, default)]
    pub wash: Option<Reactive<Option<Color>>>,
    /// Whether the line under the headers runs along its bottom.
    #[props(default)]
    pub heads: bool,
}

let (table, heads) = (props.table, props.heads);
let wash = props.wash.unwrap_or_else(|| Reactive::constant(None));
let place = props.column.cell;
let pin = memo(move || place.get().pin);
let lined = memo(move || table.lined_edge(pin.get()));
let outward = move |edge: LineEnd| {
    let lane = table.bar_lane();
    let out = match edge {
        LineEnd::Start => lane.start,
        LineEnd::End => lane.end,
    };
    let outermost = pin
        .get()
        .is_some_and(|pin| pin.outermost && pin.edge == edge);
    (if outermost { -out } else { 0.0 }, outermost)
};
let radius = move |edge| match outward(edge).1 && table.cells.is_none() {
    true => TableTokens::current().radius(),
    false => 0.0,
};
let ruled = Handler::from(move |style: RectStyle, _: Rect| {
    let width = shared::border_width();
    let on_the_right = lined
        .get()
        .map(|edge| (edge == LineEnd::Start) == (table.direction.get() == Direction::Ltr));
    let side = |right: bool| {
        if on_the_right == Some(right) {
            width
        } else {
            0.0
        }
    };
    let bottom = if heads { width } else { 0.0 };
    style.with_border(Border::per_side(
        shared::border(),
        0.0,
        side(true),
        bottom,
        side(false),
    ))
});

[view]
box absolute input_transparent shown:($pin.is_some()) inset_top:0 inset_bottom:0 inset_start:(outward(LineEnd::Start).0) inset_end:(outward(LineEnd::End).0)
        fill:(shared::surface()) surface:(Some(ruled))
    box absolute:fill input_transparent fill:$wash radius_start:(radius(LineEnd::Start)) radius_end:(radius(LineEnd::End))

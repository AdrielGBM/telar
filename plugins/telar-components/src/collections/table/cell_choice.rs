//! The cells of a [`table`](crate::table) as a person chooses them: by a press, a stroke of the mouse or of a finger held on one, and the keys.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::{
    Announcement, AtDisposal, Binding, ChordModifiers, ConsumedKeys, Direction, HeldStroke,
    HoldStroke, Key, Memo, ModifiersState, NamedKey, NodeId, OwnerCell, Pace, Paced, PointerButton,
    PressedBy, RwSignal, ScrollEdge, StrokeEvent, TAP_SLOP, layout_signal, memo, untrack,
};

use crate::collections::table::cell_ranges::{CellRange, CellRanges, Chosen};
use crate::collections::table::content::{LineKey, TableLine};
use crate::collections::table::pipeline::Lines;
use crate::collections::table::table_state::{CellAt, Columns, Table};
use crate::overlays::menu::context_menu::{ContextMenuContext, MenuPlace};
use crate::shared::collection::GridCell;
use crate::shared::rows::{Line, RowKey, selects_all};
use crate::strings;

/// How long the keys rest before a reader is told how large what they stretched is.
const SETTLES_AFTER: Duration = Duration::from_millis(500);

/// The cells chosen of a table whose cells are, and the stroke choosing them.
pub(crate) struct CellChoice<K: RowKey, C: RowKey> {
    pub(crate) ranges: Binding<CellRanges<K, C>>,
    chosen: Memo<Chosen>,
    /// The rows, whatever else the table shows among them.
    pub(crate) rows: Memo<Lines<K, C>>,
    columns: Columns<K, C>,
    stroke: OwnerCell<Option<HeldStroke>>,
    said: RwSignal<Announcement>,
    settling: OwnerCell<Paced<()>>,
    /// Whether the press that holds the stroke has chosen what it chooses, its release then choosing nothing more.
    stroked: OwnerCell<bool>,
    /// The menu around the table, which a finger held on a cell and lifted without moving asks for.
    menu: Option<ContextMenuContext>,
}

impl<K: RowKey, C: RowKey> Clone for CellChoice<K, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey, C: RowKey> Copy for CellChoice<K, C> {}

impl<K: RowKey, C: RowKey> CellChoice<K, C> {
    /// What `ranges` chooses of the rows among `lines`, on whatever page, in `columns`, told to a reader through `said`.
    pub(crate) fn new(
        ranges: Binding<CellRanges<K, C>>,
        lines: Memo<Lines<K, C>>,
        columns: Columns<K, C>,
        said: RwSignal<Announcement>,
    ) -> Self {
        let rows = rows_among(lines);
        let settling = Pace::debounce(SETTLES_AFTER).run(AtDisposal::Cancel, move |()| {
            say_size(&untrack(|| cells_of(ranges, rows, columns)), said)
        });
        Self {
            ranges,
            chosen: memo(move || cells_of(ranges, rows, columns)),
            rows,
            columns,
            stroke: OwnerCell::new(None),
            said,
            settling: OwnerCell::new(settling),
            stroked: OwnerCell::new(false),
            menu: telar::use_membership::<ContextMenuContext>(),
        }
    }

    /// Whether the cell `at` is chosen, followed.
    pub(crate) fn holds(&self, at: &CellAt<K, C>) -> bool {
        let row = at.row.as_ref().entry();
        let row = row.and_then(|row| self.rows.with(|rows| rows.position(row)));
        let column = self
            .columns
            .with(|columns| columns.iter().position(|shown| shown.key == at.column));
        let place = row.zip(column);
        self.chosen
            .with(|chosen| place.is_some_and(|(row, column)| chosen.holds(row, column)))
    }

    /// The cells chosen as of the last write, which the memo of them follows only once what wrote it is done.
    pub(crate) fn chosen_now(&self) -> Chosen {
        untrack(|| cells_of(self.ranges, self.rows, self.columns))
    }

    /// Whether any range chooses a cell that is shown, followed.
    pub(crate) fn chooses_any(&self) -> bool {
        self.chosen.with(|chosen| chosen.blocks().next().is_some())
    }

    /// Tells a reader `words` of the cells.
    pub(crate) fn say(&self, words: String) {
        self.settling.get().cancel();
        self.said.update(|said| said.say(words));
    }

    /// Chooses the cells of `range` alone.
    pub(crate) fn only(&self, range: CellRange<K, C>) {
        self.ranges.set_if_changed(range.into());
    }

    /// Stretches the last range to the cell `to`, or chooses those from `from` to it alone where there is no such range that is shown and bounded.
    fn stretch(&self, from: (&K, &C), to: (&K, &C)) {
        let stretches = self.chosen_now().last().is_some()
            && self.ranges.peek_with(|ranges| {
                let last = ranges.ranges().last();
                last.is_some_and(|last| *last != CellRange::every())
            });
        let mut ranges = match stretches {
            true => self.ranges.peek(),
            false => CellRange::cell(from.0, from.1).into(),
        };
        ranges.stretch(to);
        self.ranges.set_if_changed(ranges);
    }

    /// Chooses the cell `at` beside the others, or takes it away from them where it is chosen.
    fn turn(&self, at: &CellAt<K, C>) {
        let Some((row, column)) = corner(Some(at)) else {
            return;
        };
        let mut ranges = self.ranges.peek();
        ranges.push(CellRange {
            takes_away: untrack(|| self.holds(at)),
            ..CellRange::cell(row, column)
        });
        self.ranges.set_if_changed(ranges);
    }

    /// Chooses the cell `at` alone, as the cursor walks to it. The header is no cell to choose, and leaves those chosen.
    pub(crate) fn follow(&self, at: &CellAt<K, C>) {
        if let Some((row, column)) = corner(Some(at)) {
            self.only(CellRange::cell(row, column));
        }
    }

    /// What a press on the cell `at` with `modifiers` held does, the cursor resting `on` a cell before it: chooses it alone, or stretches the last range to it with Shift, or with the primary modifier turns it, answering whether it chose it alone.
    pub(crate) fn press(
        &self,
        at: &CellAt<K, C>,
        on: Option<&CellAt<K, C>>,
        modifiers: ModifiersState,
    ) -> bool {
        if modifiers.is_shift {
            if let Some(to) = corner(Some(at)) {
                self.stretch(corner(on).unwrap_or(to), to);
                self.say_size_now();
            }
        } else if modifiers.is_primary(telar::keyboard_convention()) {
            self.turn(at);
        } else {
            self.follow(at);
            return true;
        }
        false
    }

    /// Whether the press `by` a pointer on the cell `at` is the end of the stroke that chose what it chose, and so chooses nothing more.
    pub(crate) fn ends_stroke(&self, at: &CellAt<K, C>, by: PressedBy) -> bool {
        let by_pointer = matches!(by, PressedBy::Mouse | PressedBy::Touch);
        if !by_pointer || corner(Some(at)).is_none() {
            return false;
        }
        let stroked = self.stroked.get();
        self.stroked.update(|stroked| *stroked = false);
        stroked
    }

    /// Tells a reader now how large the last range is, as one pressed or let go of is at once.
    pub(crate) fn say_size_now(&self) {
        self.settling.get().cancel();
        say_size(&self.chosen_now(), self.said);
    }

    /// Lets go of the stroke choosing cells.
    fn let_go(&self) {
        self.stroke.update(|stroke| *stroke = None);
    }
}

/// The rows among `lines`, or the very lines where they are all rows.
fn rows_among<K: RowKey, C: RowKey>(lines: Memo<Lines<K, C>>) -> Memo<Lines<K, C>> {
    let is_row = |line: &Rc<TableLine<K, C>>| line.row_key().is_some();
    memo(move || {
        lines.with(|lines| match lines.iter().all(is_row) {
            true => lines.clone(),
            false => lines.view(is_row),
        })
    })
}

/// The cells `ranges` chooses of `rows` in `columns`, followed.
fn cells_of<K: RowKey, C: RowKey>(
    ranges: Binding<CellRanges<K, C>>,
    rows: Memo<Lines<K, C>>,
    columns: Columns<K, C>,
) -> Chosen {
    let (rows, columns) = (rows.get(), columns.get());
    let column = |key: &C| columns.iter().position(|column| column.key == *key);
    ranges.with(|ranges| {
        Chosen::of(
            ranges,
            (rows.len(), &|key: &K| {
                rows.position(&LineKey::Row(key.clone()))
            }),
            (columns.len(), &column),
        )
    })
}

/// The row and the column of a cell of a row.
fn corner<K, C>(at: Option<&CellAt<K, C>>) -> Option<(&K, &C)> {
    let at = at?;
    Some((at.row.as_ref().entry()?.row()?, &at.column))
}

/// Tells a reader how many rows and columns the last range holds, where that is more than one cell and it chooses them.
fn say_size(chosen: &Chosen, said: RwSignal<Announcement>) {
    let Some(last) = chosen.last().filter(|last| last.chooses()) else {
        return;
    };
    let (rows, columns) = (last.rows.clone().count(), last.columns.clone().count());
    if rows * columns > 1 {
        said.update(|said| said.say(size_words(rows, columns)));
    }
}

fn counted(count: usize, one: &str, many: &str) -> String {
    match count {
        1 => strings::text(one),
        count => strings::text_with(many, &[("count", &count.to_string())]),
    }
}

/// `rows` in words.
pub(crate) fn counted_rows(rows: usize) -> String {
    counted(rows, strings::ONE_ROW, strings::ROWS)
}

fn size_words(rows: usize, columns: usize) -> String {
    let rows = counted_rows(rows);
    let columns = counted(columns, strings::ONE_COLUMN, strings::COLUMNS);
    strings::text_with(strings::CELLS_BY, &[("rows", &rows), ("columns", &columns)])
}

/// The keys a grid keeps besides its others while its cells are chosen: Escape, the arrows with Shift and the primary modifier, and Space with Ctrl.
pub(crate) fn cell_keys() -> ConsumedKeys {
    let to_an_edge = telar::keyboard_convention()
        .primary_chord()
        .with(ChordModifiers::SHIFT);
    ConsumedKeys::ESCAPE
        | ConsumedKeys::ARROWS.chord(to_an_edge)
        | ConsumedKeys::SPACE.chord(ChordModifiers::CTRL)
}

/// Where a key takes the cell a range is stretched to.
#[derive(Clone, Copy)]
enum Stretch {
    Row { onward: bool, to_the_edge: bool },
    Column { onward: bool, to_the_edge: bool },
    Page { onward: bool },
    Corner { last: bool },
}

impl Stretch {
    fn of(key: &NamedKey, modifiers: ModifiersState, direction: Direction) -> Option<Self> {
        if !modifiers.is_shift || modifiers.is_alt {
            return None;
        }
        let to_the_edge = modifiers.is_primary(telar::keyboard_convention());
        let corner = modifiers.is_ctrl || modifiers.is_meta;
        if corner && !to_the_edge && !matches!(key, NamedKey::Home | NamedKey::End) {
            return None;
        }
        Some(match key {
            NamedKey::ArrowDown | NamedKey::ArrowUp => Self::Row {
                onward: *key == NamedKey::ArrowDown,
                to_the_edge,
            },
            NamedKey::ArrowRight | NamedKey::ArrowLeft => Self::Column {
                onward: (*key == NamedKey::ArrowRight) == (direction == Direction::Ltr),
                to_the_edge,
            },
            NamedKey::PageDown | NamedKey::PageUp if !corner => Self::Page {
                onward: *key == NamedKey::PageDown,
            },
            NamedKey::Home | NamedKey::End if corner => Self::Corner {
                last: *key == NamedKey::End,
            },
            NamedKey::Home | NamedKey::End => Self::Column {
                onward: *key == NamedKey::End,
                to_the_edge: true,
            },
            _ => return None,
        })
    }
}

/// What a stroke that chooses cells began as.
enum Began<K, C> {
    /// The mouse pressed with these modifiers held, the cursor on a cell before it.
    Pressed {
        on: Option<CellAt<K, C>>,
        modifiers: ModifiersState,
    },
    /// A finger held where it landed.
    Held,
}

impl<K: RowKey, C: RowKey> Table<K, C> {
    /// What `key` does where cells are chosen, with the cursor on `column` of `line` of `rows`: with Shift an arrow, a page or an edge stretches the last range from the cursor, Ctrl with Space chooses the cursor's column, Shift with Space its row and Space alone its cell, the primary modifier with A every cell, and Escape leaves the cursor's alone. Answers whether it took the key, which is otherwise the grid's.
    pub(crate) fn cell_key(
        &self,
        cells: CellChoice<K, C>,
        key: &Key,
        rows: &Lines<K, C>,
        (line, column): (Line, usize),
        direction: Direction,
    ) -> bool {
        let modifiers = telar::modifiers();
        let columns = self.columns.peek();
        let of_column = &columns[column].key;
        let of_row = line.entry().and_then(|at| rows[at].row_key());
        match (key, of_row) {
            (Key::Char(_), _) if selects_all() => {
                cells.only(CellRange::every());
                cells.say_size_now();
                true
            }
            (Key::Named(NamedKey::Space), _) if modifiers.is_ctrl && !modifiers.is_shift => {
                cells.only(CellRange::column(of_column));
                cells.say_size_now();
                true
            }
            (Key::Named(NamedKey::Space), Some(row)) => {
                match modifiers.is_shift {
                    true => cells.only(CellRange::row(row)),
                    false => cells.only(CellRange::cell(row, of_column)),
                }
                cells.say_size_now();
                true
            }
            (Key::Named(NamedKey::Escape), Some(row)) => {
                let cursor = CellRange::cell(row, of_column).into();
                let clears = cells
                    .ranges
                    .peek_with(|ranges| !ranges.is_empty() && *ranges != cursor);
                if clears {
                    cells.ranges.set(cursor);
                }
                clears
            }
            (Key::Named(named), Some(row)) => {
                let Some(stretch) = Stretch::of(named, modifiers, direction) else {
                    return false;
                };
                let (to, across) = self.stretched(stretch, rows, line, column);
                let to_column = &columns[across].key;
                let onward = to >= line.entry().unwrap_or(0);
                let is_row = |at: usize| rows[at].row_key().is_some();
                let Some(to) = rows.nearest_where(to, onward, &is_row) else {
                    return true;
                };
                if let Some(reached) = rows[to].row_key() {
                    cells.stretch((row, of_column), (reached, to_column));
                }
                let grid = self.grid();
                let to = Line::Entry(to);
                grid.walk_line(rows, to, to_column.clone(), line.entry(), false);
                if let Some(at) = grid.cursor() {
                    self.reveal_across(&at);
                }
                cells.settling.get().call(());
                true
            }
            _ => false,
        }
    }

    /// The row and the column `stretch` goes to from `column` of `line`, staying under the header and among the columns.
    fn stretched(
        &self,
        stretch: Stretch,
        rows: &Lines<K, C>,
        line: Line,
        column: usize,
    ) -> (usize, usize) {
        let at = line.entry().unwrap_or(0);
        let (last_row, last_column) = (rows.len() - 1, self.columns.peek().len() - 1);
        let step =
            |at: usize, last: usize, onward: bool, to_the_edge: bool| match (onward, to_the_edge) {
                (true, true) => last,
                (false, true) => 0,
                (true, false) => (at + 1).min(last),
                (false, false) => at.saturating_sub(1),
            };
        match stretch {
            Stretch::Row {
                onward,
                to_the_edge,
            } => (step(at, last_row, onward, to_the_edge), column),
            Stretch::Column {
                onward,
                to_the_edge,
            } => (at, step(column, last_column, onward, to_the_edge)),
            Stretch::Page { onward } => {
                let to = self.grid().page_line(rows, line, onward);
                (to.and_then(Line::entry).unwrap_or(0), column)
            }
            Stretch::Corner { last: true } => (last_row, last_column),
            Stretch::Corner { last: false } => (0, 0),
        }
    }

    /// Chooses, as the mouse pressed in the rows, which stand in `within`, moves on to other cells, every one from the cell pressed to it: alone, or with Shift from where the last range starts, or beside the others with the primary modifier, which takes them away where the cell pressed was chosen. A stroke that begins on a cell holding controls is theirs, and a finger scrolls.
    pub(crate) fn drag_cells(&self, within: NodeId) {
        let Some(cells) = self.cells else {
            return;
        };
        cells.stroked.update(|stroked| *stroked = false);
        if telar::pointer_is_finger() {
            return;
        }
        let (held, point) = (telar::pointer_buttons(), telar::pointer_position());
        if !held.primary || held.secondary || held.auxiliary {
            return;
        }
        let Some((at, point)) = point.and_then(|point| Some((self.cell_at(within, point)?, point)))
        else {
            return;
        };
        if untrack(|| self.controls.at(Some(&at))).is_some() {
            return;
        }
        let began = Began::Pressed {
            on: self.grid().cursor(),
            modifiers: telar::modifiers(),
        };
        self.hold_stroke(cells, within, (at, point), began);
    }

    /// Chooses the cell under the finger held on the rows, which stand in `within`, and as it moves every one from there to it; lifted where it was held, it asks for the menu around the table.
    pub(crate) fn hold_cells(&self, within: NodeId) {
        let Some(cells) = self.cells else {
            return;
        };
        let point = telar::pointer_position();
        let Some((at, point)) = point.and_then(|point| Some((self.cell_at(within, point)?, point)))
        else {
            return;
        };
        self.hold_stroke(cells, within, (at, point), Began::Held);
    }

    /// Follows the pointer from the cell `from`, pressed at a point, choosing every one from there to each it reaches once it has moved past a tap's slop and off that cell, and what was chosen before again where the stroke is canceled.
    fn hold_stroke(
        &self,
        cells: CellChoice<K, C>,
        within: NodeId,
        (from, pressed): (CellAt<K, C>, (f32, f32)),
        began: Began<K, C>,
    ) {
        let grid = self.grid();
        let before = cells.ranges.peek();
        let edge = match began {
            Began::Pressed { .. } => ScrollEdge::Past,
            Began::Held => {
                cells.follow(&from);
                grid.put_cursor(&from);
                grid.take_focus();
                ScrollEdge::AndPast
            }
        };
        let (table, moves) = (*self, Cell::new(false));
        let follow = move |heard| match heard {
            StrokeEvent::Moved(to) => {
                if !moves.get() && (to.0 - pressed.0).hypot(to.1 - pressed.1) <= TAP_SLOP {
                    return;
                }
                let Some(at) = table.cell_at(within, to) else {
                    return;
                };
                if !moves.get() {
                    if at == from {
                        return;
                    }
                    moves.set(true);
                    if let Began::Pressed { on, modifiers } = &began {
                        cells.press(&from, on.as_ref(), *modifiers);
                        cells.stroked.update(|stroked| *stroked = true);
                        grid.take_focus();
                    }
                }
                if let Some((from, to)) = corner(Some(&from)).zip(corner(Some(&at))) {
                    cells.stretch(from, to);
                }
                grid.put_cursor(&at);
            }
            StrokeEvent::Released(_) => {
                cells.let_go();
                match (moves.get(), &began, cells.menu) {
                    (true, ..) => cells.say_size_now(),
                    (false, Began::Held, Some(menu)) => menu.ask(MenuPlace::At(pressed)),
                    _ => {}
                }
            }
            StrokeEvent::Canceled => {
                cells.ranges.set_if_changed(before.clone());
                cells.let_go();
            }
        };
        let held = HoldStroke::of(PointerButton::Primary)
            .scrolling(edge, move || vec![within])
            .hold(follow);
        cells.stroke.update(|stroke| *stroke = Some(held));
    }

    /// The cell in view nearest `point`, on the surface, the rows standing in `within`. `None` while there are none, or where what is there is no row.
    fn cell_at(&self, within: NodeId, point: (f32, f32)) -> Option<CellAt<K, C>> {
        let laid = layout_signal(within)?;
        let drawn = telar::anchor_rect(within, &laid);
        let laid = laid.peek();
        let (x, y) = (point.0 - drawn.x + laid.x, point.1 - drawn.y + laid.y);
        let rows = self.rows.peek();
        let row = self.places.in_view_at(y, rows.len())?;
        let built = self.grid().built();
        let columns = self.columns.peek();
        // The cells of a list stand under no header, and some over others.
        let as_list = self.as_list.peek();
        let away = |column: &C| {
            let cell = GridCell {
                row: match as_list {
                    true => Line::Entry(rows[row].id.clone()),
                    false => Line::Head,
                },
                column: column.clone(),
            };
            let node = telar::focus::node_of(untrack(|| built.get(&cell))?)?;
            let cell = layout_signal(node)?.peek();
            let across = (cell.x - x).max(x - cell.x - cell.width).max(0.0);
            let down = (cell.y - y).max(y - cell.y - cell.height).max(0.0);
            Some(across.hypot(if as_list { down } else { 0.0 }))
        };
        let nearest = columns
            .iter()
            .filter_map(|column| {
                let scrolls = column.cell.peek().pin.is_none();
                Some((&column.key, away(&column.key)?, scrolls))
            })
            // A column held in view is drawn over those scrolled under it.
            .min_by(|one, other| one.1.total_cmp(&other.1).then(one.2.cmp(&other.2)))?;
        rows[row].row_key()?;
        Some(GridCell {
            row: Line::Entry(rows[row].id.clone()),
            column: nearest.0.clone(),
        })
    }
}

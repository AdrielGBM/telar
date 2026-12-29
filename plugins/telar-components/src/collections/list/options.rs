//! [`Options`]: the rows of a [`list`](crate::list) and what the keyboard, the pointer and a reader do with them, which a select's list and a combobox's show their choices as too.

use std::cell::Cell;
use std::num::NonZeroU32;
use std::ops::Range;
use std::rc::Rc;

use telar::{
    Children, Color, ConsumedKeys, ControlSize, Declared, Direction, FocusRing, Handler, Key,
    KeyNav, KeyNavMove, LayoutError, Memo, NamedKey, OwnerCell, Press, Reactive, ReadSignal,
    RowGroup, RwSignal, Sought, Span, Template, Tone,
    focus::{self, Role, SetPosition},
    memo,
};

use crate::collections::list::item::{ItemProps, lead_of, tint};
use crate::shared;
use crate::shared::collection::{CollectionState, Ends, RowCell, RowPart};
use crate::shared::declared_rows::{BuiltUnder, Row, RowCollection, RowId, ShownRow};
use crate::shared::hover::PointerTrail;
use crate::shared::row_cells::{ActionColumns, CellRows, corner_keys};
use crate::shared::rows::{Line, RowKey, RowState, cursor_ring, row_fill};
use crate::shared::selection::{Gesture, every_key};
use crate::shared::trigger::TriggerMember;
use crate::strings;

/// What a list is to a reader, which what its rows hold decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Shape {
    /// A list box of options, each row one thing chosen.
    Options,
    /// A group of buttons, each row one thing chosen that also opens what the `trigger` slot the list stands in shows: what a list there becomes, since an option can say neither what it opens nor whether that is open.
    Buttons,
    /// A grid of rows, each its content's cell and, where it has one, its action's: what a list becomes once any row holds an action, which ARIA keeps out of an option and a button. In a `trigger` slot the content's cell says what it opens and whether that is open, as a grid cell may.
    Cells,
}

/// What `rows` make the list, worked out again as they change: a grid once any row holds an action or is a link, which no option of a list box can be, else a group of buttons where the list `opens` what a `trigger` slot shows, else a list box. A list left with no rows keeps what it was, so taking its last row away leaves the keyboard where it was.
pub(crate) fn shaped<K: RowKey>(rows: Reactive<RowCollection<K>>, opens: bool) -> Memo<Shape> {
    let unacted = match opens {
        true => Shape::Buttons,
        false => Shape::Options,
    };
    let was = Cell::new(unacted);
    memo(move || {
        let rows = rows.get();
        if rows.iter().any(|row| row.item().is_some()) {
            was.set(match rows.iter().any(|row| acts(row) || goes(row)) {
                true => Shape::Cells,
                false => unacted,
            });
        }
        was.get()
    })
}

/// Whether the row holds an action at its end.
fn acts<K: RowKey>(row: &Row<K>) -> bool {
    row.item().is_some_and(|item| item.action.is_handed())
}

/// Whether the row holds the link its item is.
fn goes<K: RowKey>(row: &Row<K>) -> bool {
    row.item().is_some_and(|item| item.to.is_some())
}

/// The host a list box's options are shown in, which says what a press on one does and how the row the cursor rests on is drawn.
pub(crate) enum Host<K: 'static> {
    /// A list, which holds the keyboard itself: a press chooses the row as the modifiers held ask and a second press activates it, and the cursor's row wears the keyboard's ring. Set in a `trigger` slot, each of its rows is a control that opens what the component holding the slot shows, which choosing one with a press, Enter or Space opens and shuts, and draws the mark saying so or what the template builds in its place.
    List(TriggerMember, Template<Reactive<bool>>),
    /// A list dropped from a control that keeps the keyboard, a select's or a combobox's: a press picks the option as [`Picking`] says, and the cursor goes where the mouse moves, its row wearing the pointer's wash as well as the ring.
    Dropped(Picking<K>),
}

impl<K: 'static> Clone for Host<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: 'static> Copy for Host<K> {}

/// What picking an option of a list dropped from a control does.
pub(crate) struct Picking<K: 'static> {
    /// Runs with the key of the option picked, once it is chosen.
    pub(crate) picked: Handler<fn(K)>,
    /// What picking does to the option among those chosen: chooses it alone, in a select or a combobox of one, or puts it in or takes it out, in a combobox of several.
    pub(crate) gesture: Gesture,
    /// For a host searched by what is typed into its control that creates options of it: runs with that text when the row offered for it is picked, a row shown after the options while the text names none of them. `None` offers no such row.
    pub(crate) create: Option<Handler<fn(String)>>,
}

impl<K: 'static> Clone for Picking<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: 'static> Copy for Picking<K> {}

/// What a row's box tells of the pointer over it, for a cursor that goes where the pointer does.
#[derive(Default)]
pub(crate) struct PointerWatch {
    /// Whether the pointer is over the row.
    pub(crate) hovered: Option<Handler<fn(bool)>>,
    /// Each move it makes there.
    pub(crate) moved: Option<Handler<fn(f32, f32)>>,
}

/// The rows of a list box shown as options, over the state that walks them: a [`list`]'s, and the list a select opens.
pub(crate) struct Options<K: RowKey> {
    pub(crate) state: CollectionState<Rc<Row<K>>, RowCell<RowId<K>>>,
    /// The rows shown, in order: every row, or, while the query of a host searched by typing holds something, those it finds.
    shown: Memo<RowCollection<K>>,
    /// Whether any row has something in its `leading`, so every row keeps that column.
    pub(crate) led: Memo<bool>,
    pub(crate) host: Host<K>,
    /// What the rows' washes are tinted with where a row's own tone is `ink`: `ink` too for the theme's.
    pub(crate) tone: Reactive<Tone>,
    pub(crate) shape: Shape,
    pub(crate) columns: ActionColumns<Rc<Row<K>>>,
    trail: PointerTrail,
}

impl<K: RowKey> Clone for Options<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: RowKey> Copy for Options<K> {}

impl<K: RowKey> CellRows<Rc<Row<K>>> for Options<K> {
    fn cells(&self) -> CollectionState<Rc<Row<K>>, RowCell<RowId<K>>> {
        self.state
    }

    fn actions(&self) -> ActionColumns<Rc<Row<K>>> {
        self.columns
    }
}

impl<K: RowKey> Options<K> {
    /// The rows `state` walks, shown in `host` as `shape` says, their washes tinted with `tone` where a row's own is `ink`, the cursor resting on the cells each row holds.
    pub(crate) fn new(
        state: CollectionState<Rc<Row<K>>, RowCell<RowId<K>>>,
        host: Host<K>,
        tone: Reactive<Tone>,
        shape: Shape,
    ) -> Self {
        let creates = matches!(
            &host,
            Host::Dropped(Picking {
                create: Some(_),
                ..
            })
        );
        let offered = state
            .query()
            .filter(|_| creates)
            .map(|query| (query, creating(query)));
        let shown = state.shown(Clone::clone, move |rows, found| {
            let view = rows.found_view(found);
            match &offered {
                Some((query, item)) => query.with(|typed| rows.offering(view, typed, item)),
                None => view,
            }
        });
        let led = memo(move || {
            shown.with(|rows| {
                rows.iter()
                    .any(|row| row.item().is_some_and(|item| item.leading.is_handed()))
            })
        });
        let columns = ActionColumns::new(|row: &Rc<Row<K>>| acts(row));
        let state = state.holding(move |row, part| columns.holds(row, part));
        Self {
            state,
            shown,
            led,
            host,
            tone,
            shape,
            columns,
            trail: PointerTrail::from_here(),
        }
    }

    /// The rows shown now, subscribing the caller to them.
    pub(crate) fn shown(&self) -> RowCollection<K> {
        self.shown.get()
    }

    /// Whether the rows shown hold any the cursor can stop on: what a search that finds nothing takes away.
    pub(crate) fn shows_any(&self) -> bool {
        self.shown
            .with(|rows| rows.iter().any(|row| row.kind.is_stop()))
    }

    /// How far past a row's padding the labels start: past the `leading` column, where one row has something there.
    pub(crate) fn lead(&self, size: ControlSize) -> f32 {
        lead_of(size, usize::from(self.led.get()))
    }

    /// The rows as they are listed now, each with the query it is found by.
    pub(crate) fn listed(&self) -> Vec<ShownRow<K>> {
        self.shown().shown_for(self.state.query_text())
    }

    /// The group a reader hears the row `shown` inside.
    pub(crate) fn group_of(&self, shown: &ShownRow<K>) -> Option<RowGroup> {
        match self.shape {
            Shape::Options | Shape::Buttons => shown.group(),
            Shape::Cells => shown.group().map(RowGroup::of_grid_rows),
        }
    }

    /// What the row the cursor rests on is built under, so the cursor always points a reader at a row that exists.
    pub(crate) fn cursor_row(&self) -> Option<BuiltUnder<K>> {
        let rows = self.shown();
        let row = &rows[self.state.at(&rows)?];
        Some(row.built_under(self.state.query_text()))
    }

    /// The row the caller keyed `key`, by what it is built under now.
    pub(crate) fn sought(&self, key: &K) -> Sought<BuiltUnder<K>> {
        let rows = self.shown();
        match rows.position(&RowId::Keyed(key.clone())) {
            Some(at) => Sought::Row(rows[at].built_under(self.state.query_text())),
            None => Sought::Gone,
        }
    }

    pub(crate) fn on_key(&self, key: &Key, direction: Direction) -> bool {
        match self.shape {
            Shape::Cells if self.shown().iter().any(|row| acts(row)) => {
                self.cell_key(key, direction)
            }
            Shape::Options | Shape::Buttons | Shape::Cells => self.option_key(key),
        }
    }

    /// What a key does to a list whose rows are one cell each, a list box, a group of buttons or a grid of links: walks its rows, chooses and activates them.
    fn option_key(&self, key: &Key) -> bool {
        let rows = self.shown();
        if rows.is_empty() {
            return false;
        }
        let at = self.state.at(&rows);
        let modifiers = telar::modifiers();
        let multiple = self.state.selection().is_multiple();
        let target = match key {
            Key::Char('a' | 'A')
                if multiple && modifiers == telar::keyboard_convention().primary() =>
            {
                self.state.choose_all(&rows);
                return true;
            }
            Key::Named(NamedKey::Space) if self.state.is_searching() => {
                self.state.seek(' ', &rows, at);
                return true;
            }
            Key::Named(NamedKey::Space) => {
                self.space(&rows, at);
                return true;
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = at {
                    self.state.enter(&rows, i);
                }
                return true;
            }
            Key::Named(NamedKey::PageDown) if modifiers.is_plain() => {
                self.state.page(&rows, at, true)
            }
            Key::Named(NamedKey::PageUp) if modifiers.is_plain() => {
                self.state.page(&rows, at, false)
            }
            Key::Char(c) if !c.is_control() && !modifiers.is_ctrl && !modifiers.is_meta => {
                self.state.seek(*c, &rows, at);
                return true;
            }
            key => match KeyNav::default().interpret(key, modifiers) {
                Some(KeyNavMove::Cancel | KeyNavMove::Activate) | None => return false,
                Some(KeyNavMove::First) => rows.first(),
                Some(KeyNavMove::Last) => rows.last(),
                Some(KeyNavMove::Next | KeyNavMove::NextRow) => rows.step(at, true, Ends::Wrap),
                Some(KeyNavMove::Previous | KeyNavMove::PreviousRow) => {
                    rows.step(at, false, Ends::Wrap)
                }
            },
        };
        if let Some(i) = target {
            self.state
                .walk_to(&rows, i, at, multiple && modifiers.is_shift);
        }
        true
    }

    /// What Space does to the row at `at`: chooses it, alone or among several as the selection and Shift say, and opens or shuts what the component whose `trigger` slot the list stands in shows.
    fn space(&self, rows: &RowCollection<K>, at: Option<usize>) {
        let gesture = match self.state.selection().is_multiple() {
            true => Gesture::of_space(telar::modifiers().is_shift),
            false => Gesture::Only,
        };
        if let Some(i) = at
            && self.state.choose(rows, i, gesture)
            && let Host::List(opener, _) = self.host
            && !opener.disabled(Reactive::default())()
        {
            opener.press();
        }
    }

    /// What a key does to a grid whose rows hold actions, as it does to a table's: the arrows walk its cells, across a row and on to the next at either end, and up and down its rows in the same column, stopping on a disabled row's action but not on its content; Home and End go to the first and the last cell of the row, with Ctrl or Command to the first and the last row. Enter and Space choose and activate a row from its content's cell, as in a list box, and press the control of an action's cell, which chooses nothing.
    fn cell_key(&self, key: &Key, direction: Direction) -> bool {
        let rows = self.shown();
        if rows.is_empty() {
            return false;
        }
        let at = self.state.at(&rows);
        let part = self
            .state
            .cursor()
            .map_or(RowPart::Content, |stop| stop.part);
        let modifiers = telar::modifiers();
        let multiple = self.state.selection().is_multiple();
        let corner = !modifiers.is_alt && (modifiers.is_ctrl || modifiers.is_meta);
        let plain = modifiers.is_plain();
        if matches!(part, RowPart::Action(_))
            && self.columns.act(self.state, key, self.state.is_searching())
        {
            return true;
        }
        let columns = self.columns;
        let edge = |last: bool| {
            at.and_then(|i| Some((i, columns.edge(&rows[i], last)?)))
                .or_else(|| columns.corner(&rows, last))
        };
        let target = match key {
            Key::Char('a' | 'A')
                if multiple && modifiers == telar::keyboard_convention().primary() =>
            {
                self.state.choose_all(&rows);
                return true;
            }
            Key::Named(NamedKey::Space) if self.state.is_searching() => {
                self.state.seek(' ', &rows, at);
                return true;
            }
            Key::Named(NamedKey::Space) => {
                self.space(&rows, at);
                return true;
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = at {
                    self.state.enter(&rows, i);
                }
                return true;
            }
            Key::Named(NamedKey::Home) if corner => columns.corner(&rows, false),
            Key::Named(NamedKey::End) if corner => columns.corner(&rows, true),
            Key::Named(NamedKey::Home) if plain => edge(false),
            Key::Named(NamedKey::End) if plain => edge(true),
            Key::Named(NamedKey::PageDown) if plain => {
                columns.paged(self.state, &rows, at, part, true)
            }
            Key::Named(NamedKey::PageUp) if plain => {
                columns.paged(self.state, &rows, at, part, false)
            }
            Key::Char(c) if !c.is_control() && !modifiers.is_ctrl && !modifiers.is_meta => {
                self.state.seek(*c, &rows, at);
                return true;
            }
            key => match KeyNav::default()
                .grid()
                .reading(direction)
                .interpret(key, modifiers)
            {
                Some(KeyNavMove::Next) => columns.across(&rows, at, part, true),
                Some(KeyNavMove::Previous) => columns.across(&rows, at, part, false),
                Some(KeyNavMove::NextRow) => columns.vertical(&rows, at, part, true, Ends::Wrap),
                Some(KeyNavMove::PreviousRow) => {
                    columns.vertical(&rows, at, part, false, Ends::Wrap)
                }
                _ => return false,
            },
        };
        if let Some((i, part)) = target {
            self.state.walk_line(
                &rows,
                Line::Entry(i),
                part,
                at,
                multiple && modifiers.is_shift,
            );
        }
        true
    }

    /// Picks the option `id` of a list dropped from a control, as its [`Picking`] says: what a press on it does there, and Enter, Space and Tab in a select, which press it through its control.
    fn pick(&self, id: &RowId<K>) {
        let Host::Dropped(picking) = self.host else {
            return;
        };
        let rows = self.shown();
        let Some(index) = rows.position(id) else {
            return;
        };
        if !self.state.choose(&rows, index, picking.gesture) {
            return;
        }
        match (id, picking.create, self.state.query()) {
            (RowId::Keyed(key), _, _) => picking.picked.run(key.clone()),
            (RowId::Query, Some(create), Some(query)) => {
                create.run(query.peek().trim().to_string());
            }
            _ => {}
        }
    }

    /// Reads whether a row that is `own` disabled is unavailable: while it says so, or while the component whose `trigger` slot the list stands in makes its trigger so.
    fn disabled(&self, own: Reactive<bool>) -> Reactive<bool> {
        match self.host {
            Host::List(opener, _) => Reactive::of(opener.disabled(own)),
            Host::Dropped(_) => own,
        }
    }

    /// The spans that draw strong, in the list's tone or the theme's accent, the ranges of the label of the row `id` the query matched: none while the host is not searched by typing.
    pub(crate) fn marks(&self, id: &RowId<K>) -> Vec<Span> {
        if self.state.query().is_none() {
            return Vec::new();
        }
        let entries = self.state.entries();
        self.state
            .found()
            .unwrap_or_default()
            .into_iter()
            .find(|found| entries.get(found.index).is_some_and(|row| &row.id == id))
            .map(|found| {
                marked(
                    found.ranges,
                    tint(&self.tone).unwrap_or_else(shared::accent),
                )
            })
            .unwrap_or_default()
    }

    /// The item `row` declares, unavailable while its own `disabled` or the component whose `trigger` slot the list stands in says so.
    pub(crate) fn item_of(&self, row: &Row<K>) -> Result<ItemProps, LayoutError> {
        let item = row.item().ok_or_else(|| {
            LayoutError::Engine(format!(
                "the row \"{}\" of a list declares nothing a list draws a row from: write it as an `item`",
                row.text
            ))
        })?;
        Ok(ItemProps {
            disabled: self.disabled(item.disabled),
            ..item
        })
    }

    /// The mark a row of `size` draws at its end to say it opens something, in a list set in a `trigger` slot.
    pub(crate) fn open_mark(&self, size: ControlSize) -> Children {
        match self.host {
            Host::List(opener, mark) => opener.mark(mark, size, shared::MarkBeside::Control),
            Host::Dropped(_) => Children::default(),
        }
    }

    /// What the row `id` is washed with in `tint`: the selection's wash while it is chosen, else the pointer's while that is over it, or, in a list dropped from a control, while the cursor is on it, which goes where the pointer does ([`follows_pointer`](Self::follows_pointer)), so one row is marked; no pointer's wash on a `disabled` one.
    pub(crate) fn wash(
        &self,
        id: &RowId<K>,
        tint: &Reactive<Tone>,
        disabled: &Reactive<bool>,
        hovered: bool,
    ) -> Option<Color> {
        let marked = match self.host {
            Host::Dropped(_) => self.state.is_cursor(&RowCell::content(id.clone())),
            Host::List(..) => hovered,
        };
        row_fill(
            tint,
            RowState {
                selected: self.state.selection().is_selected(id),
                hovered: marked && !disabled.get(),
            },
        )
    }

    /// What takes the cursor to `stop` as the mouse moves over its row, in a list dropped from a control. One the list scrolls under a still mouse leaves the cursor where it was. Nothing in a list, whose rows only wash under the pointer.
    pub(crate) fn follows_pointer(&self, stop: &RowCell<RowId<K>>) -> PointerWatch {
        if matches!(self.host, Host::List(..)) {
            return PointerWatch::default();
        }
        let over = OwnerCell::new(false);
        let (options, stop) = (*self, stop.clone());
        let take = Handler::from(move || {
            if options.trail.moved() {
                focus::pointer_took_over();
                options.state.put_cursor(&stop);
            }
        });
        let hovered = move |now: bool| {
            over.update(|over| *over = now);
            if now {
                take.run();
            }
        };
        let moved = move |_x: f32, _y: f32| {
            if over.get() {
                take.run();
            }
        };
        PointerWatch {
            hovered: Some(hovered.into()),
            moved: Some(moved.into()),
        }
    }

    /// What a press on the row `id` does: in a list, chooses it as the modifiers held ask, its content's cell taking the cursor, and opens or shuts what the component whose `trigger` slot the list stands in shows; in a list dropped from a control, picks it.
    pub(crate) fn press(&self, id: &RowId<K>, press: Press) {
        match self.host {
            Host::List(opener, _) => {
                let stop = RowCell::content(id.clone());
                self.state.put_cursor(&stop);
                self.state.press(&stop, press.by, |rows, index, gesture| {
                    self.state.choose(rows, index, gesture)
                });
                opener.press();
            }
            Host::Dropped(_) => self.pick(id),
        }
    }

    /// The keyboard's ring on the cell `stop` while the cursor rests there, tinted with the list's tone.
    pub(crate) fn ring(&self, stop: &RowCell<RowId<K>>) -> Option<FocusRing> {
        (self.state.shows_cursor(stop)).then(|| cursor_ring(&self.tone))
    }
}

/// What a list keeps on top of its role's keys: Page Up and Page Down, the characters it seeks a row by, in a list choosing several A with the primary modifier alone held, which chooses every row, in a group of buttons the keys a list box's role keeps, the arrows up and down, Home, End, Enter and Space, which a group's role keeps none of, and in a grid Home and End with Ctrl or Command, which go to its first and its last row.
pub(crate) fn list_keys(multiple: bool, shape: Shape) -> ConsumedKeys {
    let walked = match shape {
        Shape::Options => ConsumedKeys::EMPTY,
        Shape::Buttons => Role::ListBox.consumed_keys(),
        Shape::Cells => corner_keys(),
    };
    ConsumedKeys::PAGING | ConsumedKeys::CHARACTERS | every_key(multiple) | walked
}

/// The row offered to create an option of what `query` holds, called by the localized `telar_components.create` message.
fn creating(query: RwSignal<String>) -> ItemProps {
    ItemProps::props()
        .label(Reactive::of(move || {
            query.with(|typed| strings::text_with(strings::CREATE, &[("query", typed.trim())]))
        }))
        .build()
}

/// The spans that draw the ranges of a label a search matched, in `color` and the strong weight.
pub(crate) fn marked(ranges: Vec<Range<usize>>, color: Color) -> Vec<Span> {
    ranges
        .into_iter()
        .map(|range| {
            Span::new(
                range.start as u32..range.end as u32,
                Declared::default()
                    .with_color(color)
                    .with_font_weight(shared::strong_weight()),
            )
        })
        .collect()
}

/// The place of the row `shown` reads among the rows a reader counts with it, those of its group, which it cannot count from the rows that are built.
pub(crate) fn place<K: RowKey>(shown: ReadSignal<ShownRow<K>>) -> SetPosition {
    shown.with(|shown| counted_place(shown.row.depth + 1, shown.position))
}

/// The place of the row `shown` reads among the rows of a grid, all of them counted however few are built: its index among them and their number, its headings and rules being no rows of it.
pub(crate) fn grid_place<K: RowKey>(shown: ReadSignal<ShownRow<K>>) -> SetPosition {
    shown.with(|shown| counted_place(1, shown.position_in_all))
}

fn counted_place(level: usize, at: Option<(usize, usize)>) -> SetPosition {
    let (position, size) = at.expect("an option is a row the cursor stops on");
    let count = |n: usize| NonZeroU32::new(n as u32).expect("a place is counted from one");
    SetPosition {
        level: count(level),
        position: count(position),
        size: count(size),
    }
}

#[cfg(test)]
#[path = "list.test.rs"]
mod tests;

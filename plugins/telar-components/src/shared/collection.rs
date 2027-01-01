//! What a list, a long list, a tree or a table walked by a cursor keeps of its rows by key rather than in the rows it builds: the flat, ordered [`Collection`] of its entries, and over it the [`CollectionState`] of the stop the keyboard is on, the rows chosen and acted on and the letters typed, so building only the rows on screen never decides where the cursor can go.

use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::rc::Rc;

use telar::{
    ConsumedKeys, FocusRing, Handler, Memo, OwnerCell, PressedBy, Reactive, RwSignal, effect,
    focus::{self, FocusId},
    memo, signal,
};

use crate::shared::activation::Activation;
use crate::shared::declared_rows::RowKind;
use crate::shared::rows::{BuiltRows, GridRow, Line, RowKey, RowPlaces};
use crate::shared::search::Found;
use crate::shared::selection::{Binds, Gesture, RowSelection};
use crate::shared::type_ahead::TypeAhead;

/// What one entry of a [`Collection`] says of itself to the state walking it: the key it is named by, the text type-ahead matches, and whether the cursor passes over it.
pub(crate) trait Entry {
    /// What the cursor and the built rows name the entry by.
    type Key: Binds<Self::Bound>;

    /// What the caller's selection and its `on_activate` name the entry by: its key itself, or, for a row of a host of declared rows, the caller's own key inside it.
    type Bound: RowKey;

    /// The key, unique among the collection's entries.
    fn key(&self) -> &Self::Key;

    /// What type-ahead matches the letters typed against.
    fn text(&self) -> Cow<'_, str>;

    /// Listed, but passed over by the cursor, type-ahead and the selection.
    fn disabled(&self) -> bool;

    /// What the entry is among its collection's: a row, by default, and otherwise a heading or a rule the cursor passes over, or a row that opens rows of its own.
    fn kind(&self) -> RowKind {
        RowKind::Item
    }

    /// Whether the entry is drawn in view wherever the others are scrolled to, after the last of them, so no scroll brings it there.
    fn stays_in_view(&self) -> bool {
        false
    }

    /// The entry whose rows this one is among, by key: none, by default, for an entry at the top.
    fn parent(&self) -> Option<&Self::Key> {
        None
    }

    /// Whether the cursor, type-ahead and the selection may stop on the entry: a row or a row opening rows, while it is not disabled.
    fn is_stop(&self) -> bool {
        self.kind().is_stop() && !self.disabled()
    }
}

impl<E: Entry> Entry for Rc<E> {
    type Key = E::Key;
    type Bound = E::Bound;

    fn key(&self) -> &Self::Key {
        E::key(self)
    }

    fn text(&self) -> Cow<'_, str> {
        E::text(self)
    }

    fn disabled(&self) -> bool {
        E::disabled(self)
    }

    fn kind(&self) -> RowKind {
        E::kind(self)
    }

    fn stays_in_view(&self) -> bool {
        E::stays_in_view(self)
    }

    fn parent(&self) -> Option<&Self::Key> {
        E::parent(self)
    }
}

/// What a host of rows does with the row the cursor commits: chooses it, as a list, a select, a tree or a table does, or acts on it, as a menu does, its rows choosing nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The rows are what the host binds its selection to, and the host holds the keyboard itself, so a row may hold a control of its own and be a link.
    Choosing,
    /// The rows are what the host binds its selection to, the host holding the keyboard itself, and each opens what the `trigger` slot the host stands in shows: a row may hold a control of its own, but none is a link.
    Opening,
    /// The rows are what the host binds its selection to, picked from a list dropped from a control that keeps the keyboard: a select's or a combobox's.
    Picking,
    /// The rows are commands, each run by what its own declaration says.
    Activating,
}

/// What a step past the first or the last entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ends {
    /// Goes round to the other end.
    Wrap,
    /// Stays on the last entry it can stop on that way.
    Stop,
}

/// What a [`CollectionState`]'s cursor rests on, naming the entry it is on by that entry's key: the key itself for a list or a tree, or a [`GridCell`] for a table, whose cursor also rests on a column and can rest on the head.
pub(crate) trait Stop<K>: RowKey {
    /// Where across its entry the cursor rests: nothing for a list, a column for a table.
    type Across: Clone;

    /// The stop on the entry `key`, at `across`.
    fn on(key: &K, across: Self::Across) -> Self;

    /// The stop on the head before the entries, at `across`, for a cursor that has one.
    fn head(across: Self::Across) -> Option<Self>;

    /// The line it rests on: the head, or its entry by key.
    fn line(&self) -> Line<&K>;

    /// Where across its entry it rests.
    fn across(&self) -> Self::Across;
}

impl<K: RowKey> Stop<K> for K {
    type Across = ();

    fn on(key: &K, (): ()) -> Self {
        key.clone()
    }

    fn head((): ()) -> Option<Self> {
        None
    }

    fn line(&self) -> Line<&K> {
        Line::Entry(self)
    }

    fn across(&self) {}
}

/// A cell of a grid of entries under a head of columns, where a table's cursor rests: the head or a row by its entry's key, and a column by its own, so the cursor stays on both while others come, go and move. On a row that is [one cell](GridRow::is_one_cell) the column is the one the cursor came along, and no part of which cell it is.
#[derive(Clone, Debug)]
pub(crate) struct GridCell<K, C> {
    /// The head, or the row of the entry by key.
    pub(crate) row: Line<K>,
    /// The column, by key.
    pub(crate) column: C,
}

impl<K: GridRow, C: RowKey> GridCell<K, C> {
    /// Its column, `None` in a row that is one cell.
    fn of_column(&self) -> Option<&C> {
        let row = self.row.as_ref().entry();
        (!row.is_some_and(GridRow::is_one_cell)).then_some(&self.column)
    }
}

impl<K: GridRow, C: RowKey> PartialEq for GridCell<K, C> {
    fn eq(&self, other: &Self) -> bool {
        self.row == other.row && self.of_column() == other.of_column()
    }
}

impl<K: GridRow, C: RowKey> Eq for GridCell<K, C> {}

impl<K: GridRow, C: RowKey> Hash for GridCell<K, C> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.row.hash(state);
        self.of_column().hash(state);
    }
}

impl<K: GridRow, C: RowKey> Stop<K> for GridCell<K, C> {
    type Across = C;

    fn on(key: &K, column: C) -> Self {
        Self {
            row: Line::Entry(key.clone()),
            column,
        }
    }

    fn head(column: C) -> Option<Self> {
        Some(Self {
            row: Line::Head,
            column,
        })
    }

    fn line(&self) -> Line<&K> {
        self.row.as_ref()
    }

    fn across(&self) -> C {
        self.column.clone()
    }
}

/// Which cell of a row of a list or a tree the cursor rests on: the row itself, or one of the controls its caller set at its end, each a cell of its own once any row holds one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum RowPart {
    /// What the row says, and what choosing it chooses.
    #[default]
    Content,
    /// The control at this place, counted from zero in the order drawn, among those the caller set at the row's end.
    Action(usize),
}

/// Where the cursor of a list or a tree rests: the row of the entry by key, and which of its cells. Unlike a [`GridCell`], it has no head to rest on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RowCell<K> {
    /// The row of the entry by key.
    pub(crate) row: K,
    /// The cell of it.
    pub(crate) part: RowPart,
}

impl<K> RowCell<K> {
    /// The cell of the row `row` that says what the row says.
    pub(crate) fn content(row: K) -> Self {
        Self {
            row,
            part: RowPart::Content,
        }
    }
}

impl<K: RowKey> Stop<K> for RowCell<K> {
    type Across = RowPart;

    fn on(key: &K, part: RowPart) -> Self {
        Self {
            row: key.clone(),
            part,
        }
    }

    fn head(_: RowPart) -> Option<Self> {
        None
    }

    fn line(&self) -> Line<&K> {
        Line::Entry(&self.row)
    }

    fn across(&self) -> RowPart {
        self.part
    }
}

/// The entries a component shows, in order, as one flat list however it draws them. Equal only to itself, so a memo holding one notifies on every new list rather than comparing whole lists, and cloned by its pointer.
pub(crate) struct Collection<E: Entry>(Rc<Listed<E>>);

struct Listed<E: Entry> {
    entries: Vec<E>,
    /// Where each key stands, worked out the first time one is asked for.
    places: OnceCell<HashMap<E::Key, usize>>,
}

impl<E: Entry> Clone for Collection<E> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<E: Entry> PartialEq for Collection<E> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<E: Entry> Deref for Collection<E> {
    type Target = [E];

    fn deref(&self) -> &[E] {
        &self.0.entries
    }
}

impl<E: Entry> Collection<E> {
    /// The collection of `entries`, in the order given.
    pub(crate) fn new(entries: Vec<E>) -> Self {
        Self(Rc::new(Listed {
            entries,
            places: OnceCell::new(),
        }))
    }

    /// Where the entry `key` stands, while it is listed.
    pub(crate) fn position(&self, key: &E::Key) -> Option<usize> {
        let places = self.0.places.get_or_init(|| {
            let mut places = HashMap::with_capacity(self.len());
            for (at, entry) in self.iter().enumerate() {
                places.entry(entry.key().clone()).or_insert(at);
            }
            places
        });
        places.get(key).copied()
    }

    /// Where `stop` stands: on the head, or on its entry while that is listed.
    pub(crate) fn line_of<C: Stop<E::Key>>(&self, stop: &C) -> Option<Line> {
        match stop.line() {
            Line::Head => Some(Line::Head),
            Line::Entry(key) => self.position(key).map(Line::Entry),
        }
    }

    fn reachable(&self, index: usize) -> bool {
        self[index].is_stop()
    }

    /// Whether a walk may stop on the entry at `index`: one `reachable` admits, for a walk that says, else one the cursor may stop on.
    fn admits(&self, index: usize, reachable: Option<&dyn Fn(usize) -> bool>) -> bool {
        match reachable {
            Some(reachable) => reachable(index),
            None => self.reachable(index),
        }
    }

    /// Where the cursor goes in `now` when the entry it rested on in `self`, `gone`, is no longer listed: on the first entry that followed it under the same parent and still stands, else the last that preceded it, else the first of that parent's now, else, with none of them left, as in a branch shut over it, the nearest entry above it that still stands.
    fn successor(&self, now: &Self, gone: &E::Key) -> Option<usize> {
        let was = self.position(gone)?;
        let parent = self[was].parent();
        let sibling = |entry: &E| entry.parent() == parent;
        let standing = |entry: &E| now.position(entry.key()).filter(|&at| now.reachable(at));
        self[was + 1..]
            .iter()
            .filter(|entry| sibling(entry))
            .find_map(standing)
            .or_else(|| {
                self[..was]
                    .iter()
                    .rev()
                    .filter(|entry| sibling(entry))
                    .find_map(standing)
            })
            .or_else(|| {
                now.iter()
                    .position(|entry| sibling(entry) && entry.is_stop())
            })
            .or_else(|| {
                let over = |entry: &E| self.position(entry.parent()?).map(|at| &self[at]);
                std::iter::successors(over(&self[was]), |entry| over(entry)).find_map(standing)
            })
    }

    /// The first entry the cursor may stop on, which Home takes it to.
    pub(crate) fn first(&self) -> Option<usize> {
        self.nearest(0, true)
    }

    /// The last entry the cursor may stop on, which End takes it to.
    pub(crate) fn last(&self) -> Option<usize> {
        self.nearest(self.len().checked_sub(1)?, false)
    }

    /// The first entry from `from` the cursor may stop on, looking `forward` or back, and the other way when there is none that way.
    pub(crate) fn nearest(&self, from: usize, forward: bool) -> Option<usize> {
        self.nearest_in(from, forward, None)
    }

    /// [`nearest`](Self::nearest) among the entries `reachable` admits: a walk along one cell of the rows, which stops on a disabled row's action but not on its content.
    pub(crate) fn nearest_where(
        &self,
        from: usize,
        forward: bool,
        reachable: &dyn Fn(usize) -> bool,
    ) -> Option<usize> {
        self.nearest_in(from, forward, Some(reachable))
    }

    fn nearest_in(
        &self,
        from: usize,
        forward: bool,
        reachable: Option<&dyn Fn(usize) -> bool>,
    ) -> Option<usize> {
        let from = from.min(self.len().checked_sub(1)?);
        let ahead = |forward: bool| match forward {
            true => (from..self.len()).find(|&i| self.admits(i, reachable)),
            false => (0..=from).rev().find(|&i| self.admits(i, reachable)),
        };
        ahead(forward).or_else(|| ahead(!forward))
    }

    /// The first entry past `from` a walk may stop on, looking `forward` or back, without going round.
    fn beyond(
        &self,
        from: usize,
        forward: bool,
        reachable: Option<&dyn Fn(usize) -> bool>,
    ) -> Option<usize> {
        match forward {
            true => (from + 1..self.len()).find(|&i| self.admits(i, reachable)),
            false => (0..from.min(self.len()))
                .rev()
                .find(|&i| self.admits(i, reachable)),
        }
    }

    /// Where one step `forward` or back takes the cursor from `from`, passing over entries it may not stop on and doing at either end what `ends` says; from no entry it lands on the [`first`](Self::first). `None` when there is no entry it may stop on.
    pub(crate) fn step(&self, from: Option<usize>, forward: bool, ends: Ends) -> Option<usize> {
        self.step_in(from, forward, ends, None)
    }

    /// [`step`](Self::step) among the entries `reachable` admits, from no entry landing on the first of them.
    pub(crate) fn step_where(
        &self,
        from: Option<usize>,
        forward: bool,
        ends: Ends,
        reachable: &dyn Fn(usize) -> bool,
    ) -> Option<usize> {
        self.step_in(from, forward, ends, Some(reachable))
    }

    fn step_in(
        &self,
        from: Option<usize>,
        forward: bool,
        ends: Ends,
        reachable: Option<&dyn Fn(usize) -> bool>,
    ) -> Option<usize> {
        let Some(from) = from else {
            return self.nearest_in(0, true, reachable);
        };
        let count = self.len();
        match ends {
            Ends::Wrap => (1..=count)
                .map(|k| match forward {
                    true => (from + k) % count,
                    false => (from + count - k) % count,
                })
                .find(|&i| self.admits(i, reachable)),
            Ends::Stop => self
                .beyond(from, forward, reachable)
                .or_else(|| self.nearest_in(from, !forward, reachable)),
        }
    }

    /// Where one step `forward` or back takes a cursor that can rest on the head from `from`, passing over entries it may not stop on and going round through the head at either end.
    pub(crate) fn step_line(&self, from: Line, forward: bool) -> Line {
        let to = match from {
            Line::Head if forward => self.first(),
            Line::Head => self.last(),
            Line::Entry(index) => self.beyond(index, forward, None),
        };
        to.map_or(Line::Head, Line::Entry)
    }

    /// The keys of the entries the selection can name, in order: those not disabled that `choosable` admits. What a range and Ctrl+A choose among.
    pub(crate) fn choosable(&self, choosable: &dyn Fn(&E) -> bool) -> Vec<E::Key> {
        self.iter()
            .filter(|entry| entry.is_stop() && choosable(entry))
            .map(|entry| entry.key().clone())
            .collect()
    }
}

impl<E: Entry + Clone> Collection<E> {
    /// The entries `keep` admits, in order, as a collection of their own: what a cursor walking only some of them steps over.
    pub(crate) fn view(&self, keep: impl Fn(&E) -> bool) -> Self {
        Self::new(self.iter().filter(|entry| keep(entry)).cloned().collect())
    }

    /// The entries among the rows of `parent`, or at the top for `None`: what one panel of a menu shows and walks.
    pub(crate) fn children_of(&self, parent: Option<&E::Key>) -> Self {
        self.view(|entry| entry.parent() == parent)
    }
}

/// The control that holds the keyboard while a component's rows are walked, and so whether the cursor's row stands for its ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyboardOn {
    /// The control the rows stand in, a list's, a tree's or a table's, which shows where the keyboard is by the ring on the cursor's row.
    Rows(FocusId),
    /// A control beside the rows that walks them and points a reader at the cursor's row as its active one, a select's trigger or a field searching them: it wears its own ring, and leaves the cursor's row its highlight.
    Driver(FocusId),
}

impl KeyboardOn {
    fn control(self) -> FocusId {
        match self {
            Self::Rows(id) | Self::Driver(id) => id,
        }
    }
}

/// Where across an entry the cursor rests when it is sent somewhere across it, as [`CollectionState::holding`] says: where it was sent until it is said.
type Holds<E, C> = OwnerCell<
    Option<
        Rc<
            dyn Fn(
                &E,
                <C as Stop<<E as Entry>::Key>>::Across,
            ) -> <C as Stop<<E as Entry>::Key>>::Across,
        >,
    >,
>;

/// Reads what the entries are a part of, `None` for those that are all there are.
type Whole<E> = OwnerCell<Option<Rc<dyn Fn() -> Collection<E>>>>;

/// Where across an entry the cursor rests before it has been sent anywhere across one: `None` while there is nowhere, as in a table with no columns.
type Start<E, C> = OwnerCell<Rc<dyn Fn() -> Option<<C as Stop<<E as Entry>::Key>>::Across>>>;

/// The stop on `entry` nearest `across` that the entry holds, as `holds` says, so the cursor never rests on a cell a row does not build.
fn stop_on<E: Entry, C: Stop<E::Key>>(holds: Holds<E, C>, entry: &E, across: C::Across) -> C {
    let held = match holds.get() {
        Some(holds) => holds(entry, across),
        None => across,
    };
    C::on(entry.key(), held)
}

/// The cursor, the selection, activation and type-ahead of a component walked by a cursor, kept by key over the [`Collection`] it shows, with where its rows stand for paging and revealing, and the controls of the stops built for pointing a reader at the cursor's.
///
/// The cursor rests on a [`Stop`]: an entry's key, the default, a [`RowCell`] for a list or a tree, or a [`GridCell`] for a table. It is deliberately not the selection: walking the rows chooses nothing.
///
/// A host of rows also keeps here the path of branches open, for a menu whose rows open rows of their own, and, for one searched by typing, its query and what the query finds.
pub(crate) struct CollectionState<E: Entry + 'static, C: Stop<E::Key> = <E as Entry>::Key> {
    entries: Reactive<Collection<E>>,
    cursor: RwSignal<Option<C>>,
    selection: RowSelection<E::Key, E::Bound>,
    choosable: OwnerCell<Rc<dyn Fn(&E) -> bool>>,
    activation: Activation<E::Bound>,
    search: OwnerCell<TypeAhead>,
    places: RowPlaces,
    built: BuiltRows<C>,
    start: Start<E, C>,
    holds: Holds<E, C>,
    whole: Whole<E>,
    keyboard: OwnerCell<Option<KeyboardOn>>,
    open: RwSignal<Vec<E::Key>>,
    query: Option<RwSignal<String>>,
    found: Option<Memo<Vec<Found>>>,
}

impl<E: Entry + 'static, C: Stop<E::Key>> Clone for CollectionState<E, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E: Entry + 'static, C: Stop<E::Key>> Copy for CollectionState<E, C> {}

impl<E: Entry + 'static, C: Stop<E::Key>> CollectionState<E, C> {
    /// The state over what `entries` reads, its rows standing where `places` says, with `selection` naming among them only the entries not disabled that `choosable` admits, and `on_activate` told of an entry acted on. It chooses the rows it commits, has no branch open and is searched by nothing typed.
    pub(crate) fn new(
        entries: impl Fn() -> Collection<E> + 'static,
        selection: RowSelection<E::Key, E::Bound>,
        choosable: impl Fn(&E) -> bool + 'static,
        places: RowPlaces,
        on_activate: Option<Handler<fn(E::Bound)>>,
    ) -> Self
    where
        C::Across: Default,
    {
        let start = || Some(C::Across::default());
        Self::starting(entries, selection, choosable, places, on_activate, start)
    }

    /// [`new`](Self::new) for a cursor that starts across an entry where `start` says, and nowhere while it says nothing.
    pub(crate) fn starting(
        entries: impl Fn() -> Collection<E> + 'static,
        selection: RowSelection<E::Key, E::Bound>,
        choosable: impl Fn(&E) -> bool + 'static,
        places: RowPlaces,
        on_activate: Option<Handler<fn(E::Bound)>>,
        start: impl Fn() -> Option<C::Across> + 'static,
    ) -> Self {
        let entries = Reactive::of(entries);
        let cursor = signal(None);
        let holds = OwnerCell::new(None);
        follow_a_removed_cursor(entries, cursor, holds);
        Self {
            entries,
            cursor,
            selection,
            choosable: OwnerCell::new(Rc::new(choosable)),
            activation: Activation::new(on_activate),
            search: OwnerCell::new(TypeAhead::default()),
            places,
            built: BuiltRows::new(),
            start: OwnerCell::new(Rc::new(start)),
            holds,
            whole: OwnerCell::new(None),
            keyboard: OwnerCell::new(None),
            open: signal(Vec::new()),
            query: None,
            found: None,
        }
    }

    /// The same state, its entries a part of what `whole` reads: choosing every entry, or those from one to another, reaches the rest too.
    pub(crate) fn part_of(self, whole: impl Fn() -> Collection<E> + 'static) -> Self {
        self.whole.update(|held| *held = Some(Rc::new(whole)));
        self
    }

    /// The same state with its cursor resting only on the cells of an entry that `holds` gives it: sent across an entry, it rests where `holds` says the entry has the cell nearest the one it was sent to.
    pub(crate) fn holding(self, holds: impl Fn(&E, C::Across) -> C::Across + 'static) -> Self {
        self.holds.update(|held| *held = Some(Rc::new(holds)));
        self
    }

    fn stop_on(&self, entry: &E, across: C::Across) -> C {
        stop_on(self.holds, entry, across)
    }

    /// The entries now, subscribing the caller to them.
    pub(crate) fn entries(&self) -> Collection<E> {
        self.entries.get()
    }

    /// The rows chosen, by key.
    pub(crate) fn selection(&self) -> RowSelection<E::Key, E::Bound> {
        self.selection
    }

    /// Where the rows stand in the scroll, built or not.
    pub(crate) fn places(&self) -> RowPlaces {
        self.places
    }

    /// The controls of the stops built, which each stop records itself in while it is built.
    pub(crate) fn built(&self) -> BuiltRows<C> {
        self.built
    }

    /// The stop the cursor rests on, read without subscribing, whether or not its entry is still listed.
    pub(crate) fn cursor(&self) -> Option<C> {
        self.cursor.peek()
    }

    /// Puts the cursor on `stop` without scrolling to it or touching the selection: a stop the pointer acted on.
    pub(crate) fn put_cursor(&self, stop: &C) {
        self.cursor.set_if_changed(Some(stop.clone()));
    }

    /// Takes the cursor off the entry it rests on, as before anything was pointed at.
    pub(crate) fn lift_cursor(&self) {
        self.cursor.set_if_changed(None);
    }

    /// Records the control that holds the keyboard for the whole component, once it is built.
    pub(crate) fn set_keyboard(&self, keyboard: Option<KeyboardOn>) {
        self.keyboard.update(|held| *held = keyboard);
    }

    /// Moves the keyboard to the component, as a press on one of its rows does, showing its ring as the input pressing the row says: none after a tap, and still after Enter.
    pub(crate) fn take_focus(&self) {
        if let Some(keyboard) = self.keyboard.get() {
            focus::pass_to(keyboard.control());
        }
    }

    /// Whether the control that holds the keyboard for the whole component holds it now, read without subscribing.
    pub(crate) fn holds_focus(&self) -> bool {
        let keyboard = self.keyboard.get();
        keyboard.is_some_and(|keyboard| focus::current() == Some(keyboard.control()))
    }

    fn start(&self) -> Option<C::Across> {
        let start = self.start.get();
        telar::untrack(|| start())
    }

    /// Where across an entry the cursor rests, or starts while it rests nowhere.
    fn across(&self) -> Option<C::Across> {
        let resting = self.cursor.peek().map(|stop| stop.across());
        resting.or_else(|| self.start())
    }

    fn choosable(&self, entries: &Collection<E>) -> Vec<E::Key> {
        let choosable = self.choosable.get();
        match self.whole.get() {
            Some(whole) => telar::untrack(|| whole()).choosable(&*choosable),
            None => entries.choosable(&*choosable),
        }
    }

    fn first_selected(&self, entries: &Collection<E>) -> Option<usize> {
        let key = self.selection.first_of(entries.iter().map(Entry::key))?;
        entries.position(&key)
    }

    /// Where the keys act from, subscribing the caller to the cursor and the selection: the cursor while its entry is listed, else the first entry chosen. The row Enter presses, which the host keeps built wherever the view is.
    pub(crate) fn at(&self, entries: &Collection<E>) -> Option<usize> {
        self.cursor
            .with(|cursor| entries.position(cursor.as_ref()?.line().entry()?))
            .or_else(|| {
                entries
                    .iter()
                    .position(|entry| self.selection.is_selected(entry.key()))
            })
    }

    /// Where among the entries the cursor rests, while it rests on one listed, subscribing the caller to both.
    pub(crate) fn cursor_index(&self) -> Option<usize> {
        let entries = self.entries();
        self.cursor
            .with(|cursor| entries.position(cursor.as_ref()?.line().entry()?))
    }

    /// Where among `entries`, the rows a host shows of its collection, the cursor rests, while it rests on one of them, subscribing the caller to the cursor.
    pub(crate) fn cursor_in(&self, entries: &Collection<E>) -> Option<usize> {
        self.cursor
            .with(|cursor| entries.position(cursor.as_ref()?.line().entry()?))
    }

    /// The control of the stop the cursor rests on, while it is built: what a reader is pointed at.
    pub(crate) fn cursor_control(&self) -> Option<FocusId> {
        self.built.get(&self.cursor.get()?)
    }

    /// Whether the cursor rests on `stop`, subscribing the caller to the cursor.
    pub(crate) fn is_cursor(&self, stop: &C) -> bool {
        self.cursor.with(|cursor| cursor.as_ref() == Some(stop))
    }

    /// Whether the stop `stop` wears the cursor's ring: while it is the cursor's, the rows' own control holds the keyboard, and the keyboard, not the pointer, moved the focus there. A control driving the rows from beside them wears the ring itself.
    pub(crate) fn shows_cursor(&self, stop: &C) -> bool {
        // The cursor is read first, so a caller asking before the keyboard's control is recorded still hears the cursor arrive.
        self.cursor.with(|cursor| cursor.as_ref() == Some(stop))
            && matches!(self.keyboard.get(), Some(KeyboardOn::Rows(id)) if focus::is_focus_visible(id))
    }

    /// The ring the component wears itself while it holds the keyboard: the theme's, while the cursor rests on no entry listed, so an empty component still shows where the keyboard is.
    pub(crate) fn own_ring(&self) -> Option<FocusRing> {
        self.cursor_index()
            .is_none()
            .then(crate::shared::focus_ring)
    }

    /// Puts the cursor where Tab arriving at the component should find it, unless it rests on the head or on an entry still listed: on the first entry chosen, else on the first it can stop on, else on the head, at the start across. An entry it rests on is scrolled into view, the least distance that shows it whole, when the keyboard or the application brought focus, so the keyboard arriving always shows where it is; focus a press brought leaves the view where it stands, since the row pressed is already under the pointer.
    pub(crate) fn seed_cursor(&self) {
        let entries = self.entries();
        let line = match self.cursor.peek().and_then(|stop| entries.line_of(&stop)) {
            Some(line) => line,
            None => {
                let Some(start) = self.start() else {
                    return;
                };
                match self.first_selected(&entries).or_else(|| entries.first()) {
                    Some(i) => {
                        let key = entries[i].key();
                        self.cursor.set(Some(C::on(key, start)));
                        self.selection.anchor_at(key);
                        Line::Entry(i)
                    }
                    None => {
                        if let Some(head) = C::head(start) {
                            self.cursor.set(Some(head));
                        }
                        return;
                    }
                }
            }
        };
        if let Line::Entry(index) = line
            && self.focus_shows()
        {
            self.show(&entries, index);
        }
    }

    /// Whether the component holds focus and shows it, as focus the keyboard or the application brought does and focus a press brought does not; read without subscribing.
    fn focus_shows(&self) -> bool {
        telar::untrack(|| {
            self.keyboard
                .get()
                .is_some_and(|keyboard| focus::is_focus_visible(keyboard.control()))
        })
    }

    /// Puts the cursor on `to` at `across` and scrolls an entry's row into view; a cursor with no head stays where it is when sent there.
    fn go(&self, entries: &Collection<E>, to: Line, across: C::Across) {
        let stop = match to {
            Line::Head => C::head(across),
            Line::Entry(index) => Some(self.stop_on(&entries[index], across)),
        };
        if let Some(stop) = stop {
            self.cursor.set(Some(stop));
        }
        if let Line::Entry(index) = to {
            self.show(entries, index);
        }
    }

    fn show(&self, entries: &Collection<E>, index: usize) {
        if !entries[index].stays_in_view() {
            self.places.show(index);
        }
    }

    /// Puts the cursor on the entry at `index`, where it was across, and scrolls its row into view.
    pub(crate) fn move_to(&self, entries: &Collection<E>, index: usize) {
        if let Some(across) = self.across() {
            self.go(entries, Line::Entry(index), across);
        }
    }

    /// Moves the cursor from `from` to `index`, where it was across, choosing every entry between the anchor and it when `ranging`, and making it the anchor otherwise.
    pub(crate) fn walk_to(
        &self,
        entries: &Collection<E>,
        index: usize,
        from: Option<usize>,
        ranging: bool,
    ) {
        if let Some(across) = self.across() {
            self.walk_line(entries, Line::Entry(index), across, from, ranging);
        }
    }

    /// Moves the cursor to `to` at `across` from the entry at `from`, where it stood on one: onto an entry, choosing every entry between the anchor and it when `ranging` and making it the anchor otherwise; onto the head, choosing nothing.
    pub(crate) fn walk_line(
        &self,
        entries: &Collection<E>,
        to: Line,
        across: C::Across,
        from: Option<usize>,
        ranging: bool,
    ) {
        self.go(entries, to, across);
        let Line::Entry(index) = to else {
            return;
        };
        let key = entries[index].key();
        if ranging {
            let from = from.map(|i| entries[i].key().clone());
            self.selection.apply(
                Gesture::Range { keep: false },
                key,
                || self.choosable(entries),
                from.as_ref(),
            );
        } else {
            self.selection.anchor_at(key);
        }
    }

    /// Puts the cursor on `stop` and the keyboard on the component, as a reader moving to that stop asks and as leaving a cell entered to work a control inside it does; nothing once the component is gone.
    pub(crate) fn reach(&self, stop: &C) {
        if !self.cursor.is_alive() {
            return;
        }
        let keyboard = self.keyboard.get();
        if keyboard.is_some_and(|keyboard| !focus::is_registered(keyboard.control())) {
            return;
        }
        let entries = self.entries();
        if let Some(line) = entries.line_of(stop) {
            self.walk_line(&entries, line, stop.across(), None, false);
        }
        if let Some(keyboard) = keyboard {
            focus::request(keyboard.control());
        }
    }

    /// Puts the cursor on the entry at `index`, where it was across, and does what `gesture` asks of it, answering whether it did: a disabled entry is neither reached nor chosen.
    pub(crate) fn choose(&self, entries: &Collection<E>, index: usize, gesture: Gesture) -> bool {
        let entry = &entries[index];
        if !entry.is_stop() {
            return false;
        }
        let from = self.cursor.peek();
        if let Some(across) = self.across() {
            self.cursor.set(Some(self.stop_on(entry, across)));
        }
        self.selection.apply(
            gesture,
            entry.key(),
            || self.choosable(entries),
            from.as_ref().and_then(|stop| stop.line().entry()),
        );
        true
    }

    /// What a press on `stop` by `by` does: `choose` its entry, answering whether it did, as what pressed it and the modifiers held ask, which a double press activates the entry after when both presses chose it alone; then the keyboard moved to the component. A press on the head chooses nothing.
    pub(crate) fn press(
        &self,
        stop: &C,
        by: PressedBy,
        choose: impl FnOnce(&Collection<E>, usize, Gesture) -> bool,
    ) {
        match stop.line() {
            Line::Head => self.activation.press(None),
            Line::Entry(key) => {
                let entries = self.entries();
                if let Some(index) = entries.position(key) {
                    let gesture = self.selection.gesture(by, telar::modifiers());
                    let alone = choose(&entries, index, gesture) && gesture == Gesture::Only;
                    self.activation.press(alone.then(|| key.bound()).flatten());
                }
            }
        }
        self.take_focus();
    }

    /// What a double press on `stop` does: activates its entry when both presses chose it alone. The head is never activated.
    pub(crate) fn double_press(&self, stop: &C) {
        if let Some(key) = stop.line().entry().and_then(Binds::bound) {
            self.activation.double_press(key);
        }
    }

    /// What Enter does to the entry at `index`: puts the cursor on it and activates its control, which presses it as a tap and a reader do, then activates the entry when that press chose it alone.
    pub(crate) fn enter(&self, entries: &Collection<E>, index: usize) {
        let Some(across) = self.across() else {
            return;
        };
        let stop = self.stop_on(&entries[index], across);
        self.cursor.set(Some(stop.clone()));
        if let Some(control) = self.built.get(&stop)
            && focus::press_with_key(control, ConsumedKeys::ENTER)
        {
            self.activation.activate_pressed();
        }
    }

    /// Chooses every entry that can be chosen, or none once all are.
    pub(crate) fn choose_all(&self, entries: &Collection<E>) {
        self.selection.all(&self.choosable(entries));
    }

    /// Where Page Down (`forward`) or Page Up takes the cursor from `at`: on by as many rows as the view shows whole, to the nearest entry it may stop on.
    pub(crate) fn page(
        &self,
        entries: &Collection<E>,
        at: Option<usize>,
        forward: bool,
    ) -> Option<usize> {
        self.page_line(entries, Line::Entry(at.unwrap_or(0)), forward)?
            .entry()
    }

    /// [`page`](Self::page) onto the nearest entry `reachable` admits, for a walk along one cell of the rows.
    pub(crate) fn page_where(
        &self,
        entries: &Collection<E>,
        at: Option<usize>,
        forward: bool,
        reachable: &dyn Fn(usize) -> bool,
    ) -> Option<usize> {
        match self
            .places
            .page(Line::Entry(at.unwrap_or(0)), entries.len(), forward)?
        {
            Line::Head => None,
            Line::Entry(to) => entries.nearest_where(to, forward, reachable),
        }
    }

    /// Where Page Down (`forward`) or Page Up takes a cursor that can rest on the head from `from`: on by as many rows as the view shows whole under the head, to the nearest entry it may stop on, or up onto the head from a row a page or less below it. `None` while there is no entry it may stop on.
    pub(crate) fn page_line(
        &self,
        entries: &Collection<E>,
        from: Line,
        forward: bool,
    ) -> Option<Line> {
        match self.places.page(from, entries.len(), forward)? {
            Line::Head => Some(Line::Head),
            Line::Entry(to) => entries.nearest(to, forward).map(Line::Entry),
        }
    }

    /// Whether a query is still being typed, which is what makes a space a character rather than a key.
    pub(crate) fn is_searching(&self) -> bool {
        self.search.with(TypeAhead::is_searching)
    }

    /// Adds `c` to the query and walks the cursor from `at` to the next entry it may stop on whose text starts with the query, going round past the last, as [`TypeAhead::extend`] says.
    pub(crate) fn seek(&self, c: char, entries: &Collection<E>, at: Option<usize>) {
        if let Some(i) = self.sought(c, entries, at) {
            self.walk_to(entries, i, at, false);
        }
    }

    /// Adds `c` to the query and answers the next entry from `at` it may stop on whose text starts with the query, going round past the last, as [`TypeAhead::extend`] says, leaving the cursor where it is: for a host whose rows stand in panels of their own, each scrolled apart.
    pub(crate) fn sought(
        &self,
        c: char,
        entries: &Collection<E>,
        at: Option<usize>,
    ) -> Option<usize> {
        let mut needle = None;
        self.search.update(|search| needle = Some(search.extend(c)));
        needle?.find(at, entries.len(), |i| {
            entries[i].is_stop().then(|| entries[i].text().to_string())
        })
    }
}

impl<E: Entry + 'static, C: Stop<E::Key>> CollectionState<E, C> {
    /// The same state searched by what `query` holds: [`found`](Self::found) is what `find` makes of the entries and the query, worked out again whenever either changes.
    pub(crate) fn searched(
        self,
        query: RwSignal<String>,
        find: impl Fn(&Collection<E>, &str) -> Vec<Found> + 'static,
    ) -> Self {
        let entries = self.entries;
        let found = memo(move || query.with(|query| find(&entries.get(), query)));
        Self {
            query: Some(query),
            found: Some(found),
            ..self
        }
    }

    /// What is typed to search the entries, for a host searched by typing.
    pub(crate) fn query(&self) -> Option<RwSignal<String>> {
        self.query
    }

    /// What is typed to search the entries now, subscribing the caller to it, for a host searched by typing.
    pub(crate) fn query_text(&self) -> Option<Rc<str>> {
        self.query
            .map(|query| query.with(|query| Rc::from(query.as_str())))
    }

    /// What the query finds among the entries now, subscribing the caller to both, for a host searched by typing.
    pub(crate) fn found(&self) -> Option<Vec<Found>> {
        self.found.map(|found| found.get())
    }

    /// The entries a host shows, worked out again as they or what the query finds change: what `unsearched` makes of them while nothing is typed, else what `searched` makes of them and of what the query found.
    pub(crate) fn shown(
        &self,
        unsearched: impl Fn(&Collection<E>) -> Collection<E> + 'static,
        searched: impl Fn(&Collection<E>, &[Found]) -> Collection<E> + 'static,
    ) -> Memo<Collection<E>> {
        let (entries, query, found) = (self.entries, self.query, self.found);
        memo(move || {
            let all = entries.get();
            match (query, found) {
                (Some(query), Some(found)) if !query.with(String::is_empty) => {
                    found.with(|found| searched(&all, found))
                }
                _ => unsearched(&all),
            }
        })
    }

    /// The branches open, by key, outermost first, subscribing the caller to them: each one's rows are a panel beside its parent's.
    pub(crate) fn open_path(&self) -> Vec<E::Key> {
        self.open.get()
    }

    /// The branches open, by key, outermost first, read without subscribing.
    pub(crate) fn open_path_now(&self) -> Vec<E::Key> {
        self.open.peek()
    }

    /// Shuts every branch opened from the panel at `level`, the top one's being 0, or from a deeper one, then opens `key` from it when `key` names a branch listed, its rows the panel at `level + 1`: what Right and Enter on a branch do, and the pointer resting on any row of that panel. The branch already open from that panel stays open as it is, with whatever it opened in turn.
    pub(crate) fn open_branch(&self, level: usize, key: &E::Key) {
        let mut path = self.open.peek();
        if path.get(level) == Some(key) {
            return;
        }
        path.truncate(level);
        let branch = self
            .entries()
            .iter()
            .any(|entry| entry.key() == key && entry.kind() == RowKind::Branch);
        if branch {
            path.push(key.clone());
        }
        self.open.set_if_changed(path);
    }

    /// Shuts every branch opened from the panel at `level` or from a deeper one, unless `key` is the one open from it, which stays as it is: the pointer reaching a branch, before its own panel opens.
    pub(crate) fn shut_others_from(&self, level: usize, key: &E::Key) {
        let mut path = self.open.peek();
        if path.get(level) == Some(key) {
            return;
        }
        path.truncate(level);
        self.open.set_if_changed(path);
    }

    /// Shuts the deepest branch open and puts the cursor back on it, answering which it was: what Left and Escape do inside a branch. `None`, with nothing changed, while none is open.
    pub(crate) fn close_branch(&self) -> Option<E::Key> {
        let mut open = self.open.peek();
        let closed = open.pop()?;
        self.open.set(open);
        if let Some(start) = self.start() {
            self.cursor.set(Some(C::on(&closed, start)));
        }
        Some(closed)
    }

    /// Shuts every branch open, as committing a row in a menu closes the whole of it.
    pub(crate) fn close_all(&self) {
        self.open.set_if_changed(Vec::new());
    }
}

/// Keeps the cursor on a row while the entries change under it: when the entry it rests on is no longer listed, it moves to the one that took its place ([`Collection::successor`]), where it was across if that entry holds such a cell, so Enter still acts and a reader is still pointed at a row.
fn follow_a_removed_cursor<E: Entry + 'static, C: Stop<E::Key>>(
    entries: Reactive<Collection<E>>,
    cursor: RwSignal<Option<C>>,
    holds: Holds<E, C>,
) {
    let previous: RefCell<Option<Collection<E>>> = RefCell::new(None);
    effect(move || {
        let now = entries.get();
        let Some(before) = previous.replace(Some(now.clone())) else {
            return;
        };
        let Some(stop) = cursor.peek() else {
            return;
        };
        let Line::Entry(gone) = stop.line() else {
            return;
        };
        if now.position(gone).is_some() {
            return;
        }
        if let Some(at) = before.successor(&now, gone) {
            cursor.set(Some(stop_on(holds, &now[at], stop.across())));
        }
    });
}

#[cfg(test)]
#[path = "collection.test.rs"]
mod tests;

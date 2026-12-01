//! What a list, a long list or a tree walked by a cursor keeps of its rows by key rather than in the rows it builds: the flat, ordered [`Collection`] of its entries, and over it the [`CollectionState`] of the row the keyboard is on, the rows chosen and the letters typed, so building only the rows on screen never decides where the cursor can go.

use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::rc::Rc;

use telar::{
    Color, FocusRing, Reactive, RwSignal,
    focus::{self, FocusId},
    signal,
};

use crate::shared::rows::{BuiltRows, RowKey, RowPlaces, cursor_ring};
use crate::shared::selection::{Gesture, RowSelection};
use crate::shared::type_ahead::TypeAhead;

/// What one entry of a [`Collection`] says of itself to the state walking it: the key it is named by, the text type-ahead matches, and whether the cursor passes over it.
pub(crate) trait Entry {
    /// What the cursor, the selection and the built rows name the entry by.
    type Key: RowKey;

    /// The key, unique among the collection's entries.
    fn key(&self) -> &Self::Key;

    /// What type-ahead matches the letters typed against.
    fn text(&self) -> &str;

    /// Listed, but passed over by the cursor, type-ahead and the selection.
    fn disabled(&self) -> bool;
}

impl<E: Entry> Entry for Rc<E> {
    type Key = E::Key;

    fn key(&self) -> &Self::Key {
        E::key(self)
    }

    fn text(&self) -> &str {
        E::text(self)
    }

    fn disabled(&self) -> bool {
        E::disabled(self)
    }
}

/// What a step past the first or the last entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ends {
    /// Goes round to the other end.
    Wrap,
    /// Stays on the last entry it can stop on that way.
    Stop,
}

/// The entries a component shows, in order, as one flat list however it draws them. Equal only to itself, so a memo holding one notifies on every new list rather than comparing whole lists, and cloned by its pointer.
pub(crate) struct Collection<E>(Rc<Vec<E>>);

impl<E> Clone for Collection<E> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<E> PartialEq for Collection<E> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<E> Deref for Collection<E> {
    type Target = [E];

    fn deref(&self) -> &[E] {
        &self.0
    }
}

impl<E: Entry> Collection<E> {
    /// The collection of `entries`, in the order given.
    pub(crate) fn new(entries: Rc<Vec<E>>) -> Self {
        Self(entries)
    }

    /// Where the entry `key` stands, while it is listed.
    pub(crate) fn position(&self, key: &E::Key) -> Option<usize> {
        self.iter().position(|entry| entry.key() == key)
    }

    fn reachable(&self, index: usize) -> bool {
        !self[index].disabled()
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
        let from = from.min(self.len().checked_sub(1)?);
        let ahead = |forward: bool| match forward {
            true => (from..self.len()).find(|&i| self.reachable(i)),
            false => (0..=from).rev().find(|&i| self.reachable(i)),
        };
        ahead(forward).or_else(|| ahead(!forward))
    }

    /// Where one step `forward` or back takes the cursor from `from`, passing over entries it may not stop on and doing at either end what `ends` says; from no entry it lands on the [`first`](Self::first). `None` when there is no entry it may stop on.
    pub(crate) fn step(&self, from: Option<usize>, forward: bool, ends: Ends) -> Option<usize> {
        let Some(from) = from else {
            return self.first();
        };
        let count = self.len();
        match ends {
            Ends::Wrap => (1..=count)
                .map(|k| match forward {
                    true => (from + k) % count,
                    false => (from + count - k) % count,
                })
                .find(|&i| self.reachable(i)),
            Ends::Stop => {
                let beyond = match forward {
                    true => (from + 1..count).find(|&i| self.reachable(i)),
                    false => (0..from.min(count)).rev().find(|&i| self.reachable(i)),
                };
                beyond.or_else(|| self.nearest(from, !forward))
            }
        }
    }

    /// The keys of the entries the selection can name, in order: those not disabled that `choosable` admits. What a range and Ctrl+A choose among.
    pub(crate) fn choosable(&self, choosable: &dyn Fn(&E) -> bool) -> Vec<E::Key> {
        self.iter()
            .filter(|entry| !entry.disabled() && choosable(entry))
            .map(|entry| entry.key().clone())
            .collect()
    }
}

/// The cursor, the selection and type-ahead of a component walked by a cursor, kept by key over the [`Collection`] it shows, with where its rows stand for paging and revealing, and the controls of the rows built for pointing a reader at the cursor's.
///
/// The cursor is deliberately not the selection: walking the rows chooses nothing.
pub(crate) struct CollectionState<E: Entry> {
    entries: Box<dyn Fn() -> Collection<E>>,
    cursor: RwSignal<Option<E::Key>>,
    selection: RowSelection<E::Key>,
    choosable: Box<dyn Fn(&E) -> bool>,
    search: RefCell<TypeAhead>,
    places: RowPlaces,
    built: BuiltRows<E::Key>,
    focus: Cell<Option<FocusId>>,
}

impl<E: Entry + 'static> CollectionState<E> {
    /// The state over what `entries` reads, its rows standing where `places` says, with `selection` naming among them only the entries not disabled that `choosable` admits.
    pub(crate) fn new(
        entries: impl Fn() -> Collection<E> + 'static,
        selection: RowSelection<E::Key>,
        choosable: impl Fn(&E) -> bool + 'static,
        places: RowPlaces,
    ) -> Self {
        Self {
            entries: Box::new(entries),
            cursor: signal(None),
            selection,
            choosable: Box::new(choosable),
            search: RefCell::default(),
            places,
            built: BuiltRows::new(),
            focus: Cell::new(None),
        }
    }

    /// The entries now, subscribing the caller to them.
    pub(crate) fn entries(&self) -> Collection<E> {
        (self.entries)()
    }

    /// The rows chosen, by key.
    pub(crate) fn selection(&self) -> &RowSelection<E::Key> {
        &self.selection
    }

    /// Where the rows stand in the scroll, built or not.
    pub(crate) fn places(&self) -> &RowPlaces {
        &self.places
    }

    /// The controls of the rows built, by key, which each row records itself in while it is built.
    pub(crate) fn built(&self) -> BuiltRows<E::Key> {
        self.built
    }

    /// The key the cursor rests on, read without subscribing, whether or not its entry is still listed.
    pub(crate) fn cursor(&self) -> Option<E::Key> {
        self.cursor.peek()
    }

    /// Puts the cursor on `key` without scrolling to it or touching the selection: a row the pointer acted on.
    pub(crate) fn put_cursor(&self, key: &E::Key) {
        self.cursor.set(Some(key.clone()));
    }

    /// Records the control that holds the keyboard for the whole component, once it is built.
    pub(crate) fn set_focus(&self, focus: Option<FocusId>) {
        self.focus.set(focus);
    }

    /// Moves the keyboard to the component, as a press on one of its rows does.
    pub(crate) fn take_focus(&self) {
        if let Some(id) = self.focus.get() {
            focus::request_from_pointer(id);
        }
    }

    fn choosable(&self, entries: &Collection<E>) -> Vec<E::Key> {
        entries.choosable(&self.choosable)
    }

    fn first_selected(&self, entries: &Collection<E>) -> Option<usize> {
        let key = self.selection.first_of(entries.iter().map(Entry::key))?;
        entries.position(&key)
    }

    /// Where the keys act from: the cursor while its entry is listed, else the first entry chosen.
    pub(crate) fn at(&self, entries: &Collection<E>) -> Option<usize> {
        self.cursor
            .peek()
            .and_then(|key| entries.position(&key))
            .or_else(|| self.first_selected(entries))
    }

    /// Where among the entries the cursor rests, while it rests on one listed, subscribing the caller to both: the row kept built wherever the view is.
    pub(crate) fn cursor_index(&self) -> Option<usize> {
        let entries = self.entries();
        self.cursor
            .with(|cursor| entries.position(cursor.as_ref()?))
    }

    /// The control of the row the cursor rests on, while it is built: what a reader is pointed at.
    pub(crate) fn cursor_row(&self) -> Option<FocusId> {
        self.built.get(&self.cursor.get()?)
    }

    /// Whether the row `key` wears the cursor's ring: while it is the cursor's and the keyboard, not the pointer, moved the focus.
    pub(crate) fn shows_cursor(&self, key: &E::Key) -> bool {
        self.focus.get().is_some_and(focus::is_focus_visible)
            && self.cursor.with(|cursor| cursor.as_ref() == Some(key))
    }

    /// The ring the component wears itself while it holds the keyboard, in `color` where it was given one: the cursor's, while the cursor rests on no entry listed, so an empty component still shows where the keyboard is.
    pub(crate) fn own_ring(&self, color: &Option<Reactive<Color>>) -> Option<FocusRing> {
        self.cursor_index().is_none().then(|| cursor_ring(color))
    }

    /// Puts the cursor where Tab arriving at the component should find it, unless its entry is still listed: on the first entry chosen, or on the first it can stop on.
    pub(crate) fn seed_cursor(&self) {
        let entries = self.entries();
        if self
            .cursor
            .peek()
            .is_some_and(|key| entries.position(&key).is_some())
        {
            return;
        }
        if let Some(i) = self.first_selected(&entries).or_else(|| entries.first()) {
            self.cursor.set(Some(entries[i].key().clone()));
            self.selection.anchor_at(entries[i].key());
        }
    }

    /// Puts the cursor on the entry at `index` and scrolls its row into view.
    pub(crate) fn move_to(&self, entries: &Collection<E>, index: usize) {
        self.cursor.set(Some(entries[index].key().clone()));
        self.places.reveal(index);
    }

    /// Moves the cursor from `from` to `index`, choosing every entry between the anchor and it when `ranging`, and making it the anchor otherwise.
    pub(crate) fn walk_to(
        &self,
        entries: &Collection<E>,
        index: usize,
        from: Option<usize>,
        ranging: bool,
    ) {
        self.move_to(entries, index);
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

    /// Puts the cursor on the entry `key` and the keyboard on the component, as a reader moving to that row asks.
    pub(crate) fn reach(&self, key: &E::Key) {
        let entries = self.entries();
        if let Some(index) = entries.position(key) {
            self.walk_to(&entries, index, None, false);
        }
        if let Some(component) = self.focus.get() {
            focus::request(component);
        }
    }

    /// Puts the cursor on the entry at `index` and does what `gesture` asks of it, answering whether it did: a disabled entry is neither reached nor chosen.
    pub(crate) fn choose(&self, entries: &Collection<E>, index: usize, gesture: Gesture) -> bool {
        let entry = &entries[index];
        if entry.disabled() {
            return false;
        }
        let from = self.cursor.peek();
        self.cursor.set(Some(entry.key().clone()));
        self.selection.apply(
            gesture,
            entry.key(),
            || self.choosable(entries),
            from.as_ref(),
        );
        true
    }

    /// What a press on the row `key` does: `act` with its entry and the gesture the modifiers held ask for, then the keyboard moved to the component.
    pub(crate) fn press(&self, key: &E::Key, act: impl FnOnce(&Collection<E>, usize, Gesture)) {
        let entries = self.entries();
        if let Some(index) = entries.position(key) {
            act(
                &entries,
                index,
                Gesture::of_press(self.selection.mode(), telar::modifiers()),
            );
        }
        self.take_focus();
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
        let to = self
            .places
            .page(Some(at.unwrap_or(0)), entries.len(), forward);
        entries.nearest(to.unwrap_or(0), forward)
    }

    /// Whether a query is still being typed, which is what makes a space a character rather than a key.
    pub(crate) fn is_searching(&self) -> bool {
        self.search.borrow().is_searching()
    }

    /// Adds `c` to the query and walks the cursor from `at` to the next entry it may stop on whose text starts with the query, going round past the last, as [`TypeAhead::extend`] says.
    pub(crate) fn seek(&self, c: char, entries: &Collection<E>, at: Option<usize>) {
        let needle = self.search.borrow_mut().extend(c);
        let found = needle.find(at, entries.len(), |i| {
            (!entries[i].disabled()).then(|| entries[i].text().to_string())
        });
        if let Some(i) = found {
            self.walk_to(entries, i, at, false);
        }
    }
}

#[cfg(test)]
#[path = "collection.test.rs"]
mod tests;

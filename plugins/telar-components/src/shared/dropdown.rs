//! What a `select` and a `combobox` do with the list box they drop, which [`dropped_list`](crate::shared::dropped_list) draws — what it holds, whether it is open, the keys that open it, walk it and choose in it — and the widths and offsets every panel dropped under a control takes.

use std::cell::Cell;
use std::rc::Rc;
use telar::{
    ChordModifiers, ConsumedKeys, ControlSize, Key, NamedKey, NodeId, OwnerCell, Reactive,
    ReadSignal, Rect, RwSignal, Tone, effect,
    focus::{self, FocusId},
    signal, untrack,
};

use crate::EmptyContent;
use crate::collections::list::list_box::{Options, Picking};
use crate::shared;
use crate::shared::collection::Ends;
use crate::shared::declared_rows::RowCollection;
use crate::shared::rows::RowKey;
use crate::shared::search::Searching;
use crate::shared::selection::Selection;
use crate::shared::type_ahead::is_typed;

/// How many ems wide a trigger and the panel it opens are when their tokens name no width: room for a two-word label beside the caret, and a width the panel lines up under.
const WIDTH_EMS: f32 = 13.0;

/// The width a trigger of `size` and its panel take: what the tokens of the component they belong to name, else [`WIDTH_EMS`].
pub(crate) fn width(size: ControlSize, token: Option<f32>) -> f32 {
    shared::width_or_measure(size, token, WIDTH_EMS)
}

/// The space between a panel and the control of `size` it drops from: what the tokens of the component it belongs to name, at the regular size and scaled to `size`, else [`metrics::popup_offset`](crate::metrics::popup_offset).
pub(crate) fn offset(size: ControlSize, token: Option<f32>) -> f32 {
    token.map_or_else(
        || shared::popup_offset(size),
        |offset| offset * size.scale(),
    )
}

/// The width a panel opens at: its own, widened to its trigger's — a narrower list would read as a different control — but only ever widened, so a trigger narrowed by the room it has still opens a list its rows fit.
pub(crate) fn panel_width(own: f32, trigger: NodeId, laid: &ReadSignal<Rect>) -> f32 {
    telar::anchor_rect(trigger, laid).width.max(own)
}

/// The list box a control drops under its frame: the choices, the selection they bind, and what picking one does.
#[derive(Clone)]
pub(crate) struct Dropping<T: RowKey> {
    /// The size of the control: the panel's padding and offset, and the rows'.
    pub size: ControlSize,
    /// The choices, as the control's markup declares them now.
    pub rows: Reactive<RowCollection<T>>,
    /// What the rows are tinted with, as a [`select`](crate::select)'s `tone` says.
    pub tone: Reactive<Tone>,
    /// The choices held, which picking a row writes.
    pub selection: Selection<T>,
    pub picking: Picking<T>,
    /// The least width the panel opens at, at the control's size.
    pub width: fn(ControlSize) -> f32,
    pub offset: fn(ControlSize) -> f32,
    pub searched: SearchedBy,
    /// Whether more choices are on their way: said under the rows, beside a spinner, while it reads true.
    pub loading: Reactive<bool>,
}

/// What the choices of a dropped list are searched by.
#[derive(Clone)]
pub(crate) enum SearchedBy {
    /// By nothing: the list is walked from its control alone.
    Nothing,
    /// By what is typed into the control it drops from, `query`, with what `empty` holds shown while it finds none.
    Control {
        query: RwSignal<String>,
        empty: EmptyContent,
    },
    /// By a field over the rows, which takes the keyboard while the list is open and answers `keys`. What was typed is gone the next time it opens.
    Field {
        searching: Searching,
        keys: Rc<dyn Fn(&Key) -> bool>,
    },
}

/// The state of a list dropped under a control, which the control's handlers read: whether it is open, the list open now, rebuilt on every open, and the list's own control while it is open, which the control names as the one it controls.
pub(crate) struct Dropped<T: RowKey> {
    pub open: RwSignal<bool>,
    pub shown: RwSignal<Option<Options<T>>>,
    pub list: RwSignal<Option<FocusId>>,
    /// Which way Tab moves the keyboard on once the list is shut.
    pub tabbed: RwSignal<Option<Tabbed>>,
}

/// Which way Tab takes the keyboard on from a control whose list or menu it shut.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tabbed {
    Forward,
    Backward,
}

impl Tabbed {
    /// The way the Tab being answered goes: back with Shift.
    pub(crate) fn pressed() -> Self {
        match telar::modifiers().is_shift {
            true => Self::Backward,
            false => Self::Forward,
        }
    }

    /// Moves the keyboard that way once what is shutting has given it back to the control, since while it is up it holds Tab.
    pub(crate) fn go_on(self) {
        telar::after_settle(move || match self {
            Self::Backward => telar::focus::focus_previous(),
            Self::Forward => telar::focus::focus_next(),
        });
    }
}

impl<T: RowKey> Dropped<T> {
    /// A list shut.
    pub(crate) fn shut() -> Self {
        Self {
            open: signal(false),
            shown: signal(None),
            list: signal(None),
            tabbed: signal(None),
        }
    }

    /// Whether the list box is on screen, which is what a combobox says it is expanded by: with a search that finds nothing, what is open shows only the words saying so.
    pub(crate) fn shows_list(&self) -> bool {
        self.open.get()
            && self
                .shown
                .with(|options| options.as_ref().is_some_and(|options| options.shows_any()))
    }

    /// The list box while it is [on screen](Self::shows_list), which the control names as the one it controls.
    pub(crate) fn controlled(&self) -> Option<FocusId> {
        self.shows_list().then(|| self.list.get()).flatten()
    }

    /// Has the Tab being answered move the keyboard on once the open list is shut. The caller shuts it.
    pub(crate) fn tab_on(&self) {
        self.tabbed.set(Some(Tabbed::pressed()));
    }
}

impl<T: RowKey> Clone for Dropped<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: RowKey> Copy for Dropped<T> {}

/// Where the cursor lands as a shut list opens.
#[derive(Clone, Copy)]
pub(crate) enum Landing {
    /// On the first row chosen, or nowhere while none is.
    Chosen,
    First,
    Last,
    /// For a character typed on a shut select: in its search field's query, or on the first row from the one chosen whose label starts with it.
    Typed(char),
}

/// What a dropdown's trigger keeps while its list is `open` or shut: the vertical arrows, Home, End, Enter, Space and the characters it finds a row by either way; shut, Alt+Down, which opens it; open, Alt+Up, which chooses the row under the cursor, Escape, which shuts it, and Tab, which chooses that row and moves on.
fn trigger_keys(open: bool) -> ConsumedKeys {
    let either = ConsumedKeys::VERTICAL_ARROWS
        | ConsumedKeys::EDGES
        | ConsumedKeys::ACTIVATION
        | ConsumedKeys::CHARACTERS;
    match open {
        true => {
            either
                | ConsumedKeys::ARROW_UP.chord(ChordModifiers::ALT)
                | ConsumedKeys::ESCAPE
                | ConsumedKeys::TAB
        }
        false => either | ConsumedKeys::ARROW_DOWN.chord(ChordModifiers::ALT),
    }
}

/// Moves the cursor of the open list `options` as `key` asks, and answers whether it did: the vertical arrows step, going round at either end, Home and End go to the ends, all of them pressed plain, and, in a list with no search field, a character typed finds a row by how its label starts, a space only inside a query under way.
pub(crate) fn steer<T: RowKey>(options: Options<T>, key: &Key) -> bool {
    if super::walk_chord(key, telar::modifiers()) {
        return false;
    }
    let rows = options.shown();
    let at = options
        .state
        .cursor()
        .and_then(|cursor| rows.position(&cursor.row));
    let typing_ahead = options.state.query().is_none();
    let target = match key {
        Key::Named(NamedKey::ArrowDown) => rows.step(at, true, Ends::Wrap),
        Key::Named(NamedKey::ArrowUp) if at.is_none() => rows.last(),
        Key::Named(NamedKey::ArrowUp) => rows.step(at, false, Ends::Wrap),
        Key::Named(NamedKey::Home) => rows.first(),
        Key::Named(NamedKey::End) => rows.last(),
        Key::Named(NamedKey::Space) if typing_ahead && options.state.is_searching() => {
            options.state.sought(' ', &rows, at)
        }
        Key::Char(c) if typing_ahead && is_typed(*c) => options.state.sought(*c, &rows, at),
        _ => return false,
    };
    if let Some(i) = target {
        options.state.move_to(&rows, i);
    }
    true
}

/// Puts the cursor of the list `options` just opened where `landing` says.
pub(crate) fn land<T: RowKey>(options: Options<T>, landing: Landing) {
    let rows = options.shown();
    let chosen = options
        .state
        .selection()
        .first_of(rows.iter().map(|row| &row.id))
        .and_then(|id| rows.position(&id));
    let go = |rows: &RowCollection<T>, to: Option<usize>| {
        if let Some(i) = to {
            options.state.move_to(rows, i);
        }
    };
    match (landing, options.state.query()) {
        (Landing::Chosen, _) => go(&rows, chosen),
        (Landing::First, _) => go(&rows, rows.first()),
        (Landing::Last, _) => go(&rows, rows.last()),
        (Landing::Typed(c), Some(query)) => {
            query.set(c.to_string());
            let found = options.shown();
            go(&found, found.first());
        }
        (Landing::Typed(c), None) => {
            go(&rows, chosen);
            options.state.seek(c, &rows, chosen);
        }
    }
}

/// Where the cursor of a list searched goes once what was typed is erased.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Erased {
    /// Onto the first row, as with any query: a search beside the choice, which the erasing leaves as it is.
    First,
    /// Onto none: the text is the choice, and erasing it asks for none, so Enter picks nothing.
    Nowhere,
}

/// Puts the cursor on the first row the query finds each time it changes after the list opens, so a list narrowed by typing always leads with its first match, and where `erased` says once nothing is typed.
pub(crate) fn follow_query<T: RowKey>(options: Options<T>, erased: Erased) {
    let Some(query) = options.state.query() else {
        return;
    };
    let opened = Cell::new(true);
    effect(move || {
        let typed = query.with(|query| !query.is_empty());
        if opened.replace(false) {
            return;
        }
        untrack(|| {
            if !typed && erased == Erased::Nowhere {
                options.state.lift_cursor();
                return;
            }
            let rows = options.shown();
            if let Some(first) = rows.first() {
                options.state.move_to(&rows, first);
            }
        });
    });
}

/// What the trigger of a select does with a press and a key, over the list `dropped` it opens.
pub(crate) struct Opener<T: RowKey> {
    dropped: Dropped<T>,
    /// Where the cursor lands as the list opens.
    pub landing: OwnerCell<Landing>,
}

impl<T: RowKey> Clone for Opener<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: RowKey> Copy for Opener<T> {}

impl<T: RowKey> Opener<T> {
    pub(crate) fn new(dropped: Dropped<T>) -> Self {
        Self {
            dropped,
            landing: OwnerCell::new(Landing::Chosen),
        }
    }

    fn open_at(&self, at: Landing) {
        self.landing.update(|landing| *landing = at);
        self.dropped.open.set(true);
    }

    /// Opens the list on the choice held, or shuts it.
    pub(crate) fn toggle(&self) {
        match self.dropped.open.peek() {
            true => self.dropped.open.set(false),
            false => self.open_at(Landing::Chosen),
        }
    }

    fn press_cursor(&self, key: ConsumedKeys) {
        let row = self
            .dropped
            .shown
            .peek()
            .as_ref()
            .and_then(|options| options.state.cursor_control());
        match row {
            Some(row) => {
                focus::press_with_key(row, key);
            }
            None => self.dropped.open.set(false),
        }
    }

    /// The keys the trigger takes now, read reactively.
    pub(crate) fn keys(&self) -> ConsumedKeys {
        trigger_keys(self.dropped.open.get())
    }

    /// The control of the row the cursor is on while the list is open, read reactively: a select keeps the keyboard while its list is open, so it is what points a reader at the row.
    pub(crate) fn pointed(&self) -> Option<FocusId> {
        let Dropped { open, shown, .. } = self.dropped;
        open.get()
            .then(|| shown.with(|options| options.as_ref()?.state.cursor_control()))
            .flatten()
    }

    /// What a key does on the trigger, as the select-only combobox pattern has it. Shut, Down, Up, Alt+Down, Enter and Space open the list on the choice held, Home and End on the first and last row, and a character on the first row it starts. Open, the arrows and the edges move the cursor without choosing, a character finds a row, Enter, Space, Alt+Up and Tab choose the row under the cursor (Tab moving on, as a field keeps what was typed when it is left), and Escape shuts it with nothing chosen.
    ///
    /// One handler on the trigger, which lives for the widget's whole life. The panel is rebuilt on every open and would lose a handler hung on it; a search field over it answers the same keys through it, but for a space, which is typed.
    pub(crate) fn on_key(&self, key: &Key) -> bool {
        let Dropped { open, shown, .. } = self.dropped;
        let mods = telar::modifiers();
        let options = shown.peek().filter(|_| open.peek());
        let Some(options) = options else {
            if open.peek() {
                return false;
            }
            match key {
                Key::Named(NamedKey::ArrowDown) if mods.is_plain() || mods == shared::ALT => {
                    self.open_at(Landing::Chosen)
                }
                Key::Named(NamedKey::ArrowUp) if mods.is_plain() => self.open_at(Landing::Chosen),
                Key::Named(NamedKey::Home) if mods.is_plain() => self.open_at(Landing::First),
                Key::Named(NamedKey::End) if mods.is_plain() => self.open_at(Landing::Last),
                Key::Char(c) if is_typed(*c) => self.open_at(Landing::Typed(*c)),
                // Enter and Space fall through to the press, which opens it.
                _ => return false,
            }
            return true;
        };
        match key {
            // `dispatch_overlays` only dismisses when nothing holds focus: right for a field, which blurs itself first, and wrong here, where the focused thing is the control the list belongs to.
            Key::Named(NamedKey::Escape) => open.set(false),
            Key::Named(NamedKey::ArrowUp) if mods == shared::ALT => {
                self.press_cursor(ConsumedKeys::ENTER)
            }
            key if steer(options, key) => {}
            Key::Named(NamedKey::Tab) => {
                self.dropped.tab_on();
                self.press_cursor(ConsumedKeys::ENTER);
            }
            Key::Named(NamedKey::Enter) => self.press_cursor(ConsumedKeys::ENTER),
            Key::Named(NamedKey::Space) if options.state.query().is_none() => {
                self.press_cursor(ConsumedKeys::SPACE)
            }
            _ => return false,
        }
        // Taken, so the list the panel scrolls does not also answer an arrow by scrolling when it holds focus.
        true
    }
}

#[cfg(test)]
#[path = "dropdown.test.rs"]
mod tests;

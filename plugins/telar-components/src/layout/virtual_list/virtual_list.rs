//! [`virtual_list`]: a long list of rows to choose from, one or several, walked from the keyboard, with only the rows on screen built.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, AlignItems, Children, Clip, ClippedItem, Color, FocusRing, Handler, Key, KeyNav,
    KeyNavMove, LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle, Memo, NamedKey, Props,
    Reactive, RwSignal, StyledContainer, Text, TextWrap, box_item,
    focus::{self, FocusId, Role, SetPosition},
    key_nav_apply, memo, signal,
};

use crate::layout::list::list::ListTokens;
use crate::shared;
use crate::shared::rows::{
    BuiltRows, RowKey, RowPlaces, RowState, counted, cursor_ring, row_wash, with_empty_state,
};
use crate::shared::selection::{Gesture, RowSelection, SelectionMode};
use crate::shared::type_ahead::TypeAhead;
use telar::ControlSize;

const OVERSCAN: usize = 4;

/// One row of a [`virtual_list`], as data: the key the selection names it by, the caller's own, what it says, and quiet trailing text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ListRow<K> {
    /// Unique among the list's rows.
    pub id: K,
    pub label: Arc<str>,
    /// Quiet trailing text: a count, a size, a date.
    pub detail: Option<Arc<str>>,
    /// Listed, but passed over by the keyboard and never chosen.
    pub disabled: bool,
}

impl<K: RowKey> ListRow<K> {
    pub fn new(id: K, label: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            label: label.into(),
            detail: None,
            disabled: false,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<Arc<str>>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// What [`VirtualListProps::row`] builds a row's content with.
pub type RowBuilder<K> = Rc<dyn Fn(&ListRow<K>) -> Result<Box<dyn LayoutItem>, LayoutError>>;

/// A list of any length to choose rows from, read by a screen reader as a list box.
///
/// It fills the height its parent gives it and scrolls within it, building only the rows on screen and the row the keyboard's cursor is on, so ten thousand rows cost what a screenful does and a reader is pointed at the cursor's row wherever the view is scrolled. Every row stands at [`ListTokens::row_height`] of the list's size, which is what lets it place the rows it has not built, unless [`wrap`](Self::wrap) lets rows grow: then each is measured once built, and stands at the row height until then.
///
/// The keyboard walks a cursor over the rows — the arrows, Home and End, Page Up and Page Down, and type-ahead on the rows' labels — and Enter, Space or a press chooses the row it is on. A reader hears the row the cursor is on as it moves. In [`SelectionMode::Multiple`] the list says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`SelectionMode::Multiple`] says.
#[derive(Props)]
pub struct VirtualListProps<K: RowKey> {
    #[props(into, default)]
    pub items: Reactive<Vec<ListRow<K>>>,
    /// How large the rows are drawn: their height, padding and text, and the message shown while there are none, as [`ControlSize`] works them out. What [`row`](Self::row) builds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// How many rows can be chosen at once.
    #[props(default)]
    pub selection_mode: SelectionMode,
    /// The bound selection in [`SelectionMode::Single`], by row key. `None` (the default) is uncontrolled.
    #[props(some, into, default)]
    pub selected: Option<RwSignal<Option<K>>>,
    /// The bound selection in [`SelectionMode::Multiple`], by row key. `None` (the default) is uncontrolled and starts empty.
    #[props(some, into, default)]
    pub selected_rows: Option<RwSignal<HashSet<K>>>,
    /// Fired with the row a press or Enter chose on its own, and in [`SelectionMode::Single`] the row Space chose.
    #[props(some, default)]
    pub on_select: Option<Handler<fn(ListRow<K>)>>,
    /// Fired with every row chosen each time a press or a key changes them, in [`SelectionMode::Multiple`].
    #[props(some, default)]
    pub on_selection_change: Option<Handler<fn(HashSet<K>)>>,
    /// Builds what a row shows, in place of its label and detail. The row itself — its height, its wash and what a reader hears it as — stays the list's.
    #[props(some, default)]
    pub row: Option<RowBuilder<K>>,
    /// Whether a row may run onto more lines than one: its label wraps at the row's width instead of being cut off where the row ends, and what [`row`](Self::row) builds is given the height it asks for, the row growing to hold it. Off (the default), every row is one row height tall, and nothing is measured.
    #[props(default)]
    pub wrap: bool,
    /// What a reader calls the list.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// What the list says while it has no rows and [`empty`](Self::empty) builds nothing, and a reader hears as a status. `None` (the default) uses the localized `telar_components.nothing_to_show` message.
    #[props(some, into, default)]
    pub empty_label: Option<Reactive<String>>,
    /// Accent for the selection and the keyboard cursor. `None` (the default) falls back to the theme's washes and focus ring.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// What the list shows while it has no rows, in place of [`empty_label`](Self::empty_label); when it builds nothing, the label shows instead.
    #[props(default)]
    pub empty: Children,
}

/// A long list of rows to choose one or several from, with only the rows on screen built.
pub fn virtual_list<K: RowKey>(
    props: VirtualListProps<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let VirtualListProps {
        items,
        size,
        selection_mode,
        selected,
        selected_rows,
        on_select,
        on_selection_change,
        row,
        wrap,
        label,
        empty_label,
        color,
        empty,
    } = props;
    let selection = RowSelection::new(selection_mode, selected, selected_rows, on_selection_change);
    let rows = memo(move || Rows(Rc::new(items.get())));
    let row_height = ListTokens::current().row_height(size);
    let ring_color = color.clone();

    let mut made: Option<Rc<List<K>>> = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().flex_grow(1.0), |viewport| {
        let list = Rc::new(List {
            rows,
            cursor: signal(None),
            selection,
            search: RefCell::default(),
            on_select,
            places: RowPlaces::new(viewport, size, row_height, wrap),
            focus: Cell::new(None),
            built: BuiltRows::new(),
        });
        made = Some(list.clone());
        let source = {
            let list = list.clone();
            move || counted(&list.rows())
        };
        let cursor = {
            let list = list.clone();
            move || list.cursor_index()
        };
        let built = list.places.clone().list(
            OVERSCAN,
            source,
            |item: &(ListRow<K>, usize)| item.clone(),
            move |index, (item, count)| {
                build_row(&list, item, place(index, count), row.as_ref(), &color)
            },
            cursor,
        )?;
        Ok(box_item(built))
    })?;
    let list = made.expect("a scroll area builds its content before it returns");

    let (seeding, keys, cursor, ringed) = (list.clone(), list.clone(), list.clone(), list.clone());
    let scroll = scroll
        .control(Role::ListBox)
        .focus_ring(move || ringed.own_ring(&ring_color))
        .on_focus(move |now| {
            if now {
                seeding.seed_cursor();
            }
        })
        .active_descendant(move || cursor.cursor_row())
        .on_focused_key(move |key: &Key| keys.on_key(key));
    let scroll = match list.selection.is_multiple() {
        true => scroll.multiselectable(),
        false => scroll,
    };
    list.focus.set(scroll.focus_id());
    let scroll = match label {
        Some(label) => box_item(scroll.a11y_label(move || label.get())),
        None => box_item(scroll),
    };
    with_empty_state(
        size,
        scroll,
        move || rows.with(|rows| rows.0.is_empty()),
        row_height,
        empty_label,
        empty,
    )
}

/// The rows as given. Equal only to itself, so the memo notifies on every new list rather than comparing whole lists.
#[derive(Clone)]
struct Rows<K>(Rc<Vec<ListRow<K>>>);

impl<K> PartialEq for Rows<K> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

struct List<K: RowKey> {
    rows: Memo<Rows<K>>,
    /// The row the keyboard is on. Deliberately not the selection: walking the list chooses nothing.
    cursor: RwSignal<Option<K>>,
    selection: RowSelection<K>,
    search: RefCell<TypeAhead>,
    on_select: Option<Handler<fn(ListRow<K>)>>,
    places: RowPlaces,
    focus: Cell<Option<FocusId>>,
    built: BuiltRows<K>,
}

impl<K: RowKey> List<K> {
    fn rows(&self) -> Rc<Vec<ListRow<K>>> {
        self.rows.with(|rows| rows.0.clone())
    }

    fn index_of(rows: &[ListRow<K>], id: Option<K>) -> Option<usize> {
        let id = id?;
        rows.iter().position(|row| row.id == id)
    }

    fn first_selected(&self, rows: &[ListRow<K>]) -> Option<usize> {
        Self::index_of(
            rows,
            self.selection.first_of(rows.iter().map(|row| &row.id)),
        )
    }

    /// Where the keys act from: the cursor while its row is listed, else the first row chosen.
    fn at(&self, rows: &[ListRow<K>]) -> Option<usize> {
        Self::index_of(rows, self.cursor.peek()).or_else(|| self.first_selected(rows))
    }

    fn shows_cursor(&self, id: &K) -> bool {
        self.focus.get().is_some_and(focus::is_focus_visible)
            && self.cursor.with(|cursor| cursor.as_ref() == Some(id))
    }

    /// Where among the rows the cursor rests, while it rests on a row listed: the row kept built wherever the view is.
    fn cursor_index(&self) -> Option<usize> {
        Self::index_of(&self.rows(), self.cursor.get())
    }

    fn cursor_row(&self) -> Option<FocusId> {
        self.built.get(&self.cursor.get()?)
    }

    /// The ring the list wears itself while it holds the keyboard: the cursor's, while the cursor rests on no row listed, so an empty list still shows where the keyboard is.
    fn own_ring(&self, color: &Option<Reactive<Color>>) -> Option<FocusRing> {
        self.cursor_index().is_none().then(|| cursor_ring(color))
    }

    /// Puts the cursor where Tab arriving at the list should find it: on the first row chosen, or on the first row it can stop on.
    fn seed_cursor(&self) {
        let rows = self.rows();
        if Self::index_of(&rows, self.cursor.peek()).is_some() {
            return;
        }
        let start = self
            .first_selected(&rows)
            .or_else(|| walk(&rows, None, KeyNavMove::First));
        if let Some(i) = start {
            self.cursor.set(Some(rows[i].id.clone()));
            self.selection.anchor_at(&rows[i].id);
        }
    }

    fn move_to(&self, rows: &[ListRow<K>], index: usize) {
        self.cursor.set(Some(rows[index].id.clone()));
        self.places.reveal(index);
    }

    /// Puts the cursor on the row `id` and the keyboard on the list, as a reader moving to that row asks.
    fn reach(&self, id: &K) {
        let rows = self.rows();
        if let Some(index) = rows.iter().position(|row| row.id == *id) {
            self.walk_to(&rows, index, None, false);
        }
        if let Some(list) = self.focus.get() {
            focus::request(list);
        }
    }

    /// Moves the cursor from `from` to `index`, choosing every row between the anchor and it when `ranging`, and making it the anchor otherwise.
    fn walk_to(&self, rows: &[ListRow<K>], index: usize, from: Option<usize>, ranging: bool) {
        self.move_to(rows, index);
        let id = &rows[index].id;
        if ranging {
            let from = from.map(|i| rows[i].id.clone());
            self.selection.apply(
                Gesture::Range { keep: false },
                id,
                || choosable(rows),
                from.as_ref(),
            );
        } else {
            self.selection.anchor_at(id);
        }
    }

    /// Does what `gesture` asks of `row`, and tells [`on_select`](VirtualListProps::on_select) of a row chosen on its own.
    fn act(&self, rows: &[ListRow<K>], row: &ListRow<K>, gesture: Gesture) {
        if row.disabled {
            return;
        }
        let from = self.cursor.peek();
        self.cursor.set(Some(row.id.clone()));
        self.selection
            .apply(gesture, &row.id, || choosable(rows), from.as_ref());
        if gesture == Gesture::Only
            && let Some(on_select) = &self.on_select
        {
            on_select.run(row.clone());
        }
    }

    fn press(&self, id: &K) {
        let rows = self.rows();
        if let Some(row) = rows.iter().find(|row| row.id == *id) {
            let gesture = Gesture::of_press(self.selection.mode(), telar::modifiers());
            self.act(&rows, row, gesture);
        }
        if let Some(id) = self.focus.get() {
            focus::request_from_pointer(id);
        }
    }

    fn seek(&self, c: char, rows: &[ListRow<K>], at: Option<usize>) {
        let needle = self.search.borrow_mut().extend(c);
        let found = needle.find(at, rows.len(), |i| {
            (!rows[i].disabled).then(|| rows[i].label.to_string())
        });
        if let Some(i) = found {
            self.walk_to(rows, i, at, false);
        }
    }

    fn on_key(&self, key: &Key) -> bool {
        let rows = self.rows();
        if rows.is_empty() {
            return false;
        }
        let at = self.at(&rows);
        let modifiers = telar::modifiers();
        let multiple = self.selection.is_multiple();
        let paged = |forward: bool| {
            let to = self.places.page(Some(at.unwrap_or(0)), rows.len(), forward);
            nearest_reachable(&rows, to.unwrap_or(0), forward)
        };
        let target = match key {
            Key::Char('a' | 'A')
                if multiple && modifiers.is_primary(telar::keyboard_convention()) =>
            {
                self.selection.all(&choosable(&rows));
                return true;
            }
            Key::Named(NamedKey::Space) if self.search.borrow().is_searching() => {
                self.seek(' ', &rows, at);
                return true;
            }
            Key::Named(NamedKey::Space) if multiple => {
                let gesture = match modifiers.is_shift {
                    true => Gesture::Range { keep: false },
                    false => Gesture::Toggle,
                };
                if let Some(i) = at {
                    self.act(&rows, &rows[i], gesture);
                }
                return true;
            }
            Key::Named(NamedKey::Enter | NamedKey::Space) => {
                if let Some(i) = at {
                    self.act(&rows, &rows[i], Gesture::Only);
                }
                return true;
            }
            Key::Named(NamedKey::PageDown) => paged(true),
            Key::Named(NamedKey::PageUp) => paged(false),
            Key::Char(c) if !c.is_control() && !modifiers.is_ctrl && !modifiers.is_meta => {
                self.seek(*c, &rows, at);
                return true;
            }
            key => match KeyNav::default().interpret(key) {
                Some(KeyNavMove::Cancel | KeyNavMove::Activate) | None => return false,
                Some(movement) => walk(&rows, at, movement),
            },
        };
        if let Some(i) = target {
            self.walk_to(&rows, i, at, multiple && modifiers.is_shift);
        }
        true
    }
}

/// The ids of the rows that can be chosen, in the order shown: what a range and Ctrl+A choose among.
fn choosable<K: RowKey>(rows: &[ListRow<K>]) -> Vec<K> {
    rows.iter()
        .filter(|row| !row.disabled)
        .map(|row| row.id.clone())
        .collect()
}

/// The place of the row at `index` among all `count` rows, which a reader cannot count from the rows that are built.
fn place(index: usize, count: usize) -> SetPosition {
    SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::MIN.saturating_add(index as u32),
        size: NonZeroU32::new(count as u32).expect("a row is one of the rows counted"),
    }
}

/// Where `movement` takes the cursor from `at`, passing over rows it may not stop on; `None` when there are none it may.
fn walk<K>(rows: &[ListRow<K>], at: Option<usize>, movement: KeyNavMove) -> Option<usize> {
    let count = rows.len();
    let reachable = |i: usize| !rows[i].disabled;
    match (movement, at) {
        (KeyNavMove::Last, _) => nearest_reachable(rows, count.checked_sub(1)?, false),
        (KeyNavMove::First, _) | (_, None) => nearest_reachable(rows, 0, true),
        (movement, Some(from)) => {
            let mut i = from;
            for _ in 0..count {
                i = key_nav_apply(i, count, movement);
                if reachable(i) {
                    return Some(i);
                }
            }
            None
        }
    }
}

/// The first row from `from` the cursor may stop on, looking `forward` or back, and the other way when there is none that way.
fn nearest_reachable<K>(rows: &[ListRow<K>], from: usize, forward: bool) -> Option<usize> {
    let from = from.min(rows.len().checked_sub(1)?);
    let ahead = |forward: bool| -> Option<usize> {
        match forward {
            true => (from..rows.len()).find(|&i| !rows[i].disabled),
            false => (0..=from).rev().find(|&i| !rows[i].disabled),
        }
    };
    ahead(forward).or_else(|| ahead(!forward))
}

fn build_row<K: RowKey>(
    list: &Rc<List<K>>,
    row: ListRow<K>,
    place: SetPosition,
    content: Option<&RowBuilder<K>>,
    color: &Option<Reactive<Color>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let content = match content {
        Some(build) => vec![build(&row)?],
        None => default_content(&row, list.places.size(), list.places.text_wrap())?,
    };
    let id = row.id.clone();
    let disabled = row.disabled;
    let paint = |hovered: bool| {
        let (list, id, color) = (list.clone(), id.clone(), color.clone());
        move |_r| {
            row_wash(
                ListTokens::current().radius(),
                &color,
                RowState {
                    selected: list.selection.is_selected(&id),
                    hovered: hovered && !disabled,
                },
            )
        }
    };
    let selected = {
        let (list, id) = (list.clone(), id.clone());
        move || list.selection.is_selected(&id)
    };
    let press = {
        let (list, id) = (list.clone(), id.clone());
        move || list.press(&id)
    };
    let reach = {
        let (list, id) = (list.clone(), id.clone());
        move || list.reach(&id)
    };
    let cursor = {
        let (list, id, color) = (list.clone(), id.clone(), color.clone());
        move || list.shows_cursor(&id).then(|| cursor_ring(&color))
    };
    let places = list.places.clone();
    let row_box = move || {
        let size = places.size();
        places.sized(
            LayoutStyle::row()
                .align_items(AlignItems::CENTER)
                .flex_shrink(0.0)
                .padding_horizontal(ListTokens::current().pad_x(size))
                .gap(shared::gap_md(size)),
        )
    };
    let built = StyledContainer::new(row_box(), paint(false), content)?
        .styled_by(row_box)
        .hover_style(paint(true))
        .keyboard_cursor(cursor)
        .disabled(move || disabled)
        .presented(Role::Option, reach)
        .positioned(place)
        .toggled(selected)
        .on_press(press);
    if let Some(focus_id) = built.focus_id() {
        list.built.track(id, focus_id);
    }
    Ok(box_item(built))
}

/// A row's label at the list's `size`, taking the room the row has and broken as `wrap` says, and its detail after it, quiet.
fn default_content<K>(
    row: &ListRow<K>,
    size: ControlSize,
    wrap: TextWrap,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let label = row.label.clone();
    let disabled = row.disabled;
    let text = Text::declaring(
        move || label.to_string(),
        LayoutStyle::new()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_width(0.0),
        move |t| {
            let text = shared::control_text(size, t, 1.0).with_text_wrap(wrap);
            if disabled {
                text.with_color(shared::muted())
            } else {
                text
            }
        },
    )?;
    let mut content: Vec<Box<dyn LayoutItem>> =
        vec![box_item(ClippedItem::new(box_item(text), Clip::both()))];
    if let Some(detail) = row.detail.clone() {
        content.push(box_item(Text::declaring(
            move || detail.to_string(),
            LayoutStyle::new().flex_shrink(0.0),
            move |t| shared::quiet(size, t, shared::CAPTION_RATIO).with_text_wrap(TextWrap::NoWrap),
        )?));
    }
    Ok(content)
}

#[cfg(test)]
#[path = "virtual_list.test.rs"]
mod tests;

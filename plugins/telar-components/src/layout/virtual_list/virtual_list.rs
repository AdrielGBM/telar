//! [`virtual_list`]: a long list of rows to choose from, one or several, walked from the keyboard, with only the rows on screen built.

use std::collections::HashSet;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, AlignItems, Children, Clip, ClippedItem, Color, Handler, Key, KeyNav, KeyNavMove,
    LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle, NamedKey, Props, Reactive, RwSignal,
    StyledContainer, Text, TextWrap, box_item,
    focus::{Role, SetPosition},
    memo,
};

use crate::layout::list::list::ListTokens;
use crate::shared;
use crate::shared::collection::{Collection, CollectionState, Ends, Entry};
use crate::shared::rows::{
    RowKey, RowPlaces, RowState, counted, cursor_ring, row_wash, with_empty_state,
};
use crate::shared::selection::{Gesture, RowSelection, SelectionMode};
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
    let rows = memo(move || Collection::new(Rc::new(items.get())));
    let row_height = ListTokens::current().row_height(size);
    let ring_color = color.clone();

    let mut made: Option<Rc<List<K>>> = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().flex_grow(1.0), |viewport| {
        let list = Rc::new(List {
            state: CollectionState::new(
                move || rows.get(),
                selection,
                |_| true,
                RowPlaces::new(viewport, size, row_height, wrap),
            ),
            on_select,
        });
        made = Some(list.clone());
        let source = {
            let list = list.clone();
            move || counted(&list.state.entries())
        };
        let cursor = {
            let list = list.clone();
            move || list.state.cursor_index()
        };
        let built = list.state.places().clone().list(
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
        .focus_ring(move || ringed.state.own_ring(&ring_color))
        .on_focus(move |now| {
            if now {
                seeding.state.seed_cursor();
            }
        })
        .active_descendant(move || cursor.state.cursor_row())
        .on_focused_key(move |key: &Key| keys.on_key(key));
    let scroll = match list.state.selection().is_multiple() {
        true => scroll.multiselectable(),
        false => scroll,
    };
    list.state.set_focus(scroll.focus_id());
    let scroll = match label {
        Some(label) => box_item(scroll.a11y_label(move || label.get())),
        None => box_item(scroll),
    };
    with_empty_state(
        size,
        scroll,
        move || rows.with(|rows| rows.is_empty()),
        row_height,
        empty_label,
        empty,
    )
}

impl<K: RowKey> Entry for ListRow<K> {
    type Key = K;

    fn key(&self) -> &K {
        &self.id
    }

    fn text(&self) -> &str {
        &self.label
    }

    fn disabled(&self) -> bool {
        self.disabled
    }
}

struct List<K: RowKey> {
    state: CollectionState<ListRow<K>>,
    on_select: Option<Handler<fn(ListRow<K>)>>,
}

impl<K: RowKey> List<K> {
    /// Does what `gesture` asks of the row at `index`, and tells [`on_select`](VirtualListProps::on_select) of a row chosen on its own.
    fn act(&self, rows: &Collection<ListRow<K>>, index: usize, gesture: Gesture) {
        if self.state.choose(rows, index, gesture)
            && gesture == Gesture::Only
            && let Some(on_select) = &self.on_select
        {
            on_select.run(rows[index].clone());
        }
    }

    fn press(&self, id: &K) {
        self.state
            .press(id, |rows, index, gesture| self.act(rows, index, gesture));
    }

    fn on_key(&self, key: &Key) -> bool {
        let rows = self.state.entries();
        if rows.is_empty() {
            return false;
        }
        let at = self.state.at(&rows);
        let modifiers = telar::modifiers();
        let multiple = self.state.selection().is_multiple();
        let target = match key {
            Key::Char('a' | 'A')
                if multiple && modifiers.is_primary(telar::keyboard_convention()) =>
            {
                self.state.choose_all(&rows);
                return true;
            }
            Key::Named(NamedKey::Space) if self.state.is_searching() => {
                self.state.seek(' ', &rows, at);
                return true;
            }
            Key::Named(NamedKey::Space) if multiple => {
                if let Some(i) = at {
                    self.act(&rows, i, Gesture::of_space(modifiers.is_shift));
                }
                return true;
            }
            Key::Named(NamedKey::Enter | NamedKey::Space) => {
                if let Some(i) = at {
                    self.act(&rows, i, Gesture::Only);
                }
                return true;
            }
            Key::Named(NamedKey::PageDown) => self.state.page(&rows, at, true),
            Key::Named(NamedKey::PageUp) => self.state.page(&rows, at, false),
            Key::Char(c) if !c.is_control() && !modifiers.is_ctrl && !modifiers.is_meta => {
                self.state.seek(*c, &rows, at);
                return true;
            }
            key => match KeyNav::default().interpret(key) {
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
}

/// The place of the row at `index` among all `count` rows, which a reader cannot count from the rows that are built.
fn place(index: usize, count: usize) -> SetPosition {
    SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::MIN.saturating_add(index as u32),
        size: NonZeroU32::new(count as u32).expect("a row is one of the rows counted"),
    }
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
        None => default_content(&row, list.state.places().size(), list.state.places().text_wrap())?,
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
                    selected: list.state.selection().is_selected(&id),
                    hovered: hovered && !disabled,
                },
            )
        }
    };
    let selected = {
        let (list, id) = (list.clone(), id.clone());
        move || list.state.selection().is_selected(&id)
    };
    let press = {
        let (list, id) = (list.clone(), id.clone());
        move || list.press(&id)
    };
    let reach = {
        let (list, id) = (list.clone(), id.clone());
        move || list.state.reach(&id)
    };
    let cursor = {
        let (list, id, color) = (list.clone(), id.clone(), color.clone());
        move || list.state.shows_cursor(&id).then(|| cursor_ring(&color))
    };
    let places = list.state.places().clone();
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
        list.state.built().track(id, focus_id);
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

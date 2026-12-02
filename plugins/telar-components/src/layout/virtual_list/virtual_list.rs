//! [`virtual_list`]: a long list of rows to choose from, one or several, walked from the keyboard, with only the rows on screen built.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, AlignItems, Children, Clip, ClippedItem, Container, Handler, Key, KeyNav,
    KeyNavMove, LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle, NamedKey, Props, Reactive,
    StyledContainer, Template, Text, TextWrap, box_item,
    focus::{Role, SetPosition},
    memo,
};

use crate::layout::list::list::ListTokens;
use crate::shared;
use crate::shared::activation::Activation;
use crate::shared::collection::{Collection, CollectionState, Ends, Entry};
use crate::shared::rows::{
    RowKey, RowPlaces, RowState, counted, cursor_ring, row_wash, with_empty_state,
};
use crate::shared::selection::{Gesture, RowSelection, Selection};
use telar::ControlSize;

const OVERSCAN: usize = 4;

/// One row of a [`virtual_list`], as data: the key the selection names it by, the caller's own, what it says, and quiet trailing text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ListRow<K> {
    /// Unique among the list's rows.
    pub id: K,
    /// What the row says, the name a reader hears it by, and what type-ahead matches.
    pub label: Arc<str>,
    /// Quiet trailing text: a count, a size, a date. A reader is told it as the row's description, after its name.
    pub detail: Option<Arc<str>>,
    /// Listed and drawn muted, but passed over by the keyboard and never chosen or activated, and a reader hears it disabled.
    pub disabled: bool,
}

impl<K: RowKey> ListRow<K> {
    /// A row named `id` saying `label`, with no detail, that can be chosen.
    pub fn new(id: K, label: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            label: label.into(),
            detail: None,
            disabled: false,
        }
    }

    /// The row with `detail` as its quiet trailing text.
    pub fn with_detail(mut self, detail: impl Into<Arc<str>>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The row disabled, or not.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A list of any length to choose rows from, read by a screen reader as a list box.
///
/// It fills the height its parent gives it and scrolls within it, building only the rows on screen and the row the keyboard's cursor is on, so ten thousand rows cost what a screenful does and a reader is pointed at the cursor's row wherever the view is scrolled. Every row stands at [`ListTokens::row_height`] of the list's size, which is what lets it place the rows it has not built, unless [`wrap`](Self::wrap) lets rows grow: then each is measured once built, and stands at the row height until then.
///
/// A row draws its label and its detail, or what [`row`](Self::row) builds of it. A reader hears the row by its label, told its detail as a description, whether it is chosen and disabled, and where it sits; what the row draws is not heard.
///
/// The keyboard walks a cursor over the rows — the arrows, Home and End, Page Up and Page Down, and type-ahead on the rows' labels — and Enter, Space or a press chooses the row it is on. A reader hears the row the cursor is on as it moves. Bound to a [`Selection::Many`], the list says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter, or a second press on a row soon after the first, activates it as well, telling [`on_activate`](Self::on_activate).
#[derive(Props)]
pub struct VirtualListProps<K: RowKey> {
    /// The rows, in the order shown.
    #[props(into, default)]
    pub items: Reactive<Vec<ListRow<K>>>,
    /// How large the rows are drawn: their height, padding and text, and the message shown while there are none, as [`ControlSize`] works them out. What [`row`](Self::row) builds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// The rows chosen, by key, and how many can be: one ([`Selection::One`]) or any number ([`Selection::Many`]). `None` (the default) chooses one row at a time, kept by the list itself.
    #[props(some, default)]
    pub selection: Option<Selection<K>>,
    /// Fired with the key of a row acted on: Enter on it, or a second press on it soon after a first, each choosing it alone. A disabled row is never activated.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// What a row draws, built for each row on screen from that row: an icon before the label, a second line under it. Not handed (the default), a row draws its label and its detail. The row itself — its height, its wash and what a reader hears it as — stays the list's.
    #[props(default)]
    pub row: Template<ListRow<K>>,
    /// Whether a row may run onto more lines than one: its label wraps at the row's width instead of being cut off where the row ends, and what [`row`](Self::row) builds is given the height it asks for, the row growing to hold it. Off (the default), every row is one row height tall, and nothing is measured.
    #[props(default)]
    pub wrap: bool,
    /// What a reader calls the list.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// What the list says while it has no rows and [`empty`](Self::empty) builds nothing, and a reader hears as a status. `None` (the default) uses the localized `telar_components.nothing_to_show` message.
    #[props(some, into, default)]
    pub empty_label: Option<Reactive<String>>,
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
        selection,
        on_activate,
        row,
        wrap,
        label,
        empty_label,
        empty,
    } = props;
    let selection = RowSelection::new(selection);
    let rows = memo(move || Collection::new(Rc::new(items.get())));
    let row_height = ListTokens::current().row_height(size);

    let mut made: Option<Rc<List<K>>> = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().flex_grow(1.0), |viewport| {
        let list = Rc::new(List {
            state: CollectionState::new(
                move || rows.get(),
                selection,
                |_| true,
                RowPlaces::new(viewport, size, row_height, wrap),
            ),
            activation: Activation::new(on_activate),
            template: row,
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
            move |index, (item, count)| build_row(&list, item, place(index, count)),
            cursor,
        )?;
        Ok(box_item(built))
    })?;
    let list = made.expect("a scroll area builds its content before it returns");

    let (seeding, keys, cursor, ringed) = (list.clone(), list.clone(), list.clone(), list.clone());
    let scroll = scroll
        .control(Role::ListBox)
        .focus_ring(move || ringed.state.own_ring(&None))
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
    activation: Activation<K>,
    template: Template<ListRow<K>>,
}

impl<K: RowKey> List<K> {
    fn press(&self, id: &K) {
        self.state.press(id, |rows, index, gesture| {
            let alone = self.state.choose(rows, index, gesture) && gesture == Gesture::Only;
            self.activation.press(alone.then_some(&rows[index].id));
        });
    }

    /// What Enter does to the row at `index`: chooses it alone and activates it.
    fn enter(&self, rows: &Collection<ListRow<K>>, index: usize) {
        if self.state.choose(rows, index, Gesture::Only) {
            self.activation.activate(&rows[index].id);
        }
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
            Key::Named(NamedKey::Space) => {
                let gesture = match multiple {
                    true => Gesture::of_space(modifiers.is_shift),
                    false => Gesture::Only,
                };
                if let Some(i) = at {
                    self.state.choose(&rows, i, gesture);
                }
                return true;
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = at {
                    self.enter(&rows, i);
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
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let content = content(list, &row)?;
    let id = row.id.clone();
    let disabled = row.disabled;
    let paint = |hovered: bool| {
        let (list, id) = (list.clone(), id.clone());
        move |_r| {
            row_wash(
                ListTokens::current().radius(),
                &None,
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
    let double_press = {
        let (list, id) = (list.clone(), id.clone());
        move || list.activation.double_press(&id)
    };
    let reach = {
        let (list, id) = (list.clone(), id.clone());
        move || list.state.reach(&id)
    };
    let cursor = {
        let (list, id) = (list.clone(), id.clone());
        move || list.state.shows_cursor(&id).then(|| cursor_ring(&None))
    };
    let places = list.state.places().clone();
    let row_box = move || {
        let size = places.size();
        places.sized(
            LayoutStyle::row()
                .align_items(AlignItems::CENTER)
                .flex_shrink(0.0)
                .padding_horizontal(ListTokens::current().pad_x(size)),
        )
    };
    let (label, detail) = (row.label.clone(), row.detail.clone());
    let built = StyledContainer::new(row_box(), paint(false), vec![content])?
        .styled_by(row_box)
        .hover_style(paint(true))
        .keyboard_cursor(cursor)
        .disabled(move || disabled)
        .presented(Role::Option, reach)
        .a11y_label(move || label.clone())
        .described(move || detail.as_deref().map(str::to_string))
        .positioned(place)
        .toggled(selected)
        .on_press(press)
        .on_double_press(double_press);
    if let Some(focus_id) = built.focus_id() {
        list.state.built().track(id, focus_id);
    }
    Ok(box_item(built))
}

/// What a row draws: what the list's template builds of `row`, or its label and detail. A reader hears the row by its label and detail, so none of it is heard.
fn content<K: RowKey>(
    list: &List<K>,
    row: &ListRow<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = list.state.places().size();
    let drawn = match list.template.is_handed() {
        true => list.template.build(row.clone())?,
        false => label_and_detail(row, size, list.state.places().text_wrap())?,
    };
    let content = Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .gap(shared::gap_md(size))
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_width(0.0),
        drawn,
    )?
    .a11y_hidden();
    Ok(box_item(content))
}

/// A row's label at the list's `size`, taking the room the row has and broken as `wrap` says, muted while the row is disabled, and its detail after it, quiet.
fn label_and_detail<K>(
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
    let mut drawn: Vec<Box<dyn LayoutItem>> =
        vec![box_item(ClippedItem::new(box_item(text), Clip::both()))];
    if let Some(detail) = row.detail.clone() {
        drawn.push(box_item(Text::declaring(
            move || detail.to_string(),
            LayoutStyle::new().flex_shrink(0.0),
            move |t| shared::quiet(size, t, shared::CAPTION_RATIO).with_text_wrap(TextWrap::NoWrap),
        )?));
    }
    Ok(drawn)
}

#[cfg(test)]
#[path = "virtual_list.test.rs"]
mod tests;

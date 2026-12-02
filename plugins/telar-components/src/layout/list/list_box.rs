//! [`list`]: rows to choose one or several from, declared in its markup rather than built, walked from the keyboard, with only the rows on screen built.

use std::num::NonZeroU32;
use std::rc::Rc;

use telar::{
    Accessible, AlignItems, Children, Clip, ClippedItem, Container, ControlSize, Handler,
    JustifyContent, Key, KeyNav, KeyNavMove, LayoutError, LayoutItem, LayoutScrollArea,
    LayoutStyle, Memo, NamedKey, Props, Reactive, StyledContainer, Text, TextWrap, box_item,
    focus::{Role, SetPosition},
    memo, untrack,
};

use crate::layout::list::list::{ItemProps, ListTokens, toned};
use crate::shared;
use crate::shared::collection::{CollectionState, Ends, Mode};
use crate::shared::declared_rows::{Row, RowCollection, RowKind, Rows};
use crate::shared::rows::{RowKey, RowPlaces, RowState, cursor_ring, row_wash, with_empty_state};
use crate::shared::selection::{Gesture, RowSelection, Selection};

const OVERSCAN: usize = 4;

/// Rows to choose one or several from, of any number, read by a screen reader as a list box.
///
/// Its rows are what its markup declares: [`item`](crate::item)s, each named by its `key:` or by the `key` of the loop it is written in, and [`separator`](crate::separator)s between them. Declaring a row builds nothing: the list lists every row from what its props say, and builds only the rows on screen and the row the keyboard's cursor is on, so two thousand rows cost what a screenful does.
///
/// It fills the height its parent gives it and scrolls within it. A row stands at [`ListTokens::row_height`] of the list's size, unless [`wrap`](Self::wrap) lets it grow, and a rule stands as tall as it draws; each is measured once built and stands at the row height until then. A rule shows only between rows, never before the first or after the last, and once where several meet.
///
/// A row draws what sits in its item's `leading`, its `label`, its `hint` and what sits in its `trailing`, at the list's size, muted while it is disabled and in its `tone` where it has one; every row keeps the `leading` column once one row has something there, so the labels line up. A reader hears the row by its label, told its hint as a description, whether it is chosen and disabled, and where it sits among all the rows; what the row draws is not heard. What makes an item a toggle or a command in a menu, its `selected`, `on_press` and `shortcut`, means nothing in a list.
///
/// The keyboard walks a cursor over the rows, passing over rules and disabled rows: the arrows, going round at either end, Home and End, Page Up and Page Down, and type-ahead on the rows' labels. Enter, Space or a press chooses the row it is on. Bound to a [`Selection::Many`], the list says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter, or a second press on a row soon after the first, activates it as well, telling [`on_activate`](Self::on_activate).
#[derive(Props)]
pub struct ListProps<K: RowKey> {
    /// The rows, in the order shown: [`item`](crate::item)s keyed by a `K`, and [`separator`](crate::separator)s.
    #[props(default)]
    pub children: Rows<K>,
    /// The rows chosen, by key, and how many can be: one ([`Selection::One`]) or any number ([`Selection::Many`]). `None` (the default) chooses one row at a time, kept by the list itself.
    #[props(some, default)]
    pub selection: Option<Selection<K>>,
    /// Fired with the key of a row acted on: Enter on it, or a second press on it soon after a first, each choosing it alone. A disabled row is never activated.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// How large the rows are drawn: their height, padding and text, and the message shown while there are none, as [`ControlSize`] works them out. What a row's `leading` and `trailing` hold is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Whether a row may run onto more lines than one: its label wraps at the row's width instead of being cut off where the row ends, the row growing to hold it. Off (the default), every row is one row height tall.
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

/// Rows of any number to choose one or several from, declared in markup, with only the rows on screen built.
///
/// Its rows are refused where they break what a list holds, as the markup's author is told: an `item` given no key and written in no loop with a `key`, two rows sharing a key, and a `submenu`.
pub fn list<K: RowKey>(props: ListProps<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ListProps {
        children,
        selection,
        on_activate,
        size,
        wrap,
        label,
        empty_label,
        empty,
    } = props;
    let declared = children.declared(Mode::Choosing);
    untrack(|| declared.get())?;
    let rows = move || {
        declared
            .get()
            .unwrap_or_else(|refused| panic!("{}", LayoutError::from(refused)))
    };
    let led = memo(move || {
        rows()
            .iter()
            .any(|row| row.item().is_some_and(|item| item.leading.is_handed()))
    });
    let selection = RowSelection::new(selection);
    let row_height = ListTokens::current().row_height(size);

    let mut made: Option<Rc<List<K>>> = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().flex_grow(1.0), |viewport| {
        let list = Rc::new(List {
            state: CollectionState::new(
                rows,
                selection,
                |_| true,
                RowPlaces::measured(viewport, size, row_height, wrap),
                on_activate,
            ),
            led,
        });
        made = Some(list.clone());
        let source = {
            let list = list.clone();
            move || list.state.entries().to_vec()
        };
        let cursor = {
            let list = list.clone();
            move || list.state.cursor_index()
        };
        // Keyed by the declaration as well as the id, so a row whose markup now says something else is built again from what it says.
        let declaration = |row: &Rc<Row<K>>| (row.id.clone(), Rc::as_ptr(row) as usize);
        let built = list.state.places().clone().list(
            OVERSCAN,
            source,
            declaration,
            move |index, row| build_row(&list, &row, index),
            cursor,
        )?;
        Ok(box_item(built))
    })?;
    let list = made.expect("a scroll area builds its content before it returns");

    let (seeding, keys, cursor, ringed) = (list.clone(), list.clone(), list.clone(), list.clone());
    let scroll = scroll
        .control(Role::ListBox)
        .reserve_bar()
        .focus_ring(move || ringed.state.own_ring(&None))
        .on_focus(move |now| {
            if now {
                seeding.state.seed_cursor();
            }
        })
        .active_descendant(move || cursor.state.cursor_control())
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
        move || !rows().iter().any(|row| row.kind.is_stop()),
        row_height,
        empty_label,
        empty,
    )
}

struct List<K: RowKey> {
    state: CollectionState<Rc<Row<K>>>,
    /// Whether any row has something in its `leading`, so every row keeps that column.
    led: Memo<bool>,
}

impl<K: RowKey> List<K> {
    fn on_key(&self, key: &Key) -> bool {
        let rows = self.state.entries();
        if rows.is_empty() {
            return false;
        }
        let at = self.state.at(&rows);
        let modifiers = telar::modifiers();
        let multiple = self.state.selection().is_multiple();
        let choose =
            |rows: &RowCollection<K>, index, gesture| self.state.choose(rows, index, gesture);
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
                    self.state.enter(&rows, i, choose);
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

/// The row at `index`: an option for an item, and for a rule the rule its markup builds, shown only where it divides rows and never heard, since a list box holds nothing but its options.
fn build_row<K: RowKey>(
    list: &Rc<List<K>>,
    row: &Rc<Row<K>>,
    index: usize,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let rows = list.state.entries();
    match row.kind {
        RowKind::Item | RowKind::Branch => option(list, row, place(&rows, index)),
        RowKind::Rule | RowKind::Heading => {
            let shown = row.kind != RowKind::Rule || rows.is_rule_shown(index);
            let rule = Container::new(LayoutStyle::column().shown(shown), vec![row.build()?])?;
            Ok(box_item(rule.a11y_hidden()))
        }
    }
}

/// The place of the row at `index` among the rows a reader counts with it, which it cannot count from the rows that are built.
fn place<K: RowKey>(rows: &RowCollection<K>, index: usize) -> SetPosition {
    let (position, size) = rows
        .set_position(index)
        .expect("an option is a row the cursor stops on");
    let count = |n: usize| NonZeroU32::new(n as u32).expect("a place is counted from one");
    SetPosition {
        level: NonZeroU32::MIN,
        position: count(position),
        size: count(size),
    }
}

fn option<K: RowKey>(
    list: &Rc<List<K>>,
    row: &Row<K>,
    place: SetPosition,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let item = row.item().ok_or_else(|| {
        LayoutError::Engine(format!(
            "the row \"{}\" of a list declares nothing a list draws a row from: write it as an `item`",
            row.text
        ))
    })?;
    let id = row.id.clone();
    let tone = toned(item.tone.clone());
    let (label, hint, disabled) = (item.label.clone(), item.hint.clone(), item.disabled.clone());
    let content = content(list, item, tone.clone())?;
    let paint = |hovered: bool| {
        let (list, id, tone, disabled) = (list.clone(), id.clone(), tone.clone(), disabled.clone());
        move |_r| {
            row_wash(
                ListTokens::current().radius(),
                &tone,
                RowState {
                    selected: list.state.selection().is_selected(&id),
                    hovered: hovered && !disabled.get(),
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
        move || {
            list.state.press(&id, |rows, index, gesture| {
                list.state.choose(rows, index, gesture)
            })
        }
    };
    let double_press = {
        let (list, id) = (list.clone(), id.clone());
        move || list.state.double_press(&id)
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
    let built = StyledContainer::new(row_box(), paint(false), vec![content])?
        .styled_by(row_box)
        .hover_style(paint(true))
        .keyboard_cursor(cursor)
        .disabled(move || disabled.get())
        .presented(Role::Option, reach)
        .a11y_label(move || label.get())
        .described(move || hint.as_ref().map(Reactive::get))
        .positioned(place)
        .toggled(selected)
        .on_press(press)
        .on_double_press(double_press);
    if let Some(focus_id) = built.focus_id() {
        list.state.built().track(id, focus_id);
    }
    Ok(box_item(built))
}

/// What an option draws of its `item`, at the list's size, in the color `tone` names where it names one: its leading column, its label taking the room the row has and broken as the list wraps, muted while it is disabled, its hint after it, quiet, and its trailing. A reader hears the option by its label and hint, so none of it is heard.
fn content<K: RowKey>(
    list: &List<K>,
    item: ItemProps,
    tone: Option<Reactive<telar::Color>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ItemProps {
        label,
        disabled,
        leading,
        trailing,
        hint,
        ..
    } = item;
    let size = list.state.places().size();
    let wrap = list.state.places().text_wrap();
    let led = list.led;
    let column = move || {
        LayoutStyle::row()
            .min_width(shared::icon_size(size))
            .shown(led.get())
            .flex_shrink(0.0)
            .align_items(AlignItems::CENTER)
            .justify_content(JustifyContent::CENTER)
    };
    let leading = Container::new(column(), leading.build()?)?.styled_by(column);
    let text = Text::declaring(
        move || label.get(),
        LayoutStyle::new()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_width(0.0),
        move |t| {
            let text = shared::control_text(size, t, 1.0).with_text_wrap(wrap);
            match (disabled.get(), &tone) {
                (true, _) => text.with_color(shared::muted()),
                (false, Some(tone)) => text.with_color(tone.get()),
                (false, None) => text,
            }
        },
    )?;
    let mut drawn: Vec<Box<dyn LayoutItem>> = vec![
        box_item(leading),
        box_item(ClippedItem::new(box_item(text), Clip::both())),
    ];
    if let Some(hint) = hint {
        drawn.push(box_item(Text::declaring(
            move || hint.get(),
            LayoutStyle::new().flex_shrink(0.0),
            move |t| shared::quiet(size, t, shared::CAPTION_RATIO).with_text_wrap(TextWrap::NoWrap),
        )?));
    }
    drawn.extend(trailing.build()?);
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

#[cfg(test)]
#[path = "list_box.test.rs"]
mod tests;

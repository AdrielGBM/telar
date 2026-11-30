//! What a [`command_palette`](crate::command_palette) holds on its card: the search field, and under it the commands that match what was typed, best first and listed under their groups.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Accessible, AlignItems, Clip, ClippedItem, Color, Container, ControlSize, Declared, Handler,
    JustifyContent, Key, LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle, Memo,
    ModifiersState, NamedKey, NodeId, Props, Reactive, ReactiveList, RwSignal, SizeDimension, Span,
    StyledContainer, Text, TextWrap, box_item, children, effect,
    focus::{FocusId, Role},
    memo, place_item, signal,
};

use crate::controls::text_input::text_input::{TextInputProps, text_input};
use crate::layout::list::list::{ListTokens, row_paint, tinted};
use crate::overlays::command_palette::command_palette::Command;
use crate::overlays::command_palette::fuzzy::fuzzy_match;
use crate::shared;
use crate::shared::rows::{BuiltRows, RowPlaces, cursor_ring};
use crate::strings;
use crate::{KbdProps, kbd};

/// How many rows show before the list scrolls.
pub(crate) const VISIBLE_ROWS: usize = 8;
const OVERSCAN: usize = 4;
/// What a match against a keyword or the group's name gives up to one against the command's own name.
const INDIRECT_PENALTY: i32 = 6;

/// What [`palette_body`] is built from.
#[derive(Props)]
pub(crate) struct PaletteBodyProps {
    /// What it can run, ranked against `query`.
    #[props(into)]
    pub commands: Reactive<Vec<Command>>,
    /// The search text, cleared as the body is taken out, so the next opening starts on the whole list.
    pub query: RwSignal<String>,
    /// The field's hint. `None` (the default) uses the localized `telar_components.search_commands` message.
    #[props(some, into, default)]
    pub placeholder: Option<Reactive<String>>,
    /// What shows when nothing matches. `None` (the default) uses the localized `telar_components.no_results` message.
    #[props(some, into, default)]
    pub empty_label: Option<Reactive<String>>,
    /// Closes the palette: what Escape runs, and what running a command runs before `on_run`.
    #[props(default = Handler::from(|| {}))]
    pub on_close: Handler,
    /// Fired with the command a press or Enter ran, after `on_close`.
    #[props(some, default)]
    pub on_run: Option<Handler<fn(Command)>>,
    /// How large the field, the rows, the headings and the key caps are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// The color the matched characters are drawn in and the cursor's wash is tinted with. `None` (the default) is the theme accent and the theme's wash.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
}

/// One line of the list: a group's heading, or a command with the ranges of its name the query matched.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Entry {
    Heading(Arc<str>),
    Item {
        command: Command,
        marks: Vec<Range<usize>>,
    },
}

impl Entry {
    fn reachable_id(&self) -> Option<&Arc<str>> {
        match self {
            Entry::Item { command, .. } if !command.disabled => Some(&command.id),
            _ => None,
        }
    }
}

/// The ranked list. Equal only to itself, so the memo notifies on every re-rank rather than comparing whole lists.
#[derive(Clone)]
struct Results(Rc<Vec<Rc<Entry>>>);

impl PartialEq for Results {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What `query` makes of `commands`: with nothing typed, every command in the order given under its group; otherwise only the ones that match, best first, each group led by its best match.
fn rank(commands: &[Command], query: &str) -> Vec<Entry> {
    let blank = query.trim().is_empty();
    let mut buckets: Vec<Bucket> = Vec::new();
    for (order, command) in commands.iter().enumerate() {
        let Some((score, marks)) = score(command, query) else {
            continue;
        };
        let ranked = Ranked {
            score,
            order,
            entry: Entry::Item {
                command: command.clone(),
                marks,
            },
        };
        match buckets
            .iter_mut()
            .find(|bucket| bucket.group == command.group)
        {
            Some(bucket) => bucket.items.push(ranked),
            None => buckets.push(Bucket {
                group: command.group.clone(),
                items: vec![ranked],
            }),
        }
    }
    if !blank {
        for bucket in &mut buckets {
            bucket.items.sort_by_key(Ranked::rank);
        }
        buckets.sort_by_key(|bucket| bucket.items[0].rank());
    }
    let mut entries = Vec::new();
    for Bucket { group, items } in buckets {
        if let Some(group) = group {
            entries.push(Entry::Heading(group));
        }
        entries.extend(items.into_iter().map(|ranked| ranked.entry));
    }
    entries
}

/// The commands of one group, as they are ranked.
struct Bucket {
    group: Option<Arc<str>>,
    items: Vec<Ranked>,
}

struct Ranked {
    score: i32,
    order: usize,
    entry: Entry,
}

impl Ranked {
    /// Best score first, then the order the commands were given in.
    fn rank(&self) -> (std::cmp::Reverse<i32>, usize) {
        (std::cmp::Reverse(self.score), self.order)
    }
}

/// How well `query` finds `command`, and what of its name to mark. Its name counts in full; a keyword, or its group's name before its own, counts for a little less and marks nothing it did not match in the name.
fn score(command: &Command, query: &str) -> Option<(i32, Vec<Range<usize>>)> {
    let direct = fuzzy_match(query, &command.label);
    let indirect = command
        .keywords
        .iter()
        .filter_map(|keyword| fuzzy_match(query, keyword))
        .chain(
            command
                .group
                .as_ref()
                .and_then(|group| fuzzy_match(query, &format!("{group} {}", command.label))),
        )
        .map(|found| found.score - INDIRECT_PENALTY)
        .max();
    let best = match (&direct, indirect) {
        (Some(found), Some(other)) => found.score.max(other),
        (Some(found), None) => found.score,
        (None, Some(other)) => other,
        (None, None) => return None,
    };
    Some((best, direct.map(|found| found.ranges).unwrap_or_default()))
}

struct Palette {
    results: Memo<Results>,
    /// The command the keyboard is on, by id. `None`, or an id no longer listed, means the first one it can stop on.
    cursor: RwSignal<Option<Arc<str>>>,
    /// Where the rows of the list stand while it is built: every row, a heading's too, at one height, since nothing in a row runs onto a second line.
    places: RefCell<Option<RowPlaces>>,
    /// The list while it is built, which the field names as the one it controls.
    list: RwSignal<Option<FocusId>>,
    built: BuiltRows<Arc<str>>,
    run: Handler<fn(Command)>,
    color: Option<Reactive<Color>>,
    /// The body, field and list: while the keyboard shows focus anywhere in it, the cursor's row wears the keyboard's ring.
    within: Cell<Option<NodeId>>,
}

impl Palette {
    fn entries(&self) -> Rc<Vec<Rc<Entry>>> {
        self.results.with(|results| results.0.clone())
    }

    fn cursor_index(&self, entries: &[Rc<Entry>]) -> Option<usize> {
        let wanted = self.cursor.get();
        wanted
            .and_then(|id| {
                entries
                    .iter()
                    .position(|entry| entry.reachable_id() == Some(&id))
            })
            .or_else(|| {
                entries
                    .iter()
                    .position(|entry| entry.reachable_id().is_some())
            })
    }

    /// The ring the row of `id` wears: the keyboard's, while the cursor rests on it and the keyboard shows focus in the palette, in the field or on the list.
    fn cursor_ring(&self, id: &str) -> Option<telar::FocusRing> {
        let shows_focus = self
            .within
            .get()
            .is_some_and(telar::focus::shows_focus_within);
        (shows_focus && self.is_cursor(id)).then(|| cursor_ring(&self.color))
    }

    fn is_cursor(&self, id: &str) -> bool {
        let entries = self.entries();
        self.cursor_index(&entries)
            .and_then(|i| entries[i].reachable_id().cloned())
            .is_some_and(|at| &*at == id)
    }

    fn cursor_row(&self) -> Option<FocusId> {
        let entries = self.entries();
        let id = entries[self.cursor_index(&entries)?]
            .reachable_id()?
            .clone();
        self.built.get(&id)
    }

    /// Moves the cursor `delta` reachable rows, wrapping at the ends, and scrolls it into view.
    fn step(&self, delta: i64) {
        let entries = self.entries();
        let n = entries.len() as i64;
        if n == 0 {
            return;
        }
        let start = self.cursor_index(&entries).map_or(-1, |i| i as i64);
        let found = (1..=n).find_map(|k| {
            let i = (start + delta.signum() * k).rem_euclid(n) as usize;
            entries[i].reachable_id().map(|id| (i, id.clone()))
        });
        if let Some((i, id)) = found {
            self.cursor.set(Some(id));
            self.reveal(i);
        }
    }

    /// Puts the cursor on the command `id` and scrolls it into view, as a reader moving to its row asks; the keyboard stays in the field.
    fn reach(&self, id: &Arc<str>) {
        let entries = self.entries();
        if let Some(i) = entries
            .iter()
            .position(|entry| entry.reachable_id() == Some(id))
        {
            self.cursor.set(Some(id.clone()));
            self.reveal(i);
        }
    }

    fn reveal(&self, index: usize) {
        if let Some(places) = self.places.borrow().as_ref() {
            places.reveal(index);
        }
    }

    fn run_cursor(&self) {
        let entries = self.entries();
        if let Some(i) = self.cursor_index(&entries)
            && let Entry::Item { command, .. } = &*entries[i]
        {
            self.run.run(command.clone());
        }
    }

    fn on_key(&self, key: &Key, modifiers: ModifiersState, close: &Handler) -> bool {
        let Key::Named(named) = key else {
            return false;
        };
        let plain = !modifiers.is_ctrl && !modifiers.is_meta && !modifiers.is_alt;
        match named {
            NamedKey::ArrowDown if plain => self.step(1),
            NamedKey::ArrowUp if plain => self.step(-1),
            NamedKey::Enter => self.run_cursor(),
            NamedKey::Escape => close.run(),
            _ => return false,
        }
        true
    }
}

/// The search field over the ranked list, the keyboard staying in the field: the arrows walk the list, Enter runs the command the cursor is on, Escape closes the palette. A reader hears the row the cursor is on as it moves, because the field points at it. While nothing matches there is no list, only a status saying so where the rows would start.
pub(crate) fn palette_body(props: PaletteBodyProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let PaletteBodyProps {
        commands,
        query,
        placeholder,
        empty_label,
        on_close,
        on_run,
        size,
        color,
    } = props;
    let results = memo(move || {
        let commands = commands.get();
        let ranked = query.with(|query| rank(&commands, query));
        Results(Rc::new(ranked.into_iter().map(Rc::new).collect()))
    });
    let run = {
        let on_close = on_close.clone();
        Handler::from(move |command: Command| {
            if command.disabled {
                return;
            }
            on_close.run();
            if let Some(on_run) = &on_run {
                on_run.run(command);
            }
        })
    };
    let palette = Rc::new(Palette {
        results,
        cursor: signal(None),
        places: RefCell::new(None),
        list: signal(None),
        built: BuiltRows::new(),
        run,
        color,
        within: Cell::new(None),
    });

    {
        let palette = palette.clone();
        let first = Cell::new(true);
        effect(move || {
            palette.results.with(|_| ());
            if first.replace(false) {
                return;
            }
            palette.cursor.set(None);
            if let Some(places) = palette.places.borrow().as_ref() {
                let viewport = places.viewport();
                let (x, _) = viewport.peek_offset();
                viewport.scroll_to(x, 0.0);
            }
        });
    }
    telar::on_cleanup(move || query.set(String::new()));

    let keys = {
        let (palette, on_close) = (palette.clone(), on_close.clone());
        Rc::new(move |key: &Key, modifiers: ModifiersState| {
            palette.on_key(key, modifiers, &on_close)
        })
    };
    let pointed = {
        let palette = palette.clone();
        Rc::new(move || palette.cursor_row())
    };
    let list = palette.list;
    let field = text_input(
        TextInputProps::props()
            .value(query)
            .placeholder(Reactive::of(move || match &placeholder {
                Some(placeholder) => placeholder.get(),
                None => strings::text(strings::SEARCH_COMMANDS),
            }))
            .size(size)
            .on_key(keys)
            .active_descendant(pointed)
            .controls(Rc::new(move || list.get()))
            .build(),
    )?;
    place_item(field.layout_node(), |style| {
        style.width(SizeDimension::Percent(1.0))
    });

    let label = empty_label.unwrap_or_else(|| Reactive::of(|| strings::text(strings::NO_RESULTS)));
    let shown = {
        let palette = palette.clone();
        ReactiveList::with_style(
            LayoutStyle::column().min_height(0.0).flex_shrink(1.0),
            move || vec![results.with(|results| results.0.is_empty())],
            |empty: &bool| *empty,
            move |empty| match empty {
                true => no_results(size, label.clone()),
                false => results_list(&palette, on_close.clone(), size),
            },
        )?
    };

    let body = Container::new(
        LayoutStyle::column()
            .gap(shared::gap_md(size))
            .min_height(0.0)
            .flex_shrink(1.0),
        vec![field, box_item(shown)],
    )?;
    palette.within.set(Some(body.layout_node()));
    Ok(box_item(body))
}

/// The list of what matches, built while anything does, which records itself on `palette` until it is taken out.
fn results_list(
    palette: &Rc<Palette>,
    on_close: Handler,
    size: ControlSize,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let row_height = ListTokens::current().row_height(size);
    // Short of the room as well as of eight rows: the card shrinks to the window it is in, and this is what gives.
    let scroll = LayoutScrollArea::new_with(
        LayoutStyle::new()
            .max_height(VISIBLE_ROWS as f32 * row_height)
            .flex_shrink(1.0),
        |viewport| {
            let places = RowPlaces::fixed(viewport, size, row_height);
            palette.places.replace(Some(places.clone()));
            let source = {
                let palette = palette.clone();
                move || palette.entries().as_ref().clone()
            };
            let (palette, placed) = (palette.clone(), places.clone());
            let rows = places.list(
                OVERSCAN,
                source,
                |entry: &Rc<Entry>| (**entry).clone(),
                move |_, entry| build_entry(&palette, &placed, &entry),
            )?;
            Ok(box_item(rows))
        },
    )?;
    let (keys, cursor) = (palette.clone(), palette.clone());
    let scroll = scroll
        .control(Role::ListBox)
        .focus_ring(|| None)
        .on_focused_key(move |key: &Key| keys.on_key(key, telar::modifiers(), &on_close))
        .active_descendant(move || cursor.cursor_row())
        .a11y_label(|| strings::text(strings::COMMANDS));
    let id = scroll.focus_id();
    palette.list.set(id);
    let palette = palette.clone();
    telar::on_cleanup(move || {
        if palette.list.peek() == id {
            palette.list.set(None);
            palette.places.replace(None);
        }
    });
    Ok(box_item(scroll))
}

/// The status said in place of the list while nothing matches, its words where a row's would start.
fn no_results(
    size: ControlSize,
    label: Reactive<String>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = Text::declaring(
        move || label.get(),
        LayoutStyle::new(),
        move |t| shared::quiet(size, t, 1.0),
    )?;
    let status = Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .height(ListTokens::current().row_height(size))
            .padding_horizontal(ListTokens::current().pad_x(size)),
        children![text],
    )?
    .role(Role::Status);
    Ok(box_item(status))
}

fn build_entry(
    palette: &Rc<Palette>,
    places: &RowPlaces,
    entry: &Entry,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    match entry {
        Entry::Heading(group) => heading(group.clone(), places),
        Entry::Item { command, marks } => build_row(palette, places, command, marks),
    }
}

fn heading(group: Arc<str>, places: &RowPlaces) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let heading = crate::layout::list::list::heading(
        places.size(),
        Reactive::of(move || group.to_string()),
        &None,
    )?;
    let slot = Container::new(
        places.sized(
            LayoutStyle::column()
                .flex_shrink(0.0)
                .justify_content(JustifyContent::END),
        ),
        vec![box_item(heading)],
    )?;
    Ok(box_item(slot))
}

fn build_row(
    palette: &Rc<Palette>,
    places: &RowPlaces,
    command: &Command,
    marks: &[Range<usize>],
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = places.size();
    let label = command.label.clone();
    let spans = {
        let marks: Vec<Range<usize>> = marks.to_vec();
        let color = palette.color.clone();
        move || {
            let accent = shared::resolve(&color, shared::accent);
            marks
                .iter()
                .map(|mark| {
                    Span::new(
                        mark.start as u32..mark.end as u32,
                        Declared::default()
                            .with_color(accent)
                            .with_font_weight(shared::strong_weight()),
                    )
                })
                .collect()
        }
    };
    let text = Text::spanned_declaring(
        move || label.to_string(),
        spans,
        LayoutStyle::new()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_width(0.0),
        move |t| shared::control_text(size, t, 1.0).with_text_wrap(TextWrap::NoWrap),
    )?;
    let mut content: Vec<Box<dyn LayoutItem>> =
        children![ClippedItem::new(box_item(text), Clip::both())];
    if let Some(chord) = command.shortcut.clone() {
        content.push(kbd(KbdProps::props().chord(chord).size(size).build())?);
    }

    let chord = command.shortcut.clone();
    let name = match &command.shortcut {
        Some(chord) => format!(
            "{}, {}",
            command.label,
            chord.text(telar::keyboard_convention())
        ),
        None => command.label.to_string(),
    };
    let id = command.id.clone();
    // The cursor is the option a reader hears as selected, so it wears the selection's wash; the pointer moves the cursor, so a hovered row wears it too.
    let paint = |hovered: bool| {
        let (palette, id) = (palette.clone(), id.clone());
        move |_r| {
            let lit = hovered || palette.is_cursor(&id);
            row_paint(lit.then(|| tinted(&palette.color, shared::held_wash())))
        }
    };
    let disabled = command.disabled;
    let press = {
        let (palette, command) = (palette.clone(), command.clone());
        move || palette.run.run(command.clone())
    };
    let reach = {
        let (palette, id) = (palette.clone(), id.clone());
        move || palette.reach(&id)
    };
    let hover = {
        let (palette, id) = (palette.clone(), id.clone());
        move |inside: bool| {
            if inside && !disabled {
                palette.cursor.set(Some(id.clone()));
            }
        }
    };
    let places = places.clone();
    let row_box = move || {
        places.sized(
            LayoutStyle::row()
                .align_items(AlignItems::CENTER)
                .justify_content(JustifyContent::SPACE_BETWEEN)
                .flex_shrink(0.0)
                .padding_horizontal(ListTokens::current().pad_x(size))
                .gap(shared::gap_md(size)),
        )
    };
    let selected = {
        let (palette, id) = (palette.clone(), id.clone());
        move || palette.is_cursor(&id)
    };
    let cursor = {
        let (palette, id) = (palette.clone(), id.clone());
        move || palette.cursor_ring(&id)
    };
    // Selected while the cursor is on it, as the list autocomplete pattern has it: nothing is chosen until it is run, and the cursor is what Enter runs.
    let row = StyledContainer::new(row_box(), paint(false), content)?
        .styled_by(row_box)
        .hover_style(paint(true))
        .keyboard_cursor(cursor)
        .disabled(move || disabled)
        .presented(Role::Option, reach)
        .toggled(selected)
        .a11y_label(move || name.clone())
        .keyboard_shortcut(move || chord.clone())
        .on_hover(hover)
        .on_press(press);
    if let Some(focus_id) = row.focus_id() {
        palette.built.track(id, focus_id);
    }
    Ok(box_item(row))
}

#[cfg(test)]
#[path = "palette_body.test.rs"]
mod tests;

//! [`list`]: rows to choose one or several from, declared in its markup rather than built, walked from the keyboard, with only the rows on screen built; and the [`Options`] it shows them as, which a select's list shows its choices as too.

use std::cell::Cell;
use std::num::NonZeroU32;
use std::ops::Range;
use std::rc::Rc;

use telar::{
    Accessible, AlignItems, Clip, ClippedItem, Color, ConsumedKeys, Container, ControlSize,
    Declared, Direction, FocusRing, Handler, Key, KeyNav, KeyNavMove, LayoutError, LayoutItem,
    LayoutScrollArea, LayoutStyle, LinkTarget, Memo, NamedKey, Press, Props, Reactive, ReadSignal,
    Rect, RectStyle, Region, RowGroup, RwSignal, Sought, Span, StyledContainer, Template, Text,
    Tone, VirtualList, box_item,
    focus::{self, AccessAction, ReachedBy, Role, SetPosition},
    memo, signal, untrack, use_direction_at,
};

use crate::EmptyContent;
use crate::collections::list::list::{ItemProps, ListTokens, lead_of, row_tone, tint};
use crate::collections::list::list_heading::{ListHeadingProps, list_heading};
use crate::collections::rows_handle::RowsHandle;
use crate::shared::collection::{CollectionState, Ends, KeyboardOn, Mode, RowCell, RowPart};
use crate::shared::declared_rows::{
    BuiltUnder, Row, RowCollection, RowId, RowKind, Rows, ShownRow,
};
use crate::shared::hover::PointerTrail;
use crate::shared::row_cells::{ActionColumns, CellRows, action_cells, corner_keys};
use crate::shared::row_detail::{RowDetailProps, row_detail};
use crate::shared::row_leading::{RowLeadingProps, row_leading};
use crate::shared::rows::{
    Line, Overscan, RowKey, RowPlaces, RowState, cursor_ring, row_wash, with_empty_state,
};
use crate::shared::selection::{Gesture, RowSelection, Selection, every_key};
use crate::shared::trigger::TriggerMember;
use crate::shared::{self, Mark};
use crate::strings;

const OVERSCAN: usize = 4;

/// Rows to choose one or several from, of any number, read by a screen reader as a list box, as a group of buttons in a `trigger` slot, or as a grid once a row holds an action or is a link.
///
/// Its rows are what its markup declares: [`item`](crate::item)s, each named by its `key:` or by the `key` of the loop it is written in, [`group`](crate::group)s of them under a heading, and [`separator`](crate::separator)s between them. Declaring a row builds nothing: the list lists every row from what its props say, and builds only the rows on screen and the row the keyboard's cursor is on, so two thousand rows cost what a screenful does.
///
/// It fills the height its parent gives it and scrolls within it. A row stands at [`ListTokens::row_height`] of the list's size, unless [`wrap`](Self::wrap) lets it grow, and a heading and a rule stand as tall as they draw; each is measured once built and stands at the row height until then. A rule shows only between rows, never before the first or after the last, and once where several meet.
///
/// A row draws what sits in its item's `leading`, its `label`, its `detail` and what sits in its `trailing`, at the list's size, muted while it is disabled and in its `tone` where that is not `ink`; every row keeps the `leading` column once one row has something there, so the labels line up, and a group's heading lines up with them. A reader hears the row by its label, described by its detail, told whether it is chosen and disabled, and where it sits among the rows of its group, inside a group named by the group's heading; what the row draws is not heard. What makes an item a toggle or a command in a menu, its `selected`, `on_press` and `shortcut`, means nothing in a list.
///
/// An option of a list box can hold nothing a reader presses, so a list with a row that does is a grid, each row a row of a cell named by its item's label. An item with a `to` holds a link in that cell: a reader hears it as one, named an external link with an arrow drawn after it where it leaves the application, and the chosen one as the current link, and a press or Enter chooses the row and follows it. What an item's `action` holds stands at the end of its row, in a cell of its own, heard by the action's own name. The cursor walks onto the action, the list still the one Tab stop, and a press, Enter or Space works it without choosing the row; a grid shows no group around its rows, its headings drawn but not heard.
///
/// Set in the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover) or another component that opens something, it is a group of buttons named by its `label` rather than a list box, since an option can say neither what it opens nor whether that is open. Each row joins the slot as every control there does ([`TriggerMember`]): a reader hears it as a button that opens what the component shows, expanded while that is open and pointing at it, and the chosen row as the current one of the set; choosing one with a press, Enter or Space also opens and shuts what the component shows, and the keyboard walks the rows as it walks a list box's. Under a menu each row draws the mark that says it drops something at its end, a row naming the workspace a menu switches between, and under a [`collapsible`](crate::collapsible) the [`disclosure_chevron`](crate::disclosure_chevron), or what the list's `open_mark` holds in place of either. There the list chooses one row at a time, so one bound to a [`Selection::Many`] is refused as it builds, and an item with a `to` is refused where it is written, since its row opens rather than goes; a row holding an action makes it a grid as anywhere, the cell its item names saying what it opens and whether that is open.
///
/// The keyboard walks a cursor over the rows, passing over headings, rules and disabled rows: the arrows, going round at either end, Home and End, Page Up and Page Down, and type-ahead on the rows' labels. Enter, Space or a press chooses the row it is on, telling [`on_change`](Self::on_change) when that changes which rows are chosen. Bound to a [`Selection::Many`], the list says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter, or a second press on a row soon after the first, activates it as well, telling [`on_activate`](Self::on_activate). Once a row holds an action the arrows also walk across a row, Left and Right (swapped where lines read right to left) going on to the next row or back to the one before at either end, Home and End go to the first and the last cell of the row, and Ctrl or Command with them to the first and the last row.
#[derive(Props)]
#[props(former(items = "write an `item` for each, in a `for` with a `key`", row = "write the `item` in a `for` with a `key`", selection_mode = "bind `selection:` to a `Selection::One` or a `Selection::Many`", selected = selection, selected_rows = selection, on_select = "write `on_change:`, or `on_activate:` for Enter and a double press", on_selection_change = on_change, empty_label = "write an `empty_state slot:\"empty\"`", color = "the theme decides it"))]
pub struct ListProps<K: RowKey> {
    /// The rows, in the order shown: [`item`](crate::item)s keyed by a `K`, [`group`](crate::group)s of them, and [`separator`](crate::separator)s.
    #[props(default)]
    pub children: Rows<K>,
    /// The rows chosen, by key, and how many can be: one ([`Selection::One`]) or any number ([`Selection::Many`]). `None` (the default) chooses one row at a time, kept by the list itself.
    #[props(some, into, default)]
    pub selection: Option<Selection<K>>,
    /// Runs with the rows chosen, by key, each time the person changes which are: one at most in a [`Selection::One`], in the order they were chosen in a [`Selection::Many`]. A change written through `selection` by the app does not run it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Vec<K>)>>,
    /// Fired with the key of a row acted on: Enter on it, or a second press on it soon after a first, each choosing it alone. A disabled row is never activated.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// What the application brings a row into view with, by its key, built or not, moving neither the focus nor the selection: see [`RowsHandle`]. `None` (the default) leaves the view to the person and the keyboard.
    #[props(some, default)]
    pub handle: Option<RowsHandle<K>>,
    /// How large the rows are drawn: their height, padding and text, and the message shown while there are none, as [`ControlSize`] works them out. What a row's `leading` and `trailing` hold is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Whether a row may run onto more lines than one: its label wraps at the row's width instead of being cut off where the row ends, the row growing to hold it. Off (the default), every row is one row height tall.
    #[props(default)]
    pub wrap: bool,
    /// What a reader calls the list: "Layers", "Recent files".
    #[props(into)]
    pub label: Reactive<String>,
    /// What stands in place of the mark saying each row opens something, in a component's `trigger` slot, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// What the list shows while it has no rows: the one [`empty_state`](crate::empty_state) written here, whose title a reader hears as a status as the last row goes. Nothing written (the default) shows one titled by the localized `telar_components.nothing_to_show` message.
    #[props(default)]
    pub empty: EmptyContent,
}

/// Rows of any number to choose one or several from, declared in markup, with only the rows on screen built.
///
/// Its rows are refused where they break what a list holds, as the markup's author is told: an `item` given no key and written in no loop with a `key`, two rows sharing a key, and a `submenu`.
pub fn list<K: RowKey>(props: ListProps<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ListProps {
        children,
        selection,
        on_change,
        on_activate,
        handle,
        size,
        wrap,
        label,
        open_mark,
        empty,
    } = props;
    empty.check()?;
    let opener = TriggerMember::find();
    let opens = opener.opens();
    let declared = children.declared(match opens {
        true => Mode::Opening,
        false => Mode::Choosing,
    });
    untrack(|| declared.get())?;
    let rows = move || {
        declared
            .get()
            .unwrap_or_else(|refused| panic!("{}", LayoutError::from(refused)))
    };
    let selection = Selection::heard(selection, on_change);
    if opens && matches!(selection, Selection::Many { .. }) {
        return Err(LayoutError::Engine(
            "a `list` set in a `trigger` slot chooses one row at a time, which a reader hears as the current one of its set: bind it to a `Selection::One`, or leave its `selection` unset".to_string(),
        ));
    }
    let setup = Rc::new(Setup {
        selection,
        on_activate,
        handle,
        opener,
        open_mark,
        size,
        wrap,
        label,
        empty,
    });
    let shape = shaped(rows, opens);
    let list = Region::new(
        LayoutStyle::column().grow(1.0).min_height(0.0),
        move || shape.get(),
        move |shape| built(&setup, rows, shape),
    )?;
    Ok(box_item(list))
}

/// What a list keeps between its builds: everything its props say, apart from its rows.
struct Setup<K: RowKey> {
    selection: Selection<K>,
    on_activate: Option<Handler<fn(K)>>,
    handle: Option<RowsHandle<K>>,
    opener: TriggerMember,
    open_mark: Template<Reactive<bool>>,
    size: ControlSize,
    wrap: bool,
    label: Reactive<String>,
    empty: EmptyContent,
}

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
fn shaped<K: RowKey>(rows: impl Fn() -> RowCollection<K> + 'static, opens: bool) -> Memo<Shape> {
    let unacted = match opens {
        true => Shape::Buttons,
        false => Shape::Options,
    };
    let was = Cell::new(unacted);
    memo(move || {
        let rows = rows();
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

/// The list as `shape` makes it of what `rows` reads.
fn built<K: RowKey>(
    setup: &Setup<K>,
    rows: impl Fn() -> RowCollection<K> + Copy + 'static,
    shape: Shape,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = setup.size;
    let row_height = ListTokens::current().row_height(size);
    let mut made: Option<Rc<Options<K>>> = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().grow(1.0), |viewport| {
        let state = CollectionState::new(
            rows,
            RowSelection::new(setup.selection),
            |_| true,
            RowPlaces::measured(viewport, size, row_height, setup.wrap),
            setup.on_activate,
        );
        let options = Options::new(
            state,
            Host::List(setup.opener.clone(), setup.open_mark),
            Reactive::default_to(|| Tone::Ink),
            shape,
        );
        made = Some(options.clone());
        let shown = options.clone();
        options
            .state
            .places()
            .led_by(setup.handle, move |key| shown.sought(key));
        Ok(box_item(options.rows()?))
    })?;
    let list = made.expect("a scroll area builds its content before it returns");

    let multiple = list.state.selection().is_multiple();
    let (seeding, keys, cursor, ringed, kept) = (
        list.clone(),
        list.clone(),
        list.clone(),
        list.clone(),
        list.clone(),
    );
    let host = scroll.layout_node();
    let scroll = scroll
        .stop(match shape {
            Shape::Options => Role::ListBox,
            Shape::Buttons => Role::Group,
            Shape::Cells => Role::Grid,
        })
        .reserve_bar()
        .consumes_keys(move || list_keys(multiple, shape) | kept.columns.kept(&kept.state))
        .focus_ring(move || ringed.state.own_ring())
        .on_focus(move |now| {
            if now {
                seeding.state.seed_cursor();
            }
        })
        .active_descendant(move || cursor.state.cursor_control())
        .on_key(move |key: &Key| keys.on_key(key, use_direction_at(host)));
    let scroll = match list.state.selection().is_multiple() {
        true => scroll.multiselectable(),
        false => scroll,
    };
    list.state
        .set_keyboard(scroll.focus_id().map(KeyboardOn::Rows));
    let label = setup.label;
    let scroll = box_item(scroll.a11y_label(move || label.get()));
    with_empty_state(
        size,
        scroll,
        move || !rows().iter().any(|row| row.kind.is_stop()),
        row_height,
        setup.empty.clone(),
    )
}

/// The host a list box's options are shown in, which says what a press on one does and how the row the cursor rests on is drawn.
pub(crate) enum Host<K: 'static> {
    /// A list, which holds the keyboard itself: a press chooses the row as the modifiers held ask and a second press activates it, and the cursor's row wears the keyboard's ring. Set in a `trigger` slot, each of its rows is a control that opens what the component holding the slot shows, which choosing one with a press, Enter or Space opens and shuts, and draws the mark saying so or what the template builds in its place.
    List(TriggerMember, Template<Reactive<bool>>),
    /// A list dropped from a control that keeps the keyboard, a select's or a combobox's: a press picks the option as [`Picking`] says, and the cursor goes where the mouse moves, its row wearing the pointer's wash as well as the ring.
    Dropped(Picking<K>),
}

/// What picking an option of a list dropped from a control does.
#[derive(Clone)]
pub(crate) struct Picking<K: 'static> {
    /// Runs with the key of the option picked, once it is chosen.
    pub(crate) picked: Handler<fn(K)>,
    /// What picking does to the option among those chosen: chooses it alone, in a select or a combobox of one, or puts it in or takes it out, in a combobox of several.
    pub(crate) gesture: Gesture,
    /// For a host searched by what is typed into its control that creates options of it: runs with that text when the row offered for it is picked, a row shown after the options while the text names none of them. `None` offers no such row.
    pub(crate) create: Option<Handler<fn(String)>>,
}

/// What [`option_rows`] draws.
#[derive(Props)]
pub(crate) struct OptionRowsProps<K: RowKey> {
    /// The rows, over the state that walks them.
    pub options: Rc<Options<K>>,
    /// Runs once the rows are there to go to, before any is laid out.
    #[props(some, default)]
    pub on_built: Option<Handler>,
}

/// The rows of a dropped list, windowed in the scroll they are built in. Built in Rust, since no loop of a view holds its rows in groups.
pub(crate) fn option_rows<K: RowKey>(
    props: OptionRowsProps<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let rows = props.options.rows()?;
    if let Some(on_built) = props.on_built {
        on_built.run();
    }
    Ok(box_item(rows))
}

/// The rows of a list box shown as options, over the state that walks them: a [`list`]'s, and the list a select opens.
pub(crate) struct Options<K: RowKey> {
    pub(crate) state: CollectionState<Rc<Row<K>>, RowCell<RowId<K>>>,
    /// The rows shown, in order: every row, or, while the query of a host searched by typing holds something, those it finds.
    shown: Memo<RowCollection<K>>,
    /// Whether any row has something in its `leading`, so every row keeps that column.
    led: Memo<bool>,
    host: Host<K>,
    /// What the rows' washes are tinted with where a row's own tone is `ink`: `ink` too for the theme's.
    tone: Reactive<Tone>,
    shape: Shape,
    columns: Rc<ActionColumns<Rc<Row<K>>>>,
    trail: PointerTrail,
}

impl<K: RowKey> CellRows<Rc<Row<K>>> for Options<K> {
    fn cells(&self) -> &CollectionState<Rc<Row<K>>, RowCell<RowId<K>>> {
        &self.state
    }

    fn actions(&self) -> &ActionColumns<Rc<Row<K>>> {
        &self.columns
    }
}

impl<K: RowKey> Options<K> {
    /// The rows `state` walks, shown in `host` as `shape` says, their washes tinted with `tone` where a row's own is `ink`, the cursor resting on the cells each row holds.
    pub(crate) fn new(
        state: CollectionState<Rc<Row<K>>, RowCell<RowId<K>>>,
        host: Host<K>,
        tone: Reactive<Tone>,
        shape: Shape,
    ) -> Rc<Self> {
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
        let state = {
            let columns = Rc::clone(&columns);
            state.holding(move |row, part| columns.holds(row, part))
        };
        Rc::new(Self {
            state,
            shown,
            led,
            host,
            tone,
            shape,
            columns,
            trail: PointerTrail::from_here(),
        })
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

    /// The rows shown, windowed in the view the state's rows stand in: only those on screen built, and the cursor's wherever the view is.
    pub(crate) fn rows(self: &Rc<Self>) -> Result<VirtualList, LayoutError> {
        let source = {
            let options = self.clone();
            move || options.shown().shown_for(options.state.query_text())
        };
        let cursor = {
            let options = self.clone();
            move || {
                let rows = options.shown();
                let row = &rows[options.state.at(&rows)?];
                Some(row.built_under(options.state.query_text()))
            }
        };
        let options = self.clone();
        let shape = self.shape;
        self.state.places().clone().list(
            Overscan::Rows(OVERSCAN),
            source,
            ShownRow::key,
            move |shown: &ShownRow<K>| match shape {
                Shape::Options | Shape::Buttons => shown.group(),
                Shape::Cells => shown.group().map(RowGroup::of_grid_rows),
            },
            move |shown| options.build_row(shown),
            cursor,
        )
    }

    /// The row the caller keyed `key`, by what it is built under now.
    fn sought(&self, key: &K) -> Sought<BuiltUnder<K>> {
        let rows = self.shown();
        match rows.position(&RowId::Keyed(key.clone())) {
            Some(at) => Sought::Row(rows[at].built_under(self.state.query_text())),
            None => Sought::Gone,
        }
    }

    fn on_key(&self, key: &Key, direction: Direction) -> bool {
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
            && let Host::List(opener, _) = &self.host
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
            && self
                .columns
                .act(&self.state, key, self.state.is_searching())
        {
            return true;
        }
        let columns = &self.columns;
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
                columns.paged(&self.state, &rows, at, part, true)
            }
            Key::Named(NamedKey::PageUp) if plain => {
                columns.paged(&self.state, &rows, at, part, false)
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
        let Host::Dropped(picking) = &self.host else {
            return;
        };
        let rows = self.shown();
        let Some(index) = rows.position(id) else {
            return;
        };
        if !self.state.choose(&rows, index, picking.gesture) {
            return;
        }
        match (id, &picking.create, self.state.query()) {
            (RowId::Keyed(key), _, _) => picking.picked.run(key.clone()),
            (RowId::Query, Some(create), Some(query)) => {
                create.run(query.peek().trim().to_string());
            }
            _ => {}
        }
    }

    /// The row `shown` reads: an option, or a button in a `trigger` slot, for an item; a group's heading, lined up with the labels, which a reader hears as the name of the group around the rows instead; and for a rule the rule its markup builds, shown only where it divides rows and never heard.
    fn build_row(
        self: &Rc<Self>,
        shown: ReadSignal<ShownRow<K>>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let row = shown.peek().row;
        match row.kind {
            RowKind::Item | RowKind::Branch => match self.shape {
                Shape::Options | Shape::Buttons => self.option(&row, shown),
                Shape::Cells => self.cell_row(&row, shown),
            },
            RowKind::Heading => {
                let size = self.state.places().size();
                let options = self.clone();
                list_heading(heading_of(shown, size, move || options.lead(size)))
            }
            RowKind::Rule => {
                let rule = drawn_box(shown, row.build()?)?;
                Ok(box_item(rule.a11y_hidden()))
            }
        }
    }

    /// Reads whether a row that is `own` disabled is unavailable: while it says so, or while the component whose `trigger` slot the list stands in makes its trigger so.
    fn disabled(&self, own: Reactive<bool>) -> Reactive<bool> {
        match &self.host {
            Host::List(opener, _) => Reactive::of(opener.disabled(own)),
            Host::Dropped(_) => own,
        }
    }

    /// The ranges of the label of the row `id` the query matched, while the host is searched by typing.
    fn marks(&self, id: &RowId<K>) -> Vec<Range<usize>> {
        let entries = self.state.entries();
        self.state
            .found()
            .unwrap_or_default()
            .into_iter()
            .find(|found| entries.get(found.index).is_some_and(|row| &row.id == id))
            .map(|found| found.ranges)
            .unwrap_or_default()
    }

    /// The item `row` declares, unavailable while its own `disabled` or the component whose `trigger` slot the list stands in says so.
    fn item_of(&self, row: &Row<K>) -> Result<ItemProps, LayoutError> {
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

    /// How the row `id` is washed in `tint`: while it is chosen, and, unless it is `disabled`, while the pointer is over it, or, in a list dropped from a control, while the cursor is on it, which goes where the pointer does ([`follows_pointer`](Self::follows_pointer)), so one row is marked.
    fn wash(
        self: &Rc<Self>,
        id: &RowId<K>,
        tint: &Reactive<Tone>,
        disabled: &Reactive<bool>,
        hovered: bool,
    ) -> impl Fn(Rect) -> RectStyle + 'static {
        let dropped = matches!(self.host, Host::Dropped(_));
        let (options, id, tint, disabled) = (self.clone(), id.clone(), *tint, *disabled);
        move |_| {
            let marked = match dropped {
                true => options.state.is_cursor(&RowCell::content(id.clone())),
                false => hovered,
            };
            row_wash(
                ListTokens::current().radius(),
                &tint,
                RowState {
                    selected: options.state.selection().is_selected(&id),
                    hovered: marked && !disabled.get(),
                },
            )
        }
    }

    /// `row` taking the cursor to `stop` as the mouse moves over it, in a list dropped from a control; one the list scrolls under a still mouse leaves the cursor where it was.
    fn follows_pointer(
        self: &Rc<Self>,
        stop: &RowCell<RowId<K>>,
        row: StyledContainer,
    ) -> StyledContainer {
        if matches!(self.host, Host::List(..)) {
            return row;
        }
        let over = Rc::new(Cell::new(false));
        let take = {
            let (options, stop) = (self.clone(), stop.clone());
            move || {
                if options.trail.moved() {
                    focus::pointer_took_over();
                    options.state.put_cursor(&stop);
                }
            }
        };
        row.on_hover({
            let (over, take) = (over.clone(), take.clone());
            move |now| {
                over.set(now);
                if now {
                    take();
                }
            }
        })
        .on_pointer_move(move |_x, _y| {
            if over.get() {
                take();
            }
        })
    }

    fn selected(self: &Rc<Self>, id: &RowId<K>) -> impl Fn() -> bool + Clone + 'static {
        let (options, id) = (self.clone(), id.clone());
        move || options.state.selection().is_selected(&id)
    }

    /// What a press on the row `id` does: in a list, chooses it as the modifiers held ask, its content's cell taking the cursor, and opens or shuts what the component whose `trigger` slot the list stands in shows; in a list dropped from a control, picks it.
    fn press(self: &Rc<Self>, id: &RowId<K>) -> impl Fn(Press) + 'static {
        let (options, id) = (self.clone(), id.clone());
        move |press| match &options.host {
            Host::List(opener, _) => {
                let stop = RowCell::content(id.clone());
                options.state.put_cursor(&stop);
                options
                    .state
                    .press(&stop, press.by, |rows, index, gesture| {
                        options.state.choose(rows, index, gesture)
                    });
                opener.press();
            }
            Host::Dropped(_) => options.pick(&id),
        }
    }

    fn double_press(self: &Rc<Self>, stop: &RowCell<RowId<K>>) -> impl Fn() + 'static {
        let (options, stop) = (self.clone(), stop.clone());
        move || options.state.double_press(&stop)
    }

    fn reach(self: &Rc<Self>, stop: &RowCell<RowId<K>>) -> impl Fn() + 'static {
        let (options, stop) = (self.clone(), stop.clone());
        move || options.state.reach(&stop)
    }

    /// The keyboard's ring on the cell `stop` while the cursor rests there, tinted with the list's tone.
    fn ring(self: &Rc<Self>, stop: &RowCell<RowId<K>>) -> impl Fn() -> Option<FocusRing> + 'static {
        let (options, stop) = (self.clone(), stop.clone());
        move || {
            options
                .state
                .shows_cursor(&stop)
                .then(|| cursor_ring(&options.tone))
        }
    }

    /// Records `built` as the control of the cell `stop`, which the cursor points a reader at, and, in a list set in a `trigger` slot, as a control opening what the slot's component shows.
    fn claimed(&self, stop: RowCell<RowId<K>>, built: &StyledContainer) {
        if let Some(focus_id) = built.focus_id() {
            self.state.built().track(stop, focus_id);
        }
        if let Host::List(opener, _) = &self.host {
            opener.claim(signal(built.focus_id()));
        }
    }

    /// The option of a list box, or the button of a list in a `trigger` slot: named by its item's label and described by its detail, chosen by a press, an option placed among the rows of its group and said chosen, a button said the current one of its set.
    fn option(
        self: &Rc<Self>,
        row: &Row<K>,
        shown: ReadSignal<ShownRow<K>>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let item = self.item_of(row)?;
        let id = row.id.clone();
        let stop = RowCell::content(id.clone());
        let tint = row_tone(item.tone, self.tone);
        let (label, detail, disabled) = (item.label, item.detail, item.disabled);
        let drawn = vec![self.content(&id, item, false)?];
        let places = self.state.places().clone();
        let row_box = move || {
            let size = places.size();
            places.sized(
                LayoutStyle::row()
                    .align(AlignItems::CENTER)
                    .shrink(0.0)
                    .pad_x(ListTokens::current().pad_x(size)),
            )
        };
        let selected = self.selected(&id);
        let role = match self.shape {
            Shape::Buttons => Role::Button,
            Shape::Options | Shape::Cells => Role::Option,
        };
        let built =
            StyledContainer::new(row_box(), self.wash(&id, &tint, &disabled, false), drawn)?
                .styled_by(row_box)
                .hover_style(self.wash(&id, &tint, &disabled, true))
                .keyboard_cursor(self.ring(&stop))
                .disabled(move || disabled.get())
                .presented(role, self.reach(&stop))
                .a11y_label(move || label.get())
                .described(move || detail.as_ref().map(Reactive::get))
                .on_press(self.press(&id))
                .on_double_press(self.double_press(&stop));
        let built = match self.shape {
            Shape::Buttons => built.current(selected),
            Shape::Options | Shape::Cells => {
                built.positioned_by(move || place(shown)).toggled(selected)
            }
        };
        self.claimed(stop.clone(), &built);
        Ok(box_item(self.follows_pointer(&stop, built)))
    }

    /// The row of a grid: the cell of its content, which the cursor chooses the row from, named by its item's label, described by its detail, disabled with the item and holding the link of an item with a `to`, then, where the item has one, a cell for each control of its action, which a disabled item leaves as they are. The row itself is named by the label too, says whether it is chosen and where it stands among the grid's rows, and is washed as an option is.
    fn cell_row(
        self: &Rc<Self>,
        row: &Row<K>,
        shown: ReadSignal<ShownRow<K>>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let item = self.item_of(row)?;
        let id = row.id.clone();
        let stop = RowCell::content(id.clone());
        let size = self.state.places().size();
        let tint = row_tone(item.tone, self.tone);
        let (label, detail, disabled, to, action) = (
            item.label,
            item.detail,
            item.disabled,
            item.to.clone(),
            item.action,
        );
        let leaves = to.as_ref().is_some_and(LinkTarget::leaves);
        let acted = action.is_handed();
        let drawn = self.content(&id, item, leaves)?;
        let named = label;
        let (drawn, press): (_, Handler<fn(Press)>) = match to {
            Some(to) => {
                let link = self.link(&id, to, leaves, label, drawn)?;
                let followed = link.focus_id();
                let follow = move |_: Press| {
                    if let Some(link) = followed {
                        focus::perform(link, AccessAction::Activate);
                    }
                };
                (box_item(link), follow.into())
            }
            None => (drawn, self.press(&id).into()),
        };
        let content_box = move || {
            let pad = ListTokens::current().pad_x(size);
            LayoutStyle::row()
                .align(AlignItems::CENTER)
                .grow(1.0)
                .shrink(1.0)
                .min_width(0.0)
                .pad_start(pad)
                .pad_end(if acted { 0.0 } else { pad })
        };
        let unavailable = disabled;
        let rounded = |_| RectStyle::default().with_radius(ListTokens::current().radius().into());
        let content = StyledContainer::new(content_box(), rounded, vec![drawn])?
            .styled_by(content_box)
            .keyboard_cursor(self.ring(&stop))
            .disabled(move || unavailable.get())
            .presented(Role::GridCell, self.reach(&stop))
            .a11y_label(move || label.get())
            .described(move || detail.as_ref().map(Reactive::get))
            .maybe_on_press(Some(press))
            .on_double_press(self.double_press(&stop));
        self.claimed(stop.clone(), &content);
        let mut cells = vec![box_item(content)];
        if acted {
            let action_box = move || {
                LayoutStyle::row()
                    .align(AlignItems::STRETCH)
                    .shrink(0.0)
                    .gap(shared::gap_sm(size))
                    .pad_start(shared::gap_md(size))
                    .pad_end(ListTokens::current().pad_x(size))
            };
            cells.push(action_cells(self, &id, action_box, |part| {
                TriggerMember::slot(&action).build_with_membership(part)
            })?);
        }
        let places = self.state.places().clone();
        let row_box =
            move || places.sized(LayoutStyle::row().align(AlignItems::STRETCH).shrink(0.0));
        let built =
            StyledContainer::new(row_box(), self.wash(&id, &tint, &disabled, false), cells)?
                .styled_by(row_box)
                .hover_style(self.wash(&id, &tint, &disabled, true))
                .presented(Role::Row, self.reach(&stop))
                .a11y_label(move || named.get())
                .positioned_by(move || grid_place(shown))
                .toggled(self.selected(&id));
        Ok(box_item(self.follows_pointer(&stop, built)))
    }

    /// The link the content's cell of a row with `to` holds in a grid, around what the cell draws: named by `label` and by the word for a link that `leaves` the application, the current one of its set while its row is chosen, and a part of the grid rather than a Tab stop of its own, which a press chooses the row through before following it.
    fn link(
        self: &Rc<Self>,
        id: &RowId<K>,
        to: LinkTarget,
        leaves: bool,
        label: Reactive<String>,
        drawn: Box<dyn LayoutItem>,
    ) -> Result<StyledContainer, LayoutError> {
        let stop = RowCell::content(id.clone());
        let link = StyledContainer::new(
            LayoutStyle::row()
                .align(AlignItems::CENTER)
                .grow(1.0)
                .shrink(1.0)
                .min_width(0.0),
            |_| RectStyle::default(),
            vec![drawn],
        )?
        .presented(Role::Group, ReachedBy::Control)
        .maybe_to(Some(to))
        .a11y_label(move || shared::link_name(label.get(), leaves))
        .current(self.selected(id))
        .on_press(self.press(id))
        .on_double_press(self.double_press(&stop));
        Ok(link)
    }

    /// What an option draws of its `item`, at the list's size, in the color its `tone` names where that is not `ink`: its leading column, its label taking the room the row has and broken as the list wraps, muted while it is disabled, the characters a search matched drawn strong in the list's tone or the theme's accent, its detail after it, quiet, its trailing, the mark that says it drops something in a list set in a menu's trigger, and the arrow of a link that `leaves` the application. A reader hears the option by its label and detail, so none of it is heard.
    fn content(
        self: &Rc<Self>,
        id: &RowId<K>,
        item: ItemProps,
        leaves: bool,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let ItemProps {
            label,
            disabled,
            tone,
            leading,
            trailing,
            detail,
            ..
        } = item;
        let size = self.state.places().size();
        let wrap = self.state.places().text_wrap();
        let led = self.led;
        let leading = row_leading(
            RowLeadingProps::props()
                .kept(Reactive::of(move || led.get()))
                .size(size)
                .children(TriggerMember::slot(&leading))
                .build(),
        )?;
        let layout = LayoutStyle::new().grow(1.0).shrink(1.0).min_width(0.0);
        let style = move |t| {
            let text = shared::control_text(size, t, 1.0).with_text_wrap(wrap);
            match disabled.get() {
                true => text.with_color(shared::muted()),
                false => match tint(&tone) {
                    Some(color) => text.with_color(color),
                    None => text,
                },
            }
        };
        let text = match self.state.query() {
            Some(_) => {
                let (options, id) = (self.clone(), id.clone());
                let tone = self.tone;
                Text::spanned_declaring(
                    move || label.get(),
                    move || {
                        marked(
                            options.marks(&id),
                            tint(&tone).unwrap_or_else(shared::accent),
                        )
                    },
                    layout,
                    style,
                )?
            }
            None => Text::declaring(move || label.get(), layout, style)?,
        };
        let mut drawn: Vec<Box<dyn LayoutItem>> = vec![
            leading,
            box_item(ClippedItem::new(box_item(text), Clip::both())),
        ];
        if let Some(detail) = detail {
            drawn.push(row_detail(
                RowDetailProps::props().text(detail).size(size).build(),
            )?);
        }
        drawn.extend(TriggerMember::slot(&trailing).build()?);
        if let Host::List(opener, open_mark) = &self.host {
            let mark = opener.mark(*open_mark, size, shared::MarkBeside::Control);
            drawn.extend(mark.build()?);
        }
        if leaves {
            drawn.push(shared::drawn_mark(
                size,
                shared::MarkBeside::Control,
                || Mark::External,
                |text| text.color,
            )?);
        }
        let content = Container::new(
            LayoutStyle::row()
                .align(AlignItems::CENTER)
                .gap(shared::gap_md(size))
                .grow(1.0)
                .shrink(1.0)
                .min_width(0.0),
            drawn,
        )?
        .a11y_hidden();
        Ok(box_item(content))
    }
}

/// What a list keeps on top of its role's keys: Page Up and Page Down, the characters it seeks a row by, in a list choosing several A with the primary modifier alone held, which chooses every row, in a group of buttons the keys a list box's role keeps, the arrows up and down, Home, End, Enter and Space, which a group's role keeps none of, and in a grid Home and End with Ctrl or Command, which go to its first and its last row.
fn list_keys(multiple: bool, shape: Shape) -> ConsumedKeys {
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
fn grid_place<K: RowKey>(shown: ReadSignal<ShownRow<K>>) -> SetPosition {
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

/// `held` in the box of a row that is drawn only while `shown` says so, a heading or a rule.
pub(crate) fn drawn_box<K: RowKey>(
    shown: ReadSignal<ShownRow<K>>,
    held: Vec<Box<dyn LayoutItem>>,
) -> Result<Container, LayoutError> {
    let style = move || LayoutStyle::column().shown(shown.with(|shown| shown.drawn));
    Ok(Container::new(style(), held)?.styled_by(style))
}

/// The heading `shown` reads over rows of `size`, whose labels start `lead` px past a row's padding.
pub(crate) fn heading_of<K: RowKey>(
    shown: ReadSignal<ShownRow<K>>,
    size: ControlSize,
    lead: impl Fn() -> f32 + 'static,
) -> ListHeadingProps {
    ListHeadingProps::props()
        .label(Reactive::of(move || {
            shown.with(|shown| shown.row.text.clone())
        }))
        .size(size)
        .lead(Reactive::of(lead))
        .drawn(Reactive::of(move || shown.with(|shown| shown.drawn)))
        .build()
}

#[cfg(test)]
#[path = "list_box.test.rs"]
mod tests;

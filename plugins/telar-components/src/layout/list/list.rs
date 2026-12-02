//! The pieces a list-shaped control is made of — [`item`], [`separator`](crate::separator), [`group`] — and the [`ListContext`] their parent provides so they can be written as siblings instead of passed in as data.
//!
//! This is the compound-component half of the catalog: the parent publishes a context, and each piece reads it, so a row can be disabled, carry a shortcut or show a tick while still being written in markup. The piece is an ordinary component with ordinary props, and `disabled:$x` on a row means what it means on any other widget. See [`Children`] for why a row is not built before the menu it belongs to exists, though a child is an argument.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use telar::{
    Accessible, AlignItems, Binding, BorderRadius, Children, Color, Container, Declared, Handler,
    Key, KeySequence, LayoutError, LayoutItem, LayoutStyle, Memo, NamedKey, NodeId, Props,
    Reactive, RectStyle, RwSignal, ShapeStyle, Span, StyledContainer, Text, TextWrap, Tone,
    box_item, effect,
    focus::{FocusId, Role},
    memo, signal, untrack, use_context,
};

use crate::controls::switch::switch::{SwitchSize, TrackInk, switch_track};
use crate::shared::declared_rows::Unkeyed;
use crate::shared::search::{Matched, find};
use crate::shared::type_ahead::TypeAhead;
use crate::shared::{self, shown_chord};
use telar::ControlSize;

/// A row's hint and a group's heading, as shares of the label they sit with, at the alpha that makes them read as secondary without becoming a second color a theme has to answer for.
const HINT_RATIO: f32 = 0.9;
const HEADING_RATIO: f32 = 0.85;

/// The tokens of the rows a list draws — the items of a menu, a select and a command menu — which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the row is laid out or painted, so every list in an application keeps one row height and one corner unless its theme says otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ListTokens {
    /// Height of a row at the regular size, scaled with the row's own. `None` is [`metrics::row_height`](crate::metrics::row_height).
    pub row_height: Option<f32>,
    /// Corner of the wash behind a row. `None` is the theme's `radius_item`.
    #[token(or = shared::radius_item)]
    pub radius: Option<f32>,
    /// Space between a row's edge and what it says at the regular size, scaled with the row's own. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad_x: Option<f32>,
}

impl ListTokens {
    /// The height of a row of `size`, in whole pixels: a list stands the rows it has not built at it, and a fractional height drifts off the pixels layout snaps the built ones to.
    pub fn row_height(&self, size: ControlSize) -> f32 {
        scaled_row_height(self.row_height, size)
    }
}

/// A row height `token` names at the regular size, scaled to `size`, else [`metrics::row_height`](crate::metrics::row_height) at `size`; in whole pixels either way.
pub(crate) fn scaled_row_height(token: Option<f32>, size: ControlSize) -> f32 {
    token
        .map_or_else(|| shared::row_height(size), |height| height * size.scale())
        .round()
}

/// How the rows of one list are drawn: what a menu's tokens decide for its rows, and the list tokens for every other list's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowLook {
    /// The height of a row at the regular size, which each row scales to its own. `None` is [`ListTokens::row_height`].
    pub(crate) row_height: Option<f32>,
    /// A row's label. `None` is the ink the list inherits.
    pub(crate) label: Option<Color>,
    /// A hint, and a disabled row's label. `None` fades the ink a hint trails, and draws a disabled label in the theme's muted ink, as every disabled control.
    pub(crate) faint: Option<Color>,
    /// Behind the row under the pointer or the keyboard. `None` is the theme's hover wash, tinted with the list's color.
    pub(crate) highlight: Option<Color>,
}

impl RowLook {
    /// The look of a list that says nothing of its own: its theme's list tokens.
    pub(crate) fn list() -> Self {
        Self {
            row_height: None,
            label: None,
            faint: None,
            highlight: None,
        }
    }

    /// The height of a row of `size` in this list.
    pub(crate) fn height(&self, size: ControlSize) -> f32 {
        scaled_row_height(self.row_height.or(ListTokens::current().row_height), size)
    }
}

/// `wash` as a list drawn in `color` lays it: the theme's own wash while `color` is unset, else `color` at the wash's strength, so a tinted list is as light or as strong as the theme's hover and selection.
pub(crate) fn tinted(color: &Option<Reactive<Color>>, wash: Color) -> Color {
    shared::resolve(color, || wash).with_alpha(wash.a)
}

/// A row's paint: `fill` behind it, in the row's corner.
pub(crate) fn row_paint(fill: Option<Color>) -> RectStyle {
    let rect = RectStyle::default().with_radius(BorderRadius::all(ListTokens::current().radius()));
    match fill {
        Some(fill) => rect.with_fill(fill),
        None => rect,
    }
}

/// What the keyboard does to a row it commits: what a press on it does, or open the submenu it hangs.
#[derive(Clone)]
pub(crate) enum Act {
    Run(Handler),
    Opens,
}

/// What a row needs to know about the list it is in, and what the list needs to learn from its rows.
///
/// Both directions, and that is the point: the parent hands down how to commit and how to paint, and each row hands back whether the keyboard may stop on it. Neither half is expressible with props alone — the parent cannot write props for rows it has not seen, and a row cannot reach a parent it was built before.
#[derive(Clone)]
pub struct ListContext(Rc<ListState>);

struct ListState {
    pick: Handler<fn(usize)>,
    /// The keyboard cursor. Deliberately not the selection: moving it commits nothing.
    highlighted: RwSignal<Option<usize>>,
    /// The bound choice, for a list that has one (`select`) rather than one-shot actions (`menu`).
    selected: Option<Reactive<Option<usize>>>,
    color: Option<Reactive<Color>>,
    rows: RefCell<Vec<Row>>,
    /// The span of the registry each [`group`] holds, its rule and heading included.
    groups: RefCell<Vec<Range<usize>>>,
    /// The names of the [`group`]s whose rows are being claimed, outermost first, by which the query finds those rows too.
    open_groups: RefCell<Vec<Reactive<String>>>,
    /// Whether every row is claimed: what a piece works out from the rows around it, which it reads as it is built, is read again once the rows after it are there too. Set once, rather than as each row is claimed, so a build that reads it while rows are still being claimed is not built again for every row.
    complete: RwSignal<bool>,
    typed: RefCell<TypeAhead>,
    /// What the list's search field holds, for a list searched by typing: the rows it finds nowhere are hidden. `None` for a list with no search field, which shows every row.
    query: Option<RwSignal<String>>,
    /// Whether any row draws a tick, so every row keeps the column the ticks stand in and the labels line up.
    ticked: RwSignal<bool>,
    /// Whether any row writes something in its `leading`, so every row keeps that column and the labels line up.
    led: RwSignal<bool>,
    menu: Option<Rc<crate::overlays::menu::menu_panel::Cascade>>,
    /// The controls that hold the keyboard while the rows are walked: the menu itself, the select that opened them, the search field over them. Their ring is what the cursor row wears while one of them shows focus.
    holders: RefCell<Vec<FocusId>>,
}

/// What a place in the registry holds, which says what the query does to it.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Row,
    Rule,
    Heading,
}

struct Row {
    kind: Kind,
    /// Whether the keyboard cursor may land here — a closure, not a flag, so a row that becomes disabled while the panel is open stops being a stop straight away instead of at the next rebuild.
    reachable: Reactive<bool>,
    /// What type-ahead and the query match against, for the same reason a closure: a row whose label tracks a signal is findable by what it says now. Empty for a piece that is not a destination.
    label: Reactive<String>,
    /// What the list's query makes of the row. `None` in a list with no search field, and for a piece that is not a row.
    found: Option<Memo<Matched>>,
    node: Cell<Option<NodeId>>,
    focus: Cell<Option<FocusId>>,
    act: RefCell<Option<Act>>,
}

impl Row {
    /// Whether the row is shown: always, but in a list whose query finds it nowhere.
    fn is_shown(&self) -> bool {
        self.found.is_none_or(|found| found.with(Option::is_some))
    }

    /// Whether the keyboard cursor may stop here now: a row the query hides, or its caller placed out of the list with `shown:`, is passed over as a disabled one is.
    fn is_destination(&self) -> bool {
        self.reachable.get() && self.is_shown() && !self.node.get().is_some_and(telar::is_hidden)
    }
}

/// Whether any of `rows` is a row the query shows.
fn shows_a_row(rows: &[Row]) -> bool {
    rows.iter()
        .any(|row| row.kind == Kind::Row && row.is_shown())
}

/// The spans that draw the matched ranges of a label, in `color` and the strong weight.
fn marked(ranges: Vec<Range<usize>>, color: Color) -> Vec<Span> {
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

/// The ranges of a row's label to draw as matched, read as the query changes.
pub(crate) type Marks = Rc<dyn Fn() -> Vec<Range<usize>>>;

impl ListContext {
    /// A list whose rows `pick` commits, its cursor in `highlighted`, the choice it holds in `selected` where it holds one, its washes tinted by `color`, and searched by typing into `query` where it is.
    pub(crate) fn new(
        pick: Handler<fn(usize)>,
        highlighted: RwSignal<Option<usize>>,
        selected: Option<Reactive<Option<usize>>>,
        color: Option<Reactive<Color>>,
        query: Option<RwSignal<String>>,
    ) -> Self {
        Self::with_menu(pick, highlighted, selected, color, query, None)
    }

    /// The list of one panel of a menu, whose rows move the cursor as the pointer rests on them, draw with the menu's tokens, and may open a submenu.
    pub(crate) fn menu(
        pick: Handler<fn(usize)>,
        highlighted: RwSignal<Option<usize>>,
        color: Option<Reactive<Color>>,
        cascade: Rc<crate::overlays::menu::menu_panel::Cascade>,
        query: Option<RwSignal<String>>,
    ) -> Self {
        Self::with_menu(pick, highlighted, None, color, query, Some(cascade))
    }

    fn with_menu(
        pick: Handler<fn(usize)>,
        highlighted: RwSignal<Option<usize>>,
        selected: Option<Reactive<Option<usize>>>,
        color: Option<Reactive<Color>>,
        query: Option<RwSignal<String>>,
        menu: Option<Rc<crate::overlays::menu::menu_panel::Cascade>>,
    ) -> Self {
        Self(Rc::new(ListState {
            pick,
            highlighted,
            selected,
            color,
            rows: RefCell::new(Vec::new()),
            groups: RefCell::new(Vec::new()),
            open_groups: RefCell::new(Vec::new()),
            complete: signal(false),
            typed: RefCell::new(TypeAhead::default()),
            query,
            ticked: signal(false),
            led: signal(false),
            menu,
            holders: RefCell::new(Vec::new()),
        }))
    }

    /// What the list's search field holds, for a list searched by typing.
    pub(crate) fn query(&self) -> Option<RwSignal<String>> {
        self.0.query
    }

    /// The panel of a menu this list is, if it is one.
    pub(crate) fn cascade(&self) -> Option<&Rc<crate::overlays::menu::menu_panel::Cascade>> {
        self.0.menu.as_ref()
    }

    /// How this list's rows are drawn, read where they are laid out or painted.
    pub(crate) fn look(&self) -> RowLook {
        if let Some(cascade) = &self.0.menu {
            return cascade.look();
        }
        RowLook::list()
    }

    /// Puts the cursor on the first row that can take it. Called once the rows are built and their callers have placed them, so a row placed out of the list is passed over here as the keyboard passes over it.
    pub(crate) fn seed_cursor(&self) {
        if let Some(first) = self.edge(1) {
            self.0.highlighted.set(Some(first));
        }
    }

    /// Drops the row registry ahead of a rebuild. The panel is remade on every open, and rows that accumulated across opens would leave the keyboard walking through positions that no longer exist.
    pub(crate) fn begin(&self) {
        self.0.rows.borrow_mut().clear();
        self.0.groups.borrow_mut().clear();
        self.0.open_groups.borrow_mut().clear();
        self.0.complete.set_if_changed(false);
        // A fresh open is a fresh search: a query left over from the last one would make the first keystroke land somewhere the user never typed toward.
        *self.0.typed.borrow_mut() = TypeAhead::default();
        if let Some(query) = self.0.query {
            query.set_if_changed(String::new());
        }
        self.0.ticked.set_if_changed(false);
        self.0.led.set_if_changed(false);
    }

    /// Says every row is claimed, once the rows are built.
    pub(crate) fn claimed_all(&self) {
        self.0.complete.set_if_changed(true);
    }

    /// Registers a row and hands it the index it will commit. Called by each piece as it builds itself, so the order is the order they are written in. The list's query finds it by its `label`, by one of its `keywords`, or by the name of a group it is in.
    pub(crate) fn claim(
        &self,
        reachable: Reactive<bool>,
        label: Reactive<String>,
        keywords: Reactive<Vec<String>>,
    ) -> usize {
        let found = self.0.query.map(|query| {
            let label = label.clone();
            let groups = self.0.open_groups.borrow().clone();
            memo(move || {
                query.with(|query| {
                    find(
                        query,
                        &label.get(),
                        &keywords.get(),
                        groups.iter().map(Reactive::get),
                    )
                })
            })
        });
        self.push(Row {
            kind: Kind::Row,
            reachable,
            label,
            found,
            node: Cell::new(None),
            focus: Cell::new(None),
            act: RefCell::new(None),
        })
    }

    /// Registers a rule between rows, which the keyboard passes straight over, and hands it its place: see [`is_rule_shown`](Self::is_rule_shown).
    pub(crate) fn claim_rule(&self) -> usize {
        self.claim_unreachable(Kind::Rule)
    }

    /// Registers the heading of a group called `label`, which the keyboard passes straight over, and finds the rows claimed until [`close_group`](Self::close_group) by that name too.
    fn open_group(&self, label: Reactive<String>) {
        self.claim_unreachable(Kind::Heading);
        self.0.open_groups.borrow_mut().push(label);
    }

    /// Registers a piece that holds a position without being a row. It takes an index so the rows around it keep the ones they commit with.
    fn claim_unreachable(&self, kind: Kind) -> usize {
        self.push(Row {
            kind,
            reachable: Reactive::Const(false),
            label: Reactive::default(),
            found: None,
            node: Cell::new(None),
            focus: Cell::new(None),
            act: RefCell::new(None),
        })
    }

    fn push(&self, row: Row) -> usize {
        let mut rows = self.0.rows.borrow_mut();
        rows.push(row);
        rows.len() - 1
    }

    /// Says the pieces at `span`, a rule and a heading among them, are the rows of one [`group`], which the query hides whole once it finds none of them; a group that was `named` stops finding the rows claimed after it.
    fn close_group(&self, span: Range<usize>, named: bool) {
        self.0.groups.borrow_mut().push(span);
        if named {
            self.0.open_groups.borrow_mut().pop();
        }
    }

    /// Whether the row at `index` is shown: always, but in a list whose query finds it nowhere.
    pub(crate) fn is_shown(&self, index: usize) -> bool {
        self.0.rows.borrow().get(index).is_none_or(Row::is_shown)
    }

    /// Whether a row of `span` is shown, which is what keeps a group shown. Every group is, in a list with no search field.
    fn shows_any(&self, span: Range<usize>) -> bool {
        if self.0.query.is_none() {
            return true;
        }
        self.0.complete.get();
        let rows = self.0.rows.borrow();
        shows_a_row(&rows[span.start.min(rows.len())..span.end.min(rows.len())])
    }

    /// Whether the query finds any row at all: while it finds none, a list searched by typing shows no list, only a status saying so.
    pub(crate) fn matches_any(&self) -> bool {
        self.shows_any(0..usize::MAX)
    }

    /// Whether the rule at `index` is drawn. In a list with no search field, always. In one, a rule stands only between rows the query shows: never before the first of them nor after the last, one where several would stand together — the last of them, so a group shown after rows the query took out keeps its own — and none inside a group the query hides whole.
    pub(crate) fn is_rule_shown(&self, index: usize) -> bool {
        if self.0.query.is_none() {
            return true;
        }
        self.0.complete.get();
        let rows = self.0.rows.borrow();
        let groups = self.0.groups.borrow();
        let hidden_with_its_group = |at: usize| {
            groups
                .iter()
                .any(|span| span.contains(&at) && !shows_a_row(&rows[span.clone()]))
        };
        let mut after_a_row = false;
        let mut waiting = None;
        for (at, row) in rows.iter().enumerate() {
            match row.kind {
                Kind::Row if row.is_shown() => {
                    if waiting == Some(index) {
                        return true;
                    }
                    waiting = None;
                    after_a_row = true;
                }
                Kind::Rule if after_a_row && !hidden_with_its_group(at) => waiting = Some(at),
                _ => {}
            }
        }
        false
    }

    /// The ranges of the label of the row at `index` its list's query matched, for a list searched by typing: `None` in one with no search field.
    pub(crate) fn marks(&self, index: usize) -> Option<Marks> {
        let found = self.0.rows.borrow().get(index)?.found?;
        Some(Rc::new(move || found.get().unwrap_or_default()))
    }

    /// The color a row's matched characters are drawn in: the list's own, else the theme's accent.
    fn mark_color(&self) -> Color {
        shared::resolve(&self.0.color, shared::accent)
    }

    /// Puts the cursor on the first row it can take each time the query changes, so a list narrowed by typing always leads with its first match.
    pub(crate) fn follow_query(&self) {
        let Some(query) = self.0.query else {
            return;
        };
        let list = self.clone();
        let opened = Cell::new(true);
        effect(move || {
            query.with(|_| ());
            if opened.replace(false) {
                return;
            }
            let list = list.clone();
            // The rows the query shows again are laid out by effects of their own, which have to have run before the first of them can be found.
            telar::after_settle(move || {
                let first = untrack(|| list.edge(1));
                list.0.highlighted.set(first);
            });
        });
    }

    /// Says a row draws a tick, so every row of the list keeps the column for it.
    fn claim_tick(&self) {
        self.0.ticked.set_if_changed(true);
    }

    fn is_ticked(&self) -> bool {
        self.0.ticked.get()
    }

    /// Says a row writes something in its `leading`, so every row of the list keeps the column for it.
    fn claim_leading(&self) {
        self.0.led.set_if_changed(true);
    }

    fn is_led(&self) -> bool {
        self.0.led.get()
    }

    /// Tells the list where row `index` is drawn, the control a reader is pointed at for it, and what committing it from the keyboard does.
    pub(crate) fn attach(&self, index: usize, node: NodeId, focus: FocusId, act: Act) {
        if let Some(row) = self.0.rows.borrow().get(index) {
            row.node.set(Some(node));
            row.focus.set(Some(focus));
            row.act.replace(Some(act));
        }
    }

    pub(crate) fn node_of(&self, index: usize) -> Option<NodeId> {
        self.0.rows.borrow().get(index)?.node.get()
    }

    /// The control a reader is pointed at for the row at `index`.
    pub(crate) fn focus_of(&self, index: usize) -> Option<FocusId> {
        self.0.rows.borrow().get(index)?.focus.get()
    }

    /// What committing the row at `index` from the keyboard does.
    pub(crate) fn act_of(&self, index: usize) -> Option<Act> {
        self.0.rows.borrow().get(index)?.act.borrow().clone()
    }

    /// Commits the row at `index` as a press on it would: the list's pick, then the row's own action.
    pub(crate) fn commit(&self, index: usize) {
        if let Some(Act::Run(act)) = self.act_of(index) {
            act.run();
        }
    }

    pub(crate) fn highlighted(&self) -> RwSignal<Option<usize>> {
        self.0.highlighted
    }

    /// Says which controls hold the keyboard while the rows are walked: see [`cursor_ring`](Self::cursor_ring).
    pub(crate) fn held_by(&self, holders: Vec<FocusId>) {
        self.0.holders.replace(holders);
    }

    /// The ring the row at `index` wears: the keyboard's, while the cursor rests on it and a control holding the keyboard for the rows shows focus, as a tree's row wears it. A pointer resting on a row moves the cursor too, and shows only the wash.
    fn cursor_ring(&self, index: usize) -> Option<telar::FocusRing> {
        let shows_focus = self
            .0
            .holders
            .borrow()
            .iter()
            .any(|holder| telar::focus::is_focus_visible(*holder));
        (shows_focus && self.0.highlighted.get() == Some(index))
            .then(|| shared::rows::cursor_ring(&self.0.color))
    }

    pub(crate) fn len(&self) -> usize {
        self.0.rows.borrow().len()
    }

    /// Moves the cursor `delta` places, passing over rows it may not stop on and wrapping at the ends.
    ///
    /// Skipping rather than stopping is what makes a disabled row and a separator the same thing to the keyboard: both are in the list and neither is a destination. Returns `None` when nothing in the list can be reached at all, which is the only case where an arrow key does nothing.
    pub(crate) fn step(&self, from: Option<usize>, delta: i64) -> Option<usize> {
        let n = self.len() as i64;
        if n == 0 {
            return None;
        }
        let start = match from {
            Some(i) => i as i64,
            // Downward starts above the top and upward below the bottom, so the first step lands on the end the user came from rather than one past it.
            None if delta > 0 => -1,
            None => n,
        };
        let rows = self.0.rows.borrow();
        // At most one lap: a list whose every row is unreachable must not spin.
        (1..=n).find_map(|k| {
            let i = (start + delta.signum() * k).rem_euclid(n);
            rows[i as usize].is_destination().then_some(i as usize)
        })
    }

    /// The first row the keyboard may stop on, from whichever end `delta` starts at. What Home and End mean, and where a fresh cursor lands.
    pub(crate) fn edge(&self, delta: i64) -> Option<usize> {
        self.step(None, delta)
    }

    pub(crate) fn pick(&self, index: usize) {
        self.0.pick.run(index);
    }

    /// Extends the type-ahead query with `c` and returns the row it now names, or `None` when nothing matches. See [`TypeAhead::extend`] for why a repeated letter cycles and a refined query holds still.
    pub(crate) fn type_ahead(&self, c: char, from: Option<usize>) -> Option<usize> {
        let needle = self.0.typed.borrow_mut().extend(c);
        let rows = self.0.rows.borrow();
        needle.find(from, rows.len(), |i| {
            let row = &rows[i];
            row.is_destination().then(|| row.label.get())
        })
    }

    /// Moves the cursor as `key` asks of any open list, and answers whether it did: the vertical arrows step, Home and End go to the ends, and, in a list with no search field, a character typed finds a row by how its label starts, a space only inside a query under way. Every list walks its rows here, whichever control holds the keyboard: a menu's list, a select, the search field over either.
    pub(crate) fn steer(&self, key: &Key) -> bool {
        let highlighted = self.0.highlighted;
        let held = highlighted.peek();
        let typing_ahead = self.0.query.is_none();
        let find = |c: char| {
            if let Some(at) = self.type_ahead(c, held) {
                highlighted.set(Some(at));
            }
        };
        match key {
            Key::Named(NamedKey::ArrowDown) => highlighted.set(self.step(held, 1)),
            Key::Named(NamedKey::ArrowUp) => highlighted.set(self.step(held, -1)),
            Key::Named(NamedKey::Home) => highlighted.set(self.edge(1)),
            Key::Named(NamedKey::End) => highlighted.set(self.edge(-1)),
            Key::Named(NamedKey::Space) if typing_ahead && self.0.typed.borrow().is_searching() => {
                find(' ')
            }
            Key::Char(c) if typing_ahead && is_typed(*c) => find(*c),
            _ => return false,
        }
        true
    }

    /// Whether `key` commits the row under the cursor: Enter, and Space but in a list searched by typing, whose field takes it as a character.
    pub(crate) fn commits(&self, key: &Key) -> bool {
        match key {
            Key::Named(NamedKey::Enter) => true,
            Key::Named(NamedKey::Space) => self.0.query.is_none(),
            _ => false,
        }
    }

    /// The pointer came to rest on row `index`. In a menu that is where the cursor goes, and it opens the submenu the row hangs or closes one another row had open; any other list leaves its cursor where the keyboard put it.
    pub(crate) fn pointed(&self, index: usize) {
        if let Some(cascade) = &self.0.menu {
            telar::focus::pointer_took_over();
            self.0.highlighted.set_if_changed(Some(index));
            cascade.pointed(index, matches!(self.act_of(index), Some(Act::Opens)));
        }
    }
}

/// Whether `c` was typed as a character: Ctrl or Meta makes it a command rather than a query, so Ctrl+S never walks to the first row starting with "s". Alt is left out: on many layouts it is how a character is typed.
pub(crate) fn is_typed(c: char) -> bool {
    let mods = telar::modifiers();
    !c.is_control() && !mods.is_ctrl && !mods.is_meta
}

/// One row of a list: an action in a menu, or a choice in a select, which an [`option`](crate::option) draws as one.
///
/// Outside any list it still builds, as a plain row that fires its own `on_press`. That is deliberate: the mistake of writing an item somewhere it has no parent is made in markup, and a component that panicked on it would report a markup error as a crash in Rust nobody wrote.
///
/// A call placing `shown:` on a row takes it out of the list while keeping its position, as it does a separator: hidden, it takes no room and the keyboard passes over it, so a row can come and go with what it acts on while its menu stays open.
#[derive(Props)]
pub struct ItemProps<K: Clone + 'static = Unkeyed> {
    /// What the row is named by among the rows of the list, the select or the menu holding it: what its selection, its cursor and what it reports name it by. [`Unkeyed`] (the default) leaves it to the loop it is written in, whose `key` names it, or to where it stands, for a row of a menu whose place cannot change.
    #[props(default)]
    pub key: K,
    /// What the row says, and what a reader, type-ahead and a search field know it by.
    #[props(into)]
    pub label: Reactive<String>,
    /// Other words a list's search field finds the row by, which its label does not say: `"theme"` for "Toggle dark mode". Never shown. Empty (the default) leaves the row found by its label alone.
    #[props(into, default)]
    pub keywords: Reactive<Vec<String>>,
    /// How large the row is drawn: its height, padding, tick, switch and text, as [`ControlSize`] works them out. Written on each row, as the list it is in is sized where that is written: a list's rows are sized by whoever writes them.
    #[props(default)]
    pub size: ControlSize,
    /// Grays the row, takes it out of the keyboard's path, and stops it committing anything.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// What the row's color says: [`Tone::Danger`](telar::Tone::Danger) for what cannot be undone, or another tone, its label, its icons and the wash under the cursor drawn in it. `None` (the default) is the list's own ink.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// What sits before the label, in its ink: an `icon`. Every row of the list keeps the column it stands in once one row has something there, so the labels line up.
    #[props(default)]
    pub leading: Children,
    /// What sits after the label and its hint, in its ink: an `icon`, a `tag`.
    #[props(default)]
    pub trailing: Children,
    /// Makes the row a toggle bound to this state, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a commit flips, drawn as a tick at its start while on: for a menu of toggles, where the row is a *state* rather than an action. Every row of the list keeps the tick's column once one row has one, because a column that appeared with the first tick would shift every label beside it. `None` with an `on_toggle` is a toggle that keeps its own state, starting off.
    #[props(some, into, default)]
    pub selected: Option<Binding<bool>>,
    /// Makes the row a toggle too, and fires with the new state on every commit that changes it.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(bool)>>,
    /// Makes the toggle one of a set of choices only one of which is on — a mode, a size — each bound to one value's [`is`](telar::RwSignal::is) (`selected:(theme.is(Theme::Dark))`): a commit turns it on rather than flipping it, and a reader is told it is one of a set.
    #[props(default, excludes(switch))]
    pub radio: bool,
    /// Draws the toggle as a switch at the end of the row instead of a tick at its start — for a setting that is on or off rather than an action, where a tick's column would indent every label of the panel. The row does not claim the tick column, is announced as a checkbox of the menu, and keeps one name whether it is on or off. Unlike every other row, committing it (click, Enter or Space) leaves a menu open, because a setting is changed and looked at, not chosen; Escape and a press outside still close it. Without `selected` or `on_toggle` it keeps its own state, starting off.
    #[props(default)]
    pub switch: bool,
    /// Trailing text, quiet: a count, a units suffix, the value a setting holds.
    #[props(some, into, default)]
    pub hint: Option<Reactive<String>>,
    /// The keys that run the row's command without the menu, written portably as [`KeySequence`] reads them (`"Mod+Z"`, `"Mod+K S"`) and shown trailing, quiet, as the platform writes it: `⌘Z` on a Mac, `Ctrl+Z` elsewhere. Only shown: the application binds the keys itself.
    #[props(some, into, default)]
    pub shortcut: Option<KeySequence>,
    /// Fired when the row is committed, on top of whatever the enclosing list does with the index.
    #[props(some, default)]
    pub on_press: Option<Handler>,
}

impl<K: Clone + 'static> ItemProps<K> {
    /// The same props without their key: what a host that names its rows itself draws a row from.
    pub(crate) fn unkeyed(self) -> ItemProps {
        let Self {
            key: _,
            label,
            keywords,
            size,
            disabled,
            tone,
            leading,
            trailing,
            selected,
            on_toggle,
            radio,
            switch,
            hint,
            shortcut,
            on_press,
        } = self;
        ItemProps {
            key: Unkeyed,
            label,
            keywords,
            size,
            disabled,
            tone,
            leading,
            trailing,
            selected,
            on_toggle,
            radio,
            switch,
            hint,
            shortcut,
            on_press,
        }
    }
}

/// What a row tells a reader beyond being a row of its list.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Mark {
    None,
    Tick,
    Choice,
}

/// One row of a list: its content, and what a commit on it does.
pub fn item<K: Clone + 'static>(props: ItemProps<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(claimed_item(props)?.0)
}

/// An [`item`], and the index it claimed in the list it is in: `None` outside any list.
pub(crate) fn claimed_item<K: Clone + 'static>(
    props: ItemProps<K>,
) -> Result<(Box<dyn LayoutItem>, Option<usize>), LayoutError> {
    let ItemProps {
        key: _,
        label,
        keywords,
        size,
        disabled,
        selected,
        on_toggle,
        radio,
        switch,
        hint,
        shortcut,
        on_press,
        tone,
        leading,
        trailing,
    } = props;
    let tone = toned(tone);
    let list = use_context::<ListContext>();
    let index = list.as_ref().map(|ctx| {
        let disabled = disabled.clone();
        ctx.claim(
            Reactive::of(move || !disabled.get()),
            label.clone(),
            keywords,
        )
    });

    let toggle = shared::toggle_state(&selected, &on_toggle)
        .or_else(|| switch.then(|| signal(false).into()));
    let ticked = toggle.clone().filter(|_| !switch);
    let mark = match (&toggle, radio) {
        (None, _) => Mark::None,
        (Some(_), false) => Mark::Tick,
        (Some(_), true) => Mark::Choice,
    };
    let tick = match &ticked {
        Some(on) => {
            if let Some(ctx) = &list {
                ctx.claim_tick();
            }
            let on = on.clone();
            Some(shared::mark(
                size,
                || shared::Mark::Check,
                move |text| match on.get() {
                    true => text.color,
                    false => Color::TRANSPARENT.into(),
                },
            )?)
        }
        None => None,
    };
    let ink = Ink {
        list: list.clone(),
        disabled: disabled.clone(),
        tone,
    };
    let mut content = vec![
        tick_column(size, &list, tick, ticked.is_some())?,
        leading_column(size, &list, &leading)?,
        box_item(label_text(size, label, ink.clone(), index)?),
    ];
    if let Some(hint) = hint {
        content.push(box_item(hint_text(size, hint, &list)?));
    }
    if let Some(shortcut) = shortcut.clone() {
        let shown = Reactive::of(move || shown_chord(&shortcut));
        content.push(box_item(hint_text(size, shown, &list)?));
    }
    content.extend(trailing.build()?);
    if let Some(on) = toggle.clone().filter(|_| switch) {
        let track = switch_track(
            move || on.get(),
            TrackInk::plain(),
            None,
            move || SwitchSize::row(size),
        )?
        .a11y_hidden();
        content.push(box_item(track));
    }

    let commit = {
        let (list, toggle) = (list.clone(), toggle.clone());
        Handler::from(move || {
            match (&toggle, radio) {
                (Some(on), true) if !on.get() => {
                    on.set(true);
                    if let Some(on_toggle) = &on_toggle {
                        on_toggle.run(true);
                    }
                }
                (Some(on), false) => shared::flip(on, on_toggle.as_ref()),
                _ => {}
            }
            if let (false, Some(ctx), Some(i)) = (switch, &list, index) {
                ctx.pick(i);
            }
            if let Some(on_press) = &on_press {
                on_press.run();
            }
        })
    };
    let row = styled_row(size, index, ink, content)?.on_press(commit.clone());
    // Announced without becoming a Tab stop: the list is driven by arrows from the trigger, so a reader can describe the open panel while Tab keeps treating it as one control.
    let row = match (&list, index) {
        (Some(ctx), Some(i)) => {
            let row = ctx.present(row, i, mark);
            if let Some(focus) = row.focus_id() {
                ctx.attach(i, row.layout_node(), focus, Act::Run(commit));
            }
            row
        }
        _ => row,
    };
    let row = match shortcut.as_ref().and_then(KeySequence::chord).cloned() {
        Some(chord) => row.keyboard_shortcut(move || Some(chord.clone())),
        None => row,
    };
    // The tick is drawn for the eye; a reader hears the state instead, and the row keeps one name whether it is ticked or not.
    let row = match toggle {
        Some(on) => row.toggled(move || on.get()),
        None => row,
    };
    Ok((box_item(row), index))
}

/// A row's box at `size` and its paint in the list it is in — the wash under the cursor, the selection's, the pointer moving the cursor in a menu, the keyboard's ring on the cursor — around `content`, laid start to end.
pub(crate) fn styled_row(
    size: ControlSize,
    index: Option<usize>,
    ink: Ink,
    content: Vec<Box<dyn LayoutItem>>,
) -> Result<StyledContainer, LayoutError> {
    let (list, disabled) = (&ink.list, ink.disabled.clone());
    let row_style = {
        let (list, tone) = (list.clone(), ink.tone.clone());
        move |_r| match (&list, index) {
            (Some(ctx), Some(i)) => ctx.row_style(i, &tone),
            _ => RectStyle::default(),
        }
    };
    let hover_style = {
        let (list, tone) = (list.clone(), ink.tone.clone());
        move |_r| match (&list, index) {
            (Some(ctx), Some(i)) => ctx.hover_style(i, &tone),
            _ => RectStyle::default(),
        }
    };
    let layout = {
        let list = list.clone();
        move || {
            let shown = match (&list, index) {
                (Some(ctx), Some(i)) => ctx.is_shown(i),
                _ => true,
            };
            row_layout(size, look_of(&list)).shown(shown)
        }
    };
    let pointed = {
        let (list, disabled) = (list.clone(), disabled.clone());
        move |now: bool| {
            if let (true, Some(ctx), Some(i)) = (now && !disabled.get(), &list, index) {
                ctx.pointed(i);
            }
        }
    };
    let cursor = {
        let list = list.clone();
        move || match (&list, index) {
            (Some(ctx), Some(i)) => ctx.cursor_ring(i),
            _ => None,
        }
    };
    Ok(StyledContainer::new(layout(), row_style, content)?
        .styled_by(layout)
        .hover_style(hover_style)
        .keyboard_cursor(cursor)
        .on_hover(pointed)
        .disabled(move || disabled.get())
        .declaring(move || match ink.color() {
            Some(color) => Declared::default().with_color(color),
            None => Declared::default(),
        }))
}

/// The column a row's tick stands in: as wide as a tick of the row's `size` wherever a row of the list draws one, and out of the row, gap and all, in a list that has none.
pub(crate) fn tick_column(
    size: ControlSize,
    list: &Option<ListContext>,
    tick: Option<Box<dyn LayoutItem>>,
    own: bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let column = {
        let list = list.clone();
        move || {
            let ticked = own || list.as_ref().is_some_and(ListContext::is_ticked);
            LayoutStyle::row()
                .width(shared::icon_size(size))
                .shown(ticked)
                .flex_shrink(0.0)
                .align_items(AlignItems::CENTER)
                .justify_content(telar::JustifyContent::CENTER)
        }
    };
    let column = Container::new(column(), tick.into_iter().collect())?
        .styled_by(column)
        .a11y_hidden();
    Ok(box_item(column))
}

/// A row's label at the row's `size`, taking the room the row has: in a menu, in its tokens' color, and faint while the row is disabled.
/// The ink a row draws its label and what sits beside it in: faint while it is disabled, its tone's color where it has one, else the list's label color, or the ink it inherits where the list names none.
#[derive(Clone)]
pub(crate) struct Ink {
    pub(crate) list: Option<ListContext>,
    pub(crate) disabled: Reactive<bool>,
    pub(crate) tone: Option<Reactive<Color>>,
}

impl Ink {
    fn color(&self) -> Option<Color> {
        let look = look_of(&self.list);
        match (self.disabled.get(), &self.tone) {
            (true, _) => Some(look.faint.unwrap_or_else(shared::muted)),
            (false, Some(tone)) => Some(tone.get()),
            (false, None) => look.label,
        }
    }
}

/// The color a row's `tone` names, read against the ink of the text around it.
pub(crate) fn toned(tone: Option<Reactive<Tone>>) -> Option<Reactive<Color>> {
    tone.map(|tone| Reactive::of(move || tone.get().color(telar::use_theme_tokens().ink())))
}

/// The column what a row writes in its `leading` stands in: as wide as an icon of the row's `size` wherever a row of the list has something there, and out of the row, gap and all, in a list where none has.
pub(crate) fn leading_column(
    size: ControlSize,
    list: &Option<ListContext>,
    leading: &Children,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let own = leading.is_handed();
    if let (true, Some(ctx)) = (own, list) {
        ctx.claim_leading();
    }
    let column = {
        let list = list.clone();
        move || {
            let led = own || list.as_ref().is_some_and(ListContext::is_led);
            LayoutStyle::row()
                .min_width(shared::icon_size(size))
                .shown(led)
                .flex_shrink(0.0)
                .align_items(AlignItems::CENTER)
                .justify_content(telar::JustifyContent::CENTER)
        }
    };
    let column = Container::new(column(), leading.build()?)?.styled_by(column);
    Ok(box_item(column))
}

/// The label of the row at `index` at the row's `size`, taking the room the row has, in the row's ink; in a list searched by typing, the characters the query matched drawn in the list's color, else the theme's accent.
pub(crate) fn label_text(
    size: ControlSize,
    label: Reactive<String>,
    ink: Ink,
    index: Option<usize>,
) -> Result<Text, LayoutError> {
    let layout = LayoutStyle::new().flex_grow(1.0).min_width(0.0);
    let list = ink.list.clone();
    let style = move |t| {
        let text = shared::control_text(size, t, 1.0).with_text_wrap(TextWrap::NoWrap);
        match ink.color() {
            Some(color) => text.with_color(color),
            None => text,
        }
    };
    let searched = list
        .zip(index)
        .and_then(|(list, index)| Some((list.marks(index)?, list)));
    match searched {
        Some((marks, list)) => Text::spanned_declaring(
            move || label.get(),
            move || marked(marks(), list.mark_color()),
            layout,
            style,
        ),
        None => Text::declaring(move || label.get(), layout, style),
    }
}

/// Trailing text at the row's `size`, quiet: a shortcut, a count, the value a submenu holds.
pub(crate) fn hint_text(
    size: ControlSize,
    hint: Reactive<String>,
    list: &Option<ListContext>,
) -> Result<Text, LayoutError> {
    let list = list.clone();
    Text::declaring(
        move || hint.get(),
        LayoutStyle::new().flex_shrink(0.0),
        move |t| match look_of(&list).faint {
            Some(faint) => shared::control_text(size, t, HINT_RATIO)
                .with_text_wrap(TextWrap::NoWrap)
                .with_color(faint),
            None => shared::quiet(size, t, HINT_RATIO).with_text_wrap(TextWrap::NoWrap),
        },
    )
}

fn look_of(list: &Option<ListContext>) -> RowLook {
    list.as_ref().map_or_else(RowLook::list, ListContext::look)
}

/// Rows of a list that belong together, under a heading that names them.
#[derive(Props)]
pub struct GroupProps {
    /// What the rows have in common: drawn as a quiet heading over them, and what a reader hears the group called. `None` (the default) draws no heading and names nothing, for rows set apart from the ones around them and no more.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// How large the heading is drawn: its text, padding and the columns it lines up with, as [`ControlSize`] works them out, written to match the rows in it.
    #[props(default)]
    pub size: ControlSize,
    /// The rows: [`item`]s, [`submenu`](crate::submenu)s in a menu, and [`option`](crate::option)s in a select.
    #[props(default)]
    pub children: Children,
}

/// Rows of a list that belong together: set apart by a rule from whatever comes before them in the list, under a heading where the group has a `label`, and heard as a group of that name. The heading never takes the keyboard cursor, and the rows are walked as the list's others are. In a list searched by typing, a query matching its `label` finds every row of it, and the group, heading and rule, is hidden while the query finds none of its rows.
pub fn group(props: GroupProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let GroupProps {
        label,
        size,
        children,
    } = props;
    let list = use_context::<ListContext>();
    let start = list.as_ref().map_or(0, ListContext::len);
    let mut parts = Vec::new();
    if start > 0 {
        parts.push(crate::separator(
            crate::SeparatorProps::props().size(size).build(),
        )?);
    }
    if let Some(label) = &label {
        if let Some(ctx) = &list {
            ctx.open_group(label.clone());
        }
        // Heard as the group's name, so not a second time as text.
        parts.push(box_item(heading(size, label.clone(), &list)?.a11y_hidden()));
    }
    parts.extend(children.build()?);
    let held = list.map(|ctx| {
        let span = start..ctx.len();
        ctx.close_group(span.clone(), label.is_some());
        (ctx, span)
    });
    let column = move || match &held {
        Some((ctx, span)) => LayoutStyle::column().shown(ctx.shows_any(span.clone())),
        None => LayoutStyle::column(),
    };
    let column = StyledContainer::new(column(), |_| RectStyle::default(), parts)?.styled_by(column);
    Ok(box_item(match label {
        Some(label) => column
            .role(Role::FieldGroup)
            .a11y_label(move || label.get()),
        None => column,
    }))
}

/// A heading over rows of `size`: quiet text, its start lined up with the labels of the rows of `list`, past the columns they keep for a tick and for what sits before them.
pub(crate) fn heading(
    size: ControlSize,
    label: Reactive<String>,
    list: &Option<ListContext>,
) -> Result<Container, LayoutError> {
    let text = Text::declaring(
        move || label.get(),
        LayoutStyle::new(),
        move |t| shared::quiet(size, t, HEADING_RATIO).with_text_wrap(TextWrap::NoWrap),
    )?;
    let list = list.clone();
    let heading_box =
        move || lined_up(size, &list, LayoutStyle::row()).padding_vertical(shared::gap_xs(size));
    Ok(Container::new(heading_box(), vec![box_item(text)])?.styled_by(heading_box))
}

/// `row` padded at the sides as a row of `size` in `list` is, its start past the columns the rows keep for a tick and for what sits before them, so what it holds lines up with their labels.
fn lined_up(size: ControlSize, list: &Option<ListContext>, row: LayoutStyle) -> LayoutStyle {
    let column = shared::icon_size(size) + shared::gap_md(size);
    let kept = |kept: bool| if kept { column } else { 0.0 };
    let lead = list
        .as_ref()
        .map_or(0.0, |list| kept(list.is_ticked()) + kept(list.is_led()));
    let pad = ListTokens::current().pad_x(size);
    row.align_items(AlignItems::CENTER)
        .padding_start(pad + lead)
        .padding_end(pad)
}

/// What a list searched by typing says in place of its rows while its query finds none of them: `label`, quiet, a row of `size` tall and lined up with the labels the rows would show, and announced as a status as it appears.
pub(crate) fn nothing_found(
    size: ControlSize,
    label: Reactive<String>,
    list: &ListContext,
) -> Result<StyledContainer, LayoutError> {
    let text = Text::declaring(
        move || label.get(),
        LayoutStyle::new(),
        move |t| shared::quiet(size, t, 1.0).with_text_wrap(TextWrap::NoWrap),
    )?;
    let list = Some(list.clone());
    let status =
        move || lined_up(size, &list, LayoutStyle::row()).height(look_of(&list).height(size));
    Ok(
        StyledContainer::new(status(), |_| RectStyle::default(), vec![box_item(text)])?
            .styled_by(status)
            .role(Role::Status),
    )
}

fn row_layout(size: ControlSize, look: RowLook) -> LayoutStyle {
    LayoutStyle::row()
        .align_items(AlignItems::CENTER)
        .height(look.height(size))
        .padding_horizontal(ListTokens::current().pad_x(size))
        .gap(shared::gap_md(size))
}

impl ListContext {
    pub(crate) fn present(
        &self,
        row: StyledContainer,
        index: usize,
        mark: Mark,
    ) -> StyledContainer {
        let highlighted = self.0.highlighted;
        let reach = move || {
            highlighted.set_if_changed(Some(index));
        };
        match self.0.selected.clone() {
            Some(selected) => row
                .presented(Role::Option, reach)
                .toggled(move || selected.get() == Some(index)),
            None => row.presented(
                match mark {
                    Mark::None => Role::MenuItem,
                    Mark::Tick => Role::MenuItemCheckBox,
                    Mark::Choice => Role::MenuItemRadio,
                },
                reach,
            ),
        }
    }

    fn is_selected(&self, index: usize) -> bool {
        self.0
            .selected
            .as_ref()
            .is_some_and(|s| s.get() == Some(index))
    }

    /// The color a row's washes are tinted with: its own tone's, else the list's.
    fn wash_tint<'a>(&'a self, tone: &'a Option<Reactive<Color>>) -> &'a Option<Reactive<Color>> {
        if tone.is_some() { tone } else { &self.0.color }
    }

    fn highlight(&self, tone: &Option<Reactive<Color>>) -> Color {
        match (tone, self.look().highlight) {
            (None, Some(highlight)) => highlight,
            _ => tinted(self.wash_tint(tone), shared::hover_wash()),
        }
    }

    /// The chosen row keeps the selection's wash whatever else is on it, so the cursor or the pointer passing over it never makes it look less chosen than it is.
    fn row_style(&self, index: usize, tone: &Option<Reactive<Color>>) -> RectStyle {
        // The keyboard cursor wears the hover paint on purpose: it says the same thing, and a wash of its own would have the list report two different places at once. The ring it adds while the keyboard shows focus is drawn on the same row.
        if self.is_selected(index) {
            row_paint(Some(tinted(self.wash_tint(tone), shared::held_wash())))
        } else if self.0.highlighted.get() == Some(index) {
            row_paint(Some(self.highlight(tone)))
        } else {
            row_paint(None)
        }
    }

    fn hover_style(&self, index: usize, tone: &Option<Reactive<Color>>) -> RectStyle {
        match self.is_selected(index) {
            true => row_paint(Some(tinted(self.wash_tint(tone), shared::held_wash()))),
            false => row_paint(Some(self.highlight(tone))),
        }
    }
}

#[cfg(test)]
#[path = "list.test.rs"]
mod tests;

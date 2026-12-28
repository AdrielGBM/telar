//! The panels every menu opens, whichever way it was opened: a button dropping it (`menu`), a gesture asking for it at a point (`context_menu`), or a dialog holding it on its card (`command_menu`). One menu, so a row, a submenu, a key and a token mean the same thing in all three.
//!
//! **What it owns:** the rows' look and the one cursor walking them, the path of submenus open and the panel each one's rows stand in, the keys that move, open and commit, the search field over the rows where its opener asks for one, and the keyboard kept on the deepest panel open. **What it does not own:** the overlay the panels stand in and where the first panel is placed — its opener says both — and what the rows are, which its markup declares: `item`, `separator`, `group` and `submenu`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use telar::{
    Align, Anchored, Binding, Children, CloseRequest, Color, ConsumedKeys, ControlSize,
    DismissRegistration, Handler, Key, LayoutError, LayoutItem, Memo, NamedKey, NodeId, OwnerId,
    Press, PressedBy, Props, Reactive, ReadSignal, Rect, RectStyle, RwSignal, ScrollViewport, Side,
    Tone, VirtualList, box_item, effect,
    focus::{self, FocusId},
    layout_signal, memo, on_cleanup, owner_in_force, signal, untrack, with_owner,
};

use crate::collections::list::list::{ItemProps, ItemToggle, lead_of, tint, tinted};
use crate::collections::list::list_box::{drawn_box, heading_of};
use crate::collections::list::list_heading::list_heading;
use crate::overlays::menu::menu::MenuTokens;
use crate::overlays::menu::menu_row::{MenuRowProps, menu_row};
use crate::shared::collection::{CollectionState, Ends, Mode};
use crate::shared::declared_rows::{
    DeclaredRow, Row, RowCollection, RowId, RowKind, Rows, ShownRow, Unkeyed,
};
use crate::shared::dropdown::Tabbed;
use crate::shared::hover::{HoverGroup, PointerTrail};
use crate::shared::popup::PanelPaint;
use crate::shared::rows::{Overscan, RowKey, RowPlaces};
use crate::shared::search::Searching;
use crate::shared::selection::{RowSelection, Selection};
use crate::shared::sheet::Presentation;
use crate::shared::type_ahead::is_typed;
use crate::shared::{self, Wash};

const OVERSCAN: usize = 4;

/// Where a panel is set, read as it is laid out and drawn.
pub(crate) type Placed = Rc<dyn Fn() -> Anchored>;

/// The keys a menu answers, with whether it took each.
pub(crate) type Keys = Rc<dyn Fn(&Key) -> bool>;

/// One row of a menu, as its markup declared it.
type MenuRow<K> = Rc<Row<K>>;

/// What every panel of one menu, its submenus' included, is drawn and closed with.
pub(crate) struct Config {
    /// Every panel's width where the caller names one; else the tokens'.
    pub(crate) width: Option<f32>,
    /// The box every panel is kept inside, as well as inside the window.
    pub(crate) within: Option<Reactive<Option<NodeId>>>,
    /// Amends every panel's paint.
    pub(crate) style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Tints the rows' washes. `ink` leaves the theme's.
    pub(crate) tone: Reactive<Tone>,
    /// Closes the whole menu: a row committed, Escape on its first panel, a press away.
    pub(crate) close: Handler,
    /// Moves to the menu beside this one in a bar of menus, toward where a line reads on when told `true` and back when told `false`, answering whether there was one: what the arrows along the line do where no submenu opens or shuts. `None` for a menu that stands alone.
    pub(crate) across: Option<Handler<fn(bool) -> bool>>,
    /// What Tab does.
    pub(crate) tab: TabKey,
    /// Where its first panel stands.
    pub(crate) stands: Stands,
}

/// Where the first panel of a menu stands.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Stands {
    /// Over the page: beside what it opened from, or on a sheet while the surface is narrow, and so does each submenu, on a sheet stacked over it.
    OverPage,
    /// On a card of its opener's, as wide as that and as tall as its rows up to `max_height`, past which it scrolls: a command menu's. Its submenus float beside the rows that open them.
    OnCard { max_height: f32 },
}

impl Stands {
    /// Whether the menu's panels stand on a sheet while the surface is narrow.
    pub(crate) fn follows_width(self) -> bool {
        self == Self::OverPage
    }
}

/// What Tab does in an open menu, whose rows are one stop between them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TabKey {
    /// Shuts it with its submenus and moves the keyboard on from what it opened from, Shift+Tab back: a menu dropped over the page.
    MovesOn,
    /// Stays in it, the one stop of the dialog it stands in.
    Stays,
}

impl Config {
    /// The least width of a panel of `size`: the caller's, else the tokens'.
    pub(crate) fn panel_width(&self, size: ControlSize) -> f32 {
        self.width
            .unwrap_or_else(|| MenuTokens::current().width(size))
    }

    /// What every panel but one on a card is painted in.
    pub(crate) fn paint(&self) -> PanelPaint {
        PanelPaint::new(|| MenuTokens::current().radius(), self.style)
    }
}

/// The menu to open: its rows, what committing a keyed one reports, and how its first panel opens.
#[derive(Clone)]
pub(crate) struct Spec<K: RowKey> {
    pub(crate) rows: Rows<K>,
    /// The size of the menu, which its first panel's padding and width are drawn at.
    pub(crate) size: ControlSize,
    /// Fired with the key of a row committed that has one.
    pub(crate) on_activate: Option<Handler<fn(K)>>,
    /// Opens with the cursor on the first row it can take, as a menu opened from the keyboard does.
    pub(crate) seed: bool,
    /// The field its rows are searched with, for a menu searched by typing, which opens with the cursor on its first row and the keyboard in the field.
    pub(crate) search: Option<Searching>,
    /// Receives the first panel's list.
    pub(crate) list: RwSignal<Option<FocusId>>,
    /// Receives the box the first panel holds its rows in: what the pointer heads into from what opened the menu.
    pub(crate) body: RwSignal<Option<NodeId>>,
}

/// One open menu: the rows its markup declares, the one cursor walking them, and the panels open.
pub(crate) struct Menu<K: RowKey> {
    pub(crate) config: Rc<Config>,
    pub(crate) state: CollectionState<MenuRow<K>>,
    on_activate: Option<Handler<fn(K)>>,
    /// The toggles of rows that keep their own state, by row, for as long as the menu is open, each belonging to `owner`.
    kept: RefCell<HashMap<RowId<K>, Binding<bool>>>,
    /// The owner the menu was built under: a row is built again as it scrolls back into view, so a state made under the row would go before the menu does.
    owner: Option<OwnerId>,
    /// The panels open, by level: the first panel at 0, and each submenu's below it.
    panels: RwSignal<Vec<Rc<Panel<K>>>>,
    /// What is typed into the field over the first panel's rows, and what that says, for a menu searched by typing.
    pub(crate) search: Option<(RwSignal<String>, Searching)>,
    /// Whether it opened from the keyboard, on the first row it can take, and so shows focus as it takes it.
    seeded: bool,
    pub(crate) trail: PointerTrail,
}

/// One panel of a menu: the rows it shows, and where they stand.
pub(crate) struct Panel<K: RowKey> {
    /// How many submenus deep it opened: 0 for the first panel.
    pub(crate) level: usize,
    /// The size of the menu or submenu that opened it.
    pub(crate) size: ControlSize,
    /// The rows it shows: a submenu's, or for the first panel those at the top, or every row the menu's query finds.
    pub(crate) rows: Memo<RowCollection<K>>,
    places: RowPlaces,
    /// Whether any of its rows draws a tick, so every row keeps the tick's column and the labels line up.
    pub(crate) ticked: Memo<bool>,
    /// Whether any of its rows has something in its `leading`, so every row keeps that column.
    pub(crate) led: Memo<bool>,
    /// The view its rows scroll in.
    pub(crate) view: RwSignal<Option<ScrollViewport>>,
    /// The control its rows stand in, whose ring the cursor's row wears while it shows focus.
    pub(crate) list: RwSignal<Option<FocusId>>,
    /// The field over its rows, which holds the keyboard for the first panel of a menu searched by typing and wears its own ring while the rows are walked from it.
    pub(crate) field: RwSignal<Option<FocusId>>,
    /// The box it holds its rows in, the same whichever form the panel takes: what a submenu it opens is placed against.
    pub(crate) body: RwSignal<Option<NodeId>>,
    /// The box its paint is painted on now.
    pub(crate) painted: RwSignal<Option<NodeId>>,
    /// Its rows, each a neighbor of the others: a row takes the cursor the moment the pointer reaches it, and no row takes over from a submenu while the pointer heads into it.
    pub(crate) hover: Rc<HoverGroup>,
}

impl<K: RowKey> Panel<K> {
    fn new(
        level: usize,
        size: ControlSize,
        rows: Memo<RowCollection<K>>,
        places: RowPlaces,
        view: RwSignal<Option<ScrollViewport>>,
        list: RwSignal<Option<FocusId>>,
        body: RwSignal<Option<NodeId>>,
    ) -> Rc<Self> {
        let ticked = memo(move || {
            rows.with(|rows| {
                rows.iter()
                    .filter_map(|row| row.item())
                    .any(|item| is_toggle(&item) && item.toggle != ItemToggle::Switch)
            })
        });
        let led = memo(move || {
            rows.with(|rows| {
                rows.iter()
                    .filter(|row| row.kind.is_stop())
                    .filter_map(|row| row.item())
                    .any(|item| item.leading.is_handed())
            })
        });
        Rc::new(Self {
            level,
            size,
            rows,
            places,
            ticked,
            led,
            view,
            list,
            field: signal(None),
            body,
            painted: signal(None),
            hover: HoverGroup::inside_open(),
        })
    }

    /// How far past a row's padding the labels of rows of `size` start: past the columns kept for a tick and for what sits before the label.
    pub(crate) fn lead(&self, size: ControlSize) -> f32 {
        lead_of(
            size,
            usize::from(self.ticked.get()) + usize::from(self.led.get()),
        )
    }

    /// What holds the keyboard while the panel is the deepest open: its search field, else its list.
    fn keyboard(&self) -> Option<FocusId> {
        self.field.get().or_else(|| self.list.get())
    }
}

/// Whether a row committed flips a state: one bound to `selected`, or one that tells `on_toggle`, or a switch.
fn is_toggle(item: &ItemProps) -> bool {
    item.selected.is_some() || item.on_toggle.is_some() || item.toggle == ItemToggle::Switch
}

/// Rows standing in the scroll `view` receives, of a panel of `size`.
fn places_in(view: RwSignal<Option<ScrollViewport>>, size: ControlSize) -> RowPlaces {
    RowPlaces::awaiting(view, size, MenuTokens::current().row_height(size), false)
}

impl<K: RowKey> Menu<K> {
    /// Opens the menu `spec` describes, drawn and closed as `config` says, its first panel yet to be built.
    pub(crate) fn open(spec: Spec<K>, config: Rc<Config>) -> Result<Rc<Self>, LayoutError> {
        let Spec {
            rows,
            size,
            on_activate,
            seed,
            search,
            list,
            body,
        } = spec;
        let declared = rows.declared(Mode::Activating);
        untrack(|| declared.get())?;
        let entries = move || {
            declared
                .get()
                .unwrap_or_else(|refused| panic!("{}", LayoutError::from(refused)))
        };
        let search = search.map(|searching| (signal(String::new()), searching));
        let view = signal(None);
        let places = places_in(view, size);
        let state = CollectionState::new(
            entries,
            RowSelection::new(Selection::own()),
            |_| true,
            places.clone(),
            None,
        );
        let state = match &search {
            Some((query, _)) => state.searched(*query, |rows, query| rows.search(query)),
            None => state,
        };
        let top = state.shown(
            |rows| rows.children_of(None),
            |rows, found| rows.found_view(found),
        );
        let root = Panel::new(0, size, top, places, view, list, body);
        let menu = Rc::new(Self {
            config,
            state,
            on_activate,
            kept: RefCell::default(),
            owner: owner_in_force(),
            panels: signal(vec![root]),
            search,
            seeded: seed,
            trail: PointerTrail::from_here(),
        });
        menu.stack_submenus();
        Ok(menu)
    }

    /// Its first panel.
    pub(crate) fn root(&self) -> Rc<Panel<K>> {
        self.panel_at(0)
            .expect("a menu has its first panel for as long as it is open")
    }

    /// The panel open at `level` now, read without subscribing.
    fn panel_at(&self, level: usize) -> Option<Rc<Panel<K>>> {
        self.panels.peek_with(|panels| panels.get(level).cloned())
    }

    /// Takes the keyboard once the first panel is built, with its ring when the keyboard opened the menu, and keeps it on the deepest panel open while it stays in the boxes `within` reads, those the menu's panels stand in.
    pub(crate) fn keep_keyboard(
        self: &Rc<Self>,
        within: impl Fn() -> Option<Vec<NodeId>> + 'static,
    ) {
        let menu = self.clone();
        let taken = Cell::new(false);
        effect(move || {
            // The panel the open path ends at, so a menu taken down with a submenu open does not take the keyboard back as its panels go one by one.
            let deepest = menu.state.open_path().len();
            let deepest = menu.panels.with(|panels| panels.get(deepest)?.keyboard());
            let (Some(keyboard), Some(within)) = (deepest, within()) else {
                return;
            };
            // Focus is within the boxes round a control as it takes the keyboard, so a list still to be hung in the menu waits.
            let hung = focus::use_node_of(keyboard)
                .is_some_and(|list| within.iter().any(|node| telar::use_inside(list, *node)));
            if !hung {
                return;
            }
            if !taken.replace(true) {
                match menu.seeded {
                    true => focus::request(keyboard),
                    false => focus::pass_to(keyboard),
                }
            }
            if within.iter().any(|node| focus::left_within(*node)) {
                focus::pass_to(keyboard);
            }
        });
    }

    /// How the menu's panels stand now, read reactively.
    pub(crate) fn presentation(&self) -> Presentation {
        match self.config.stands.follows_width() {
            true => Presentation::now(),
            false => Presentation::Floating,
        }
    }

    /// The keys the menu answers, wherever the keyboard is in it.
    pub(crate) fn keys(self: &Rc<Self>) -> Keys {
        let menu = self.clone();
        Rc::new(move |key| menu.on_key(key))
    }

    /// The rows of the panel at `level` now, read without subscribing.
    fn rows_at(&self, level: usize) -> Option<RowCollection<K>> {
        let panel = self.panel_at(level)?;
        Some(untrack(|| panel.rows.get()))
    }

    /// The way the menu reads: that of the place it is declared, which its panels inherit.
    fn direction(&self) -> telar::Direction {
        self.panels
            .peek_with(|panels| {
                panels
                    .iter()
                    .find_map(|panel| focus::node_of(panel.list.peek()?))
            })
            .map_or_else(telar::use_direction, telar::use_direction_at)
    }

    fn on_key(self: &Rc<Self>, key: &Key) -> bool {
        if *key == Key::Named(NamedKey::Tab) {
            return self.on_tab();
        }
        if shared::walk_chord(key, telar::modifiers()) {
            return false;
        }
        let level = self.state.open_path_now().len();
        let Some(rows) = self.rows_at(level) else {
            return false;
        };
        let at = self
            .state
            .cursor()
            .and_then(|cursor| rows.position(&cursor));
        let typing_ahead = self.state.query().is_none();
        let arrows = Arrows::reading(self.direction());
        let target = match key {
            Key::Named(NamedKey::ArrowDown) => rows.step(at, true, Ends::Wrap),
            Key::Named(NamedKey::ArrowUp) => rows.step(at, false, Ends::Wrap),
            Key::Named(NamedKey::Home) => rows.first(),
            Key::Named(NamedKey::End) => rows.last(),
            key if *key == arrows.on => {
                return match at.map(|i| &rows[i]) {
                    Some(row) if row.kind == RowKind::Branch && !row.disabled => {
                        self.open_from_keyboard(level, &row.id);
                        true
                    }
                    _ => self.across(true),
                };
            }
            key if *key == arrows.back => {
                return self.state.close_branch().is_some() || self.across(false);
            }
            Key::Named(NamedKey::Escape) => {
                if self.state.close_branch().is_none() {
                    self.config.close.run();
                }
                return true;
            }
            Key::Named(NamedKey::Space) if typing_ahead && self.state.is_searching() => {
                self.state.sought(' ', &rows, at)
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = at {
                    self.press_with_key(level, &rows[i], ConsumedKeys::ENTER);
                }
                return true;
            }
            Key::Named(NamedKey::Space) if typing_ahead => {
                if let Some(i) = at {
                    self.press_with_key(level, &rows[i], ConsumedKeys::SPACE);
                }
                return true;
            }
            Key::Char(c) if typing_ahead && is_typed(*c) => self.state.sought(*c, &rows, at),
            _ => return false,
        };
        if let Some(i) = target {
            self.state.put_cursor(&rows[i].id);
        }
        true
    }

    fn on_tab(&self) -> bool {
        match self.config.tab {
            TabKey::MovesOn => {
                self.config.close.run();
                Tabbed::pressed().go_on();
                true
            }
            TabKey::Stays => false,
        }
    }

    /// Moves to the menu beside this one in its bar, as [`Config::across`] says.
    fn across(&self, forward: bool) -> bool {
        self.config
            .across
            .as_ref()
            .is_some_and(|across| across.run(forward))
    }

    /// Puts the cursor on the first row of `panel` it can take.
    fn seed(&self, panel: &Panel<K>) {
        let rows = untrack(|| panel.rows.get());
        if let Some(first) = rows.first() {
            self.state.put_cursor(&rows[first].id);
        }
    }

    /// Puts the cursor on the first row the query finds each time it changes, every submenu shut, so a menu narrowed by typing always leads with its first match.
    fn follow(self: &Rc<Self>, query: RwSignal<String>) {
        let menu = self.clone();
        effect(move || {
            query.with(|_| ());
            untrack(|| {
                menu.state.close_all();
                menu.seed(&menu.root());
            });
        });
    }

    /// Opens the branch `id` from the panel at `level` with the cursor on its first row, as Right, Enter and Space on it do.
    fn open_from_keyboard(&self, level: usize, id: &RowId<K>) {
        self.state.open_branch(level, id);
        let rows = self.state.entries().children_of(Some(id));
        if let Some(first) = rows.first() {
            self.state.put_cursor(&rows[first].id);
        }
    }

    /// What the activation key `key` does to `row` of the panel at `level`, the cursor's: a branch opens with the cursor on its first row, as Right does, and any other row is pressed through its control, as a tap and a reader press it, Space only on a row that keeps it.
    fn press_with_key(&self, level: usize, row: &Row<K>, key: ConsumedKeys) {
        match row.kind {
            RowKind::Branch if !row.disabled => self.open_from_keyboard(level, &row.id),
            RowKind::Item => {
                if let Some(control) = self.state.built().get(&row.id) {
                    focus::press_with_key(control, key);
                }
            }
            RowKind::Branch | RowKind::Heading | RowKind::Rule => {}
        }
    }

    /// Commits the row `id` of the panel at `level`, as a press on it by `by` does, and the keys through it: a branch opens; any other row flips the state it is bound to, then, but for a switch, closes the whole menu and reports its key, then runs its own `on_press`. A disabled row does nothing.
    pub(crate) fn commit(&self, level: usize, id: &RowId<K>, by: PressedBy) {
        let entries = self.state.entries();
        let Some(row) = entries.iter().find(|row| &row.id == id) else {
            return;
        };
        if row.disabled {
            return;
        }
        match row.kind {
            RowKind::Branch => self.state.open_branch(level, id),
            RowKind::Item => self.run(row, by),
            RowKind::Heading | RowKind::Rule => {}
        }
    }

    fn run(&self, row: &Row<K>, by: PressedBy) {
        let Some(item) = row.item() else {
            return;
        };
        match (self.toggle_of(&row.id, &item), item.toggle) {
            (Some(on), ItemToggle::Radio) if !on.get() => {
                on.set(true);
                if let Some(on_toggle) = &item.on_toggle {
                    on_toggle.run(true);
                }
            }
            (Some(_), ItemToggle::Radio) | (None, _) => {}
            (Some(on), _) => shared::flip(&on, item.on_toggle.as_ref()),
        }
        if item.toggle != ItemToggle::Switch {
            self.config.close.run();
            if let (Some(on_activate), RowId::Keyed(key)) = (&self.on_activate, &row.id) {
                on_activate.run(key.clone());
            }
        }
        if let Some(on_press) = &item.on_press {
            on_press.run(Press {
                opens: None,
                count: None,
                by,
            });
        }
    }

    /// The state the row `id` flips: what its `selected` binds, else, for a row that tells `on_toggle` or a switch, one it keeps while the menu is open, starting off.
    pub(crate) fn toggle_of(&self, id: &RowId<K>, item: &ItemProps) -> Option<Binding<bool>> {
        if let Some(selected) = &item.selected {
            return Some(*selected);
        }
        is_toggle(item).then(|| {
            *self
                .kept
                .borrow_mut()
                .entry(id.clone())
                .or_insert_with(|| with_owner(self.owner, || signal(false).into()))
        })
    }

    /// The row `panel` points a reader at, by id, subscribing the caller: the cursor's, in the deepest panel open, and in a panel a submenu opened from, the row that opened it.
    fn pointed_id(&self, panel: &Panel<K>) -> Option<RowId<K>> {
        let rows = panel.rows.get();
        let index = match self.state.open_path().get(panel.level) {
            Some(branch) => rows.position(branch),
            None => self.state.cursor_in(&rows),
        };
        index.map(|index| rows[index].id.clone())
    }

    /// The control of the row `panel` points a reader at, while it is built, read reactively.
    pub(crate) fn pointed(&self, panel: &Panel<K>) -> Option<FocusId> {
        self.state.built().get(&self.pointed_id(panel)?)
    }

    /// The rows of `panel`, windowed in its view: only those on screen built, and the row it points a reader at wherever the view is.
    fn rows(self: &Rc<Self>, panel: &Rc<Panel<K>>) -> Result<VirtualList, LayoutError> {
        let source = {
            let (menu, panel) = (self.clone(), panel.clone());
            move || panel.rows.get().shown_for(menu.state.query_text())
        };
        let pointed = {
            let (menu, panel) = (self.clone(), panel.clone());
            move || {
                let id = menu.pointed_id(&panel)?;
                let query = menu.state.query_text();
                (panel.rows).with(|rows| Some(rows[rows.position(&id)?].built_under(query)))
            }
        };
        let (menu, built) = (self.clone(), panel.clone());
        panel.places.clone().list(
            Overscan::Rows(OVERSCAN),
            source,
            ShownRow::key,
            ShownRow::group,
            move |shown| menu.row(&built, shown),
            pointed,
        )
    }

    /// The row of `panel` that `shown` reads: a command for an item or a branch; a group's heading, lined up with the labels, which a reader hears as the name of the group around the rows instead; and for a rule the rule its markup builds, shown only where it divides rows.
    fn row(
        self: &Rc<Self>,
        panel: &Rc<Panel<K>>,
        shown: ReadSignal<ShownRow<K>>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let row = shown.peek().row;
        match row.kind {
            RowKind::Item | RowKind::Branch => menu_row(
                MenuRowProps::props()
                    .menu(self.clone())
                    .panel(panel.clone())
                    .row(shown)
                    .build(),
            ),
            RowKind::Heading => {
                let size = row.item().map_or(panel.size, |item| item.size);
                let panel = panel.clone();
                list_heading(heading_of(shown, size, move || panel.lead(size)))
            }
            RowKind::Rule => Ok(box_item(drawn_box(shown, row.build()?)?)),
        }
    }

    /// The ranges of the label of the row `id` the query matched, while the menu is searched by typing.
    pub(crate) fn marks(&self, id: &RowId<K>) -> Vec<std::ops::Range<usize>> {
        let entries = self.state.entries();
        self.state
            .found()
            .unwrap_or_default()
            .into_iter()
            .find(|found| entries.get(found.index).is_some_and(|row| &row.id == id))
            .map(|found| found.ranges)
            .unwrap_or_default()
    }

    /// Whether a list the rows stand in shows focus, which is when the cursor's row wears the ring: while the search field keeps the keyboard instead, the row wears only its highlight.
    pub(crate) fn shows_focus(&self) -> bool {
        self.panels.with(|panels| {
            panels
                .iter()
                .any(|panel| panel.list.get().is_some_and(focus::is_focus_visible))
        })
    }

    /// The wash behind a row under the cursor or the pointer: the theme's hover wash, tinted by the row's `tone`, or else the menu's, where either is not `ink`.
    pub(crate) fn highlight(&self, tone: &Reactive<Tone>) -> Color {
        match tint(tone) {
            Some(color) => Wash::Hover.tint(color),
            None => tinted(&self.config.tone, Wash::Hover),
        }
    }

    /// The labels of the submenus `row` stands in, outermost first, each followed by the mark that leads into the next, for a row the first panel shows out of its submenu because the query found it there.
    pub(crate) fn path_of(&self, row: &Row<K>) -> String {
        let entries = self.state.entries();
        let mut labels = Vec::new();
        let mut parent = row.parent.as_ref();
        while let Some(branch) = parent.and_then(|id| entries.iter().find(|row| &row.id == id)) {
            labels.push(branch.text.clone());
            parent = branch.parent.as_ref();
        }
        labels.reverse();
        labels
            .into_iter()
            .map(|label| format!("{label} ›"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The panel at `level` the branch `branch` opens, open until what builds it is dropped.
    pub(crate) fn submenu(self: &Rc<Self>, level: usize, branch: &RowId<K>) -> Rc<Panel<K>> {
        let size = untrack(|| {
            self.state
                .entries()
                .iter()
                .find(|row| &row.id == branch)
                .and_then(|row| row.item())
                .map_or_else(ControlSize::default, |item| item.size)
        });
        let rows = {
            let (menu, branch) = (self.clone(), branch.clone());
            memo(move || menu.state.entries().children_of(Some(&branch)))
        };
        let view = signal(None);
        let panel = Panel::new(
            level,
            size,
            rows,
            places_in(view, size),
            view,
            signal(None),
            signal(None),
        );
        self.panels.update(|panels| {
            panels.truncate(level);
            panels.push(panel.clone());
        });
        let (menu, held) = (self.clone(), panel.clone());
        on_cleanup(move || {
            let open = menu.panels.is_alive()
                && menu.panels.peek_with(|panels| {
                    panels
                        .get(level)
                        .is_some_and(|panel| Rc::ptr_eq(panel, &held))
                });
            if open {
                menu.panels.update(|panels| panels.truncate(level));
            }
        });
        panel
    }

    /// The panel of the submenu the branch `branch` of the panel at `level` has open, once it is built; `None` while it opens none.
    pub(crate) fn submenu_of(&self, level: usize, branch: &RowId<K>) -> Option<NodeId> {
        if self.state.open_path_now().get(level) != Some(branch) {
            return None;
        }
        self.panel_at(level + 1)?.body.peek()
    }

    /// The list of the submenu the branch `branch` of the panel at `level` has open, read reactively: what the branch controls, and so what names it; `None` while it opens none.
    pub(crate) fn submenu_list(&self, level: usize, branch: &RowId<K>) -> Option<FocusId> {
        if self.state.open_path().get(level) != Some(branch) {
            return None;
        }
        self.panels.with(|panels| panels.get(level + 1)?.list.get())
    }

    /// Where the panel the branch `branch` opens at `level` stands: beside the panel the branch is in, level with the branch's row, on whichever side has the room. Flush against that panel, so the pointer crosses no gap that belongs to neither on its way in.
    pub(crate) fn beside(&self, level: usize, branch: &RowId<K>, size: ControlSize) -> Placed {
        let row = untrack(|| self.state.built().get(branch))
            .and_then(focus::node_of)
            .and_then(|node| Some((node, layout_signal(node)?)));
        let parent = self
            .panel_at(level - 1)
            .expect("a submenu opens from a panel that is built");
        let (view, body) = (parent.view.peek(), parent.body.peek());
        let body = body.and_then(|node| Some((node, layout_signal(node)?)));
        let config = self.config.clone();
        let padding = memo(move || MenuTokens::current().pad(size));
        Rc::new(move || {
            let padding = padding.get();
            if let Some(view) = &view {
                view.offset().1.get();
            }
            let drawn = |(node, laid): &(NodeId, ReadSignal<Rect>)| telar::anchor_rect(*node, laid);
            let (side, row) = (body.as_ref().map(drawn), row.as_ref().map(drawn));
            let (side, row) = match (side, row) {
                (Some(side), Some(row)) => (side, row),
                (Some(only), None) | (None, Some(only)) => (only, only),
                (None, None) => (Rect::new(0.0, 0.0, 0.0, 0.0), Rect::new(0.0, 0.0, 0.0, 0.0)),
            };
            // Its own padding above the row, so its first row lines up with the one it opened from.
            let anchor = Rect::new(side.x, row.y - padding, side.width, row.height);
            Anchored::new(anchor, Side::End)
                .align(Align::Start)
                .within(config.within.as_ref().and_then(Reactive::get))
        })
    }

    /// Puts each submenu open on the dismiss stack while it is, so Escape and Back close the deepest one first, as they close whatever opened last, and leave the panel it hangs from open.
    fn stack_submenus(self: &Rc<Self>) {
        let held: RefCell<Vec<DismissRegistration>> = RefCell::default();
        let menu = self.clone();
        effect(move || {
            let depth = menu.state.open_path().len();
            let mut held = held.borrow_mut();
            held.truncate(depth);
            while held.len() < depth {
                let menu = menu.clone();
                held.push(DismissRegistration::new(move |_: CloseRequest| {
                    menu.state.close_branch();
                }));
            }
        });
    }
}

/// The arrows that open a submenu and close it again: toward where a line reads on and back, so they swap where the menu is declared in a place written right to left, and stay put when a submenu opens on its other side for want of room.
#[derive(Clone)]
struct Arrows {
    on: Key,
    back: Key,
}

impl Arrows {
    fn reading(direction: telar::Direction) -> Self {
        let (right, left) = (
            Key::Named(NamedKey::ArrowRight),
            Key::Named(NamedKey::ArrowLeft),
        );
        match direction {
            telar::Direction::Ltr => Self {
                on: right,
                back: left,
            },
            telar::Direction::Rtl => Self {
                on: left,
                back: right,
            },
        }
    }
}

/// How much of the surface the layer a menu's panels stand in spreads over.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spread {
    /// All of it, as a modal overlay's content does.
    Surface,
    /// Only the panels, the layer letting the pointer through around them: a modeless overlay takes a press on its own boxes, and a layer over the whole surface would take every one, the page's included.
    Panels,
}

/// What [`menu_rows`] draws.
#[derive(Props)]
pub(crate) struct MenuRowsProps<K: RowKey> {
    /// The menu open.
    pub menu: Rc<Menu<K>>,
    /// The panel whose rows they are.
    pub panel: Rc<Panel<K>>,
}

/// The rows of a panel of a menu, windowed in the scroll they are built in, the cursor put on the first as the menu opens where it is. Built in Rust, since no loop of a view holds its rows in groups.
pub(crate) fn menu_rows<K: RowKey>(
    props: MenuRowsProps<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let MenuRowsProps { menu, panel } = props;
    let rows = menu.rows(&panel)?;
    if panel.level == 0 {
        match &menu.search {
            Some((query, _)) => menu.follow(*query),
            None if menu.seeded => menu.seed(&panel),
            None => {}
        }
    }
    Ok(box_item(rows))
}

/// A row of a menu that opens another panel beside it, whose rows are this one's children.
#[derive(Props)]
#[props(former(hint = detail, on_select = "write `on_activate:` on the menu it is in"))]
pub struct SubmenuProps<K: RowKey, N: Clone + 'static = Unkeyed> {
    /// What the row is named by among the menu's rows, a `K` as an item's `key:` is: what the cursor and the path of submenus open name it by, so one written under an `if` or a `match` keeps its name as the rows before it change. [`Unkeyed`] (the default) leaves it to the loop it is written in, whose `key` names it, or to where it stands, for a row whose place cannot change.
    #[props(default, retypes)]
    pub key: N,
    /// What the row says, and what a reader, type-ahead and a search field know it by.
    #[props(into)]
    pub label: Reactive<String>,
    /// What sits before the label, in its ink: an `icon`, kept in the column the panel's other rows keep for theirs.
    #[props(default)]
    pub leading: Children,
    /// How large the row and the panel it opens are drawn: the row as an [`item`](crate::item) of this size, and the panel's padding and width, as [`ControlSize`] works them out. The panel's rows are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// Quiet text before the mark that says it opens: the value its rows choose between, as it stands.
    #[props(some, into, default)]
    pub detail: Option<Reactive<String>>,
    /// Grays the row and keeps it shut: there, and unavailable.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// The rows of the panel it opens, keyed by a `K` as the menu's others are.
    #[props(default)]
    pub children: Rows<K>,
}

/// A row that opens another panel beside it: pointed at for [`HoverTokens::submenu_delay`](crate::HoverTokens::submenu_delay), pressed, or reached with the rightward arrow, Enter or Space; and shut again with the leftward arrow or Escape. The pointer crossing the rows between it and its panel on the way in leaves the panel open, as [`HoverTokens::close_delay`](crate::HoverTokens::close_delay) times it; a row it stops on takes over once that is over. Belongs inside a `menu`, a `context_menu` or a `command_menu`, which lists it from its props and draws it, so it is never built where it is written, and it does not compile anywhere else.
pub fn submenu<K: RowKey, N: Clone + 'static>(
    _: SubmenuProps<K, N>,
) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

#[cfg(test)]
#[path = "menu_panel.test.rs"]
mod tests;

//! The panels every menu opens, whichever way it was opened: a button dropping it (`menu`), a gesture asking for it at a point (`context_menu`), or a dialog holding it on its card (`command_menu`). One menu, so a row, a submenu, a key and a token mean the same thing in all three.
//!
//! **What it owns:** the rows' look and the one cursor walking them, the path of submenus open and the panel each one's rows stand in, the keys that move, open and commit, the search field over the rows where its opener asks for one, and the keyboard kept on the deepest panel open. **What it does not own:** the overlay the panels stand in and where the first panel is placed — its opener says both — and what the rows are, which its markup declares: `item`, `separator`, `group` and `submenu`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use telar::{
    Accessible, Align, AlignItems, Anchored, Binding, Border, Children, CloseRequest, Color,
    ConsumedKeys, Container, ControlSize, Declared, DismissRegistration, Handler, HasPopup, Key,
    KeySequence, LayoutError, LayoutItem, LayoutStyle, Memo, NamedKey, NodeId, OwnerId, Paint,
    Press, PressedBy, Props, Reactive, ReactiveList, ReadSignal, Rect, RectStyle, RwSignal,
    ScrollViewport, ShapeStyle, Side, StyledContainer, Text, TextWrap, Tone, VirtualList,
    amend_surface, box_item, effect,
    focus::{self, FocusId, Role},
    layout_signal, memo, on_cleanup, owner_in_force, signal, untrack, with_owner,
};

use crate::collections::list::list::{
    DETAIL_RATIO, ItemProps, ItemToggle, ListTokens, heading, lead_of, tint, tinted,
};
use crate::collections::list::list_box::{drawn_box, marked, place, said};
use crate::controls::switch::switch_track::{SwitchSize, SwitchTrackProps, switch_track};
use crate::overlays::menu::menu::MenuTokens;
use crate::shared::collection::{CollectionState, Ends, Mode};
use crate::shared::declared_rows::{
    DeclaredRow, Row, RowCollection, RowId, RowKind, Rows, ShownRow, Unkeyed,
};
use crate::shared::dropdown::Tabbed;
use crate::shared::hover::{HoverGroup, HoverIntent, HoverTokens, PointerTrail};
use crate::shared::popup;
use crate::shared::rows::{Overscan, RowKey, RowPlaces, cursor_ring};
use crate::shared::search::{self, Searched, Searching};
use crate::shared::selection::{RowSelection, Selection};
use crate::shared::sheet::Presentation;
use crate::shared::shown_chord;
use crate::shared::type_ahead::is_typed;
use crate::shared::{self, Wash};

const OVERSCAN: usize = 4;

/// Where a panel is set, read as it is laid out and drawn.
pub(crate) type Placed = Rc<dyn Fn() -> Anchored>;

/// The keys a menu answers, with whether it took each.
pub(crate) type Keys = Rc<dyn Fn(&Key) -> bool>;

/// What holds the keyboard for the deepest panel open, read reactively: the one the keys go to, and so the one that should hold focus.
type Deepest = Rc<dyn Fn() -> FocusId>;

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
}

/// The menu to open: its rows, what committing a keyed one reports, and where its first panel goes.
pub(crate) struct Spec<K: RowKey> {
    pub(crate) rows: Rows<K>,
    /// The size of the menu, which its first panel's padding and width are drawn at.
    pub(crate) size: ControlSize,
    /// Fired with the key of a row committed that has one.
    pub(crate) on_activate: Option<Handler<fn(K)>>,
    /// Where the first panel stands: floating beside what opens it, or on a card of its caller's.
    pub(crate) place: popup::Place,
    /// Opens with the cursor on the first row it can take, as a menu opened from the keyboard does.
    pub(crate) seed: bool,
    /// The field its rows are searched with, for a menu searched by typing, which opens with the cursor on its first row and the keyboard in the field.
    pub(crate) search: Option<Searching>,
}

/// An open menu, as its opener needs it.
pub(crate) struct Built {
    /// The first panel.
    pub(crate) panel: Box<dyn LayoutItem>,
    /// The panels its submenus open, laid over the menu beside it: inside the row they hang off, they would scroll with the panel and be cut off at its edge.
    pub(crate) layers: Box<dyn LayoutItem>,
    /// The first panel's list.
    pub(crate) list: FocusId,
    /// The box the first panel holds its rows in: what the pointer heads into from what opened the menu.
    pub(crate) body: NodeId,
    /// What holds the keyboard while the first panel is the deepest open: its search field, else its list.
    keyboard: FocusId,
    deepest: Deepest,
    /// Whether the keyboard opened it, which the menu always shows focus for as it takes it.
    from_keyboard: bool,
}

/// One open menu: the rows its markup declares, the one cursor walking them, and the panels open.
struct Menu<K: RowKey> {
    config: Rc<Config>,
    state: CollectionState<MenuRow<K>>,
    on_activate: Option<Handler<fn(K)>>,
    /// The toggles of rows that keep their own state, by row, for as long as the menu is open, each belonging to `owner`.
    kept: RefCell<HashMap<RowId<K>, Binding<bool>>>,
    /// The owner the menu was built under: a row is built again as it scrolls back into view, so a state made under the row would go before the menu does.
    owner: Option<OwnerId>,
    /// The panels built, by level: the first panel's at 0, and each submenu's open below it.
    panels: RefCell<Vec<Rc<Panel<K>>>>,
    /// What holds the keyboard for each panel built, by level.
    keyboards: RwSignal<Vec<FocusId>>,
    /// Every panel's list: the controls the rows stand in, whose ring the cursor's row wears while one of them shows focus. Not the search field, which wears its own ring while it keeps the keyboard and the rows are walked from it.
    lists: RefCell<Vec<FocusId>>,
    /// Whether the menu's first panel stands on a sheet while the surface is narrow, and so does each submenu, on a sheet stacked over it; else every panel floats beside what opened it.
    follows_width: bool,
    trail: PointerTrail,
}

/// One panel of a menu: the rows it shows, and where they stand.
struct Panel<K: RowKey> {
    /// How many submenus deep it opened: 0 for the first panel.
    level: usize,
    /// The size of the menu or submenu that opened it.
    size: ControlSize,
    /// The rows it shows: a submenu's, or for the first panel those at the top, or every row the menu's query finds.
    rows: Memo<RowCollection<K>>,
    places: RowPlaces,
    /// Whether any of its rows draws a tick, so every row keeps the tick's column and the labels line up.
    ticked: Memo<bool>,
    /// Whether any of its rows has something in its `leading`, so every row keeps that column.
    led: Memo<bool>,
    /// The panel itself, once it is built: what a submenu it opens is placed against.
    host: RefCell<Option<Host>>,
    /// Its rows, each a neighbor of the others: a row takes the cursor the moment the pointer reaches it, and no row takes over from a submenu while the pointer heads into it.
    hover: Rc<HoverGroup>,
}

/// Where a panel stands, which a submenu opening from it lines up with.
#[derive(Clone)]
struct Host {
    panel: NodeId,
    rect: ReadSignal<Rect>,
    view: ScrollViewport,
}

impl<K: RowKey> Panel<K> {
    fn new(
        level: usize,
        size: ControlSize,
        rows: Memo<RowCollection<K>>,
        places: RowPlaces,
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
            host: RefCell::new(None),
            hover: HoverGroup::inside_open(),
        })
    }

    /// How far past a row's padding the labels of rows of `size` start: past the columns kept for a tick and for what sits before the label.
    fn lead(&self, size: ControlSize) -> f32 {
        lead_of(
            size,
            usize::from(self.ticked.get()) + usize::from(self.led.get()),
        )
    }
}

/// Whether a row committed flips a state: one bound to `selected`, or one that tells `on_toggle`, or a switch.
fn is_toggle(item: &ItemProps) -> bool {
    item.selected.is_some() || item.on_toggle.is_some() || item.toggle == ItemToggle::Switch
}

/// Opens the menu `spec` describes, drawn and closed as `config` says: its first panel, the layer its submenus open in, and the keys it answers.
pub(crate) fn panel<K: RowKey>(spec: Spec<K>, config: Rc<Config>) -> Result<Built, LayoutError> {
    let Spec {
        rows,
        size,
        on_activate,
        place,
        seed,
        search,
    } = spec;
    let declared = rows.declared(Mode::Activating);
    untrack(|| declared.get())?;
    let entries = move || {
        declared
            .get()
            .unwrap_or_else(|refused| panic!("{}", LayoutError::from(refused)))
    };
    let query = search.as_ref().map(|_| signal(String::new()));
    let floats = !matches!(place, popup::Place::Inline { .. });
    let follows_width = place.follows_width();
    let padding = match floats {
        true => MenuTokens::current().pad(size),
        false => 0.0,
    };
    let controlled = signal(None);
    let field = signal(None);
    let mut made: Option<(Rc<Menu<K>>, Rc<Panel<K>>)> = None;
    let opened = popup::popup(
        popup::Popup {
            place,
            padding,
            size,
            fill: fill(&config),
        },
        |viewport| {
            let places = RowPlaces::measured(
                viewport,
                size,
                MenuTokens::current().row_height(size),
                false,
            );
            let state = CollectionState::new(
                entries,
                RowSelection::new(Selection::own()),
                |_| true,
                places.clone(),
                None,
            );
            let state = match query {
                Some(query) => state.searched(query, |rows, query| rows.search(query)),
                None => state,
            };
            let top = state.shown(
                |rows| rows.children_of(None),
                |rows, found| rows.found_view(found),
            );
            let menu = Rc::new(Menu {
                config: config.clone(),
                state,
                on_activate,
                kept: RefCell::default(),
                owner: owner_in_force(),
                panels: RefCell::default(),
                keyboards: signal(Vec::new()),
                lists: RefCell::default(),
                follows_width,
                trail: PointerTrail::from_here(),
            });
            let root = Panel::new(0, size, top, places);
            menu.panels.borrow_mut().push(root.clone());
            let rows = menu.rows(&root)?;
            let search = match (&search, query) {
                (Some(searching), Some(query)) => Some(search::head(
                    menu.searched(&root, query),
                    searching,
                    size,
                    menu.keys(),
                    controlled,
                    field,
                )?),
                _ => None,
            };
            let content = popup::Content {
                rows: box_item(rows),
                cursor: menu.cursor_node(&root),
                keyboard: popup::Keyboard::Held {
                    pointed: menu.pointed(&root),
                    keys: menu.keys(),
                    stop: menu.deepest_open(0),
                },
                search,
            };
            made = Some((menu, root));
            Ok(content)
        },
        paint(&config, floats),
    )?;
    let (menu, root) = made.expect("a panel builds its content before it returns");
    let panel = opened.panel;
    let body = opened.body;
    root.stand(body, opened.view);

    let list = opened.list;
    controlled.set(Some(list));
    let keyboard = field.peek().unwrap_or(list);
    menu.keyboards.set(vec![keyboard]);
    menu.lists.borrow_mut().push(list);
    match query {
        Some(query) => menu.follow(query),
        None if seed => menu.seed(&root),
        None => {}
    }
    menu.stack_submenus();
    let layers = menu.layers()?;
    let deepest: Deepest = {
        let menu = menu.clone();
        Rc::new(move || {
            menu.keyboards
                .with(|keyboards| keyboards.last().copied().unwrap_or(keyboard))
        })
    };
    Ok(Built {
        panel,
        layers,
        list,
        body,
        keyboard,
        deepest,
        from_keyboard: seed,
    })
}

/// The fill a panel of a menu drawn with `config` in a rect is painted in, the caller's `style` amending it, which the strips at the ends of a long list are drawn in too.
fn fill(config: &Rc<Config>) -> Rc<dyn Fn(Rect) -> Paint> {
    let config = config.clone();
    Rc::new(move |rect| {
        floating(&config, rect)
            .fill
            .unwrap_or_else(|| shared::surface().into())
    })
}

/// A floating panel's paint in `rect`: the theme's surface and edge, then the caller's `style`.
fn floating(config: &Config, rect: Rect) -> RectStyle {
    let panel = RectStyle::filled(shared::surface(), MenuTokens::current().radius())
        .with_border(Border::uniform(shared::border(), shared::border_width()));
    amend_surface(panel, rect, &config.style)
}

/// A panel's paint: the menu's surface and edge where it `floats`, beside what opened it or on a sheet, and nothing where it stands on a card of its caller's.
fn paint(config: &Rc<Config>, floats: bool) -> impl Fn(Rect) -> RectStyle + 'static {
    let config = config.clone();
    move |rect| match floats {
        true => floating(&config, rect),
        false => RectStyle::default(),
    }
}

impl<K: RowKey> Panel<K> {
    /// Records where the panel stands once it is built.
    fn stand(&self, panel: NodeId, view: ScrollViewport) {
        let rect = layout_signal(panel).expect("a panel is registered");
        self.host.replace(Some(Host { panel, rect, view }));
    }
}

impl<K: RowKey> Menu<K> {
    /// How the menu's panels stand now, read reactively.
    fn presentation(&self) -> Presentation {
        match self.follows_width {
            true => Presentation::now(),
            false => Presentation::Floating,
        }
    }

    /// The keys the menu answers, wherever the keyboard is in it.
    fn keys(self: &Rc<Self>) -> Keys {
        let menu = self.clone();
        Rc::new(move |key| menu.on_key(key))
    }

    /// The rows of the panel at `level` now, read without subscribing.
    fn rows_at(&self, level: usize) -> Option<RowCollection<K>> {
        let panel = self.panels.borrow().get(level).cloned()?;
        Some(untrack(|| panel.rows.get()))
    }

    /// The way the menu reads: that of the place it is declared, which its panels inherit.
    fn direction(&self) -> telar::Direction {
        self.lists
            .borrow()
            .iter()
            .find_map(|list| focus::node_of(*list))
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
                let root = menu.panels.borrow().first().cloned();
                if let Some(root) = root {
                    menu.seed(&root);
                }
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
    fn commit(&self, level: usize, id: &RowId<K>, by: PressedBy) {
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
    fn toggle_of(&self, id: &RowId<K>, item: &ItemProps) -> Option<Binding<bool>> {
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

    /// The control of the row `panel` points a reader at, while it is built.
    fn pointed(self: &Rc<Self>, panel: &Rc<Panel<K>>) -> Rc<dyn Fn() -> Option<FocusId>> {
        let (menu, panel) = (self.clone(), panel.clone());
        Rc::new(move || menu.state.built().get(&menu.pointed_id(&panel)?))
    }

    /// Where the row `panel` points a reader at is drawn, while it is built: kept scrolled into view.
    fn cursor_node(self: &Rc<Self>, panel: &Rc<Panel<K>>) -> Rc<dyn Fn() -> Option<NodeId>> {
        let pointed = self.pointed(panel);
        Rc::new(move || focus::node_of(pointed()?))
    }

    /// What the search field over the first panel is handed: the menu's query, whether it finds a row, the row the cursor is on, and the line the labels start at.
    fn searched(self: &Rc<Self>, root: &Rc<Panel<K>>, query: RwSignal<String>) -> Searched {
        let matches = {
            let root = root.clone();
            Rc::new(move || {
                root.rows
                    .with(|rows| rows.iter().any(|row| row.kind.is_stop()))
            })
        };
        let lead = {
            let root = root.clone();
            Rc::new(move || root.lead(root.size))
        };
        Searched {
            query,
            matches,
            pointed: self.pointed(root),
            lead,
            row_height: MenuTokens::current().row_height(root.size),
            loading: Reactive::default_to(|| false),
        }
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
            RowKind::Item | RowKind::Branch => self.command(panel, &row, shown),
            RowKind::Heading => {
                let size = row.item().map_or(panel.size, |item| item.size);
                let lead = {
                    let panel = panel.clone();
                    move || panel.lead(size)
                };
                let heading = heading(size, said(shown), lead)?;
                let held = drawn_box(shown, vec![box_item(heading)])?;
                Ok(box_item(held.a11y_hidden()))
            }
            RowKind::Rule => Ok(box_item(drawn_box(shown, row.build()?)?)),
        }
    }

    /// The ranges of the label of the row `id` the query matched, while the menu is searched by typing.
    fn marks(&self, id: &RowId<K>) -> Vec<std::ops::Range<usize>> {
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
    fn shows_focus(&self) -> bool {
        self.lists
            .borrow()
            .iter()
            .any(|list| focus::is_focus_visible(*list))
    }

    /// The wash behind a row under the cursor or the pointer: the theme's hover wash, tinted by the row's `tone`, or else the menu's, where either is not `ink`.
    fn highlight(&self, tone: &Reactive<Tone>) -> Color {
        match tint(tone) {
            Some(color) => Wash::Hover.tint(color),
            None => tinted(&self.config.tone, Wash::Hover),
        }
    }

    /// The ink a row draws its label and what sits beside it in: the theme's `muted` while it is disabled, its tone's color where that is not `ink`, else the ink it inherits.
    fn ink(&self, disabled: &Reactive<bool>, tone: &Reactive<Tone>) -> Option<Color> {
        match disabled.get() {
            true => Some(shared::muted()),
            false => tint(tone),
        }
    }

    /// A row that runs a command, flips a state or opens a submenu, drawn from what its markup declares.
    fn command(
        self: &Rc<Self>,
        panel: &Rc<Panel<K>>,
        row: &MenuRow<K>,
        shown: ReadSignal<ShownRow<K>>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let item = row.item().ok_or_else(|| {
            LayoutError::Engine(format!(
                "the row \"{}\" of a menu declares nothing a menu draws a row from: write it as an `item` or a `submenu`",
                row.text
            ))
        })?;
        let id = row.id.clone();
        let branch = row.kind == RowKind::Branch;
        let toggle = self.toggle_of(&id, &item);
        let ItemProps {
            label,
            size,
            disabled,
            tone,
            leading,
            trailing,
            toggle: drawn_as,
            detail,
            shortcut,
            ..
        } = item;
        let switch = drawn_as == ItemToggle::Switch;
        let role = match (&toggle, drawn_as) {
            (None, _) => Role::MenuItem,
            (Some(_), ItemToggle::Radio) => Role::MenuItemRadio,
            (Some(_), _) => Role::MenuItemCheckBox,
        };

        let mut content = vec![
            self.tick_column(panel, size, toggle.filter(|_| !switch))?,
            leading_column(panel, size, &leading)?,
        ];
        if panel.level == 0 && row.parent.is_some() {
            let menu = self.clone();
            let path = Reactive::of(move || menu.path_of(&shown.get().row));
            content.push(box_item(Self::quiet_text(size, path)?));
        }
        content.push(box_item(
            self.label_text(size, label, &id, &disabled, &tone)?,
        ));
        if let Some(detail) = detail {
            content.push(box_item(Self::quiet_text(size, detail)?));
        }
        if let Some(shortcut) = shortcut.clone() {
            let shown = Reactive::of(move || shown_chord(&shortcut));
            content.push(box_item(Self::quiet_text(size, shown)?));
        }
        content.extend(trailing.build()?);
        if let Some(on) = toggle.filter(|_| switch) {
            let track = switch_track(
                SwitchTrackProps::props()
                    .on(Reactive::of(move || on.get()))
                    .measures(Reactive::of(move || SwitchSize::row(size)))
                    .build(),
            )?;
            content.push(box_item(telar::Accessible::a11y_hidden(track)));
        }
        if branch {
            content.push(shared::drawn_mark(
                size,
                shared::MarkBeside::Control,
                || shared::Mark::ChevronForward,
                |_| shared::muted().into(),
            )?);
        }

        let row_box = {
            move || {
                LayoutStyle::row()
                    .align(AlignItems::CENTER)
                    .height(MenuTokens::current().row_height(size))
                    .pad_x(ListTokens::current().pad_x(size))
                    .gap(shared::gap_md(size))
            }
        };
        let rest = {
            let (menu, id, tone) = (self.clone(), id.clone(), tone);
            move |_r| {
                let lit =
                    menu.state.is_cursor(&id) || (branch && menu.state.open_path().contains(&id));
                row_paint(lit.then(|| menu.highlight(&tone)))
            }
        };
        let ring = {
            let (menu, id) = (self.clone(), id.clone());
            move || {
                (menu.state.is_cursor(&id) && menu.shows_focus())
                    .then(|| cursor_ring(&menu.config.tone))
            }
        };
        let node: Rc<Cell<Option<NodeId>>> = Rc::default();
        let pointer = {
            let (menu, id, node, level) = (self.clone(), id.clone(), node.clone(), panel.level);
            HoverIntent::new(
                panel.hover.clone(),
                |_: &HoverTokens| Duration::ZERO,
                move || node.get(),
                move || menu.submenu_of(level, &id),
            )
        };
        let rested = pointer.shown_when(move |rested| rested && !disabled.get());
        let pointed = {
            let (menu, id, level) = (self.clone(), id.clone(), panel.level);
            move || {
                untrack(|| {
                    if !rested.get() || !menu.trail.moved() {
                        return;
                    }
                    focus::pointer_took_over();
                    menu.state.put_cursor(&id);
                    // A submenu on a sheet would cover the row the pointer rests on, so there a branch opens only as it is pressed.
                    if menu.presentation() != Presentation::Floating {
                        return;
                    }
                    match branch {
                        true => menu.state.shut_others_from(level, &id),
                        false => menu.state.open_branch(level, &id),
                    }
                });
            }
        };
        effect({
            let pointed = pointed.clone();
            move || {
                if rested.get() {
                    pointed();
                }
            }
        });
        if branch {
            let lingered = pointer.held_for(rested, HoverTokens::submenu_delay);
            let (menu, id, level) = (self.clone(), id.clone(), panel.level);
            effect(move || {
                if !lingered.get() {
                    return;
                }
                untrack(|| {
                    if menu.state.is_cursor(&id) && menu.presentation() == Presentation::Floating {
                        menu.state.open_branch(level, &id);
                    }
                });
            });
        }
        let press = {
            let (menu, id, level) = (self.clone(), id.clone(), panel.level);
            move |press: Press| menu.commit(level, &id, press.by)
        };
        let reach = {
            let (menu, id) = (self.clone(), id.clone());
            move || menu.state.put_cursor(&id)
        };
        let ink = {
            let (menu, disabled, tone) = (self.clone(), disabled, tone);
            move || match menu.ink(&disabled, &tone) {
                Some(color) => Declared::default().with_color(color),
                None => Declared::default(),
            }
        };
        let built = StyledContainer::new(row_box(), rest, content)?
            .styled_by(row_box)
            .keyboard_cursor(ring)
            .on_hover({
                let pointer = pointer.clone();
                move |now| pointer.over_trigger(now)
            })
            .on_pointer_move(move |_x, _y| {
                pointer.moved();
                pointed();
            })
            .disabled(move || disabled.get())
            .declaring(ink)
            .on_press(press)
            // Announced without becoming a Tab stop: the menu is driven by arrows, so a reader can describe the open panel while Tab keeps treating it as one control.
            .presented(role, reach)
            .positioned_by(move || place(shown));
        let built = match shortcut.as_ref().and_then(KeySequence::chord).cloned() {
            Some(chord) => built.keyboard_shortcut(move || Some(chord.clone())),
            None => built,
        };
        // The tick is drawn for the eye; a reader hears the state instead, and the row keeps one name whether it is ticked or not.
        let built = match toggle {
            Some(on) => built.toggled(move || on.get()),
            None => built,
        };
        let built = match branch {
            true => {
                let (menu, id) = (self.clone(), id.clone());
                let (submenus, row, level) = (self.clone(), id.clone(), panel.level);
                built
                    .expanded(move || menu.state.open_path().contains(&id))
                    .has_popup(HasPopup::Menu)
                    .controls(move || submenus.submenu_list(level, &row))
            }
            false => built,
        };
        node.set(Some(built.layout_node()));
        if let Some(focus_id) = built.focus_id() {
            self.state.built().track(id, focus_id);
        }
        Ok(box_item(built))
    }

    /// The labels of the submenus `row` stands in, outermost first, each followed by the mark that leads into the next, for a row the first panel shows out of its submenu because the query found it there.
    fn path_of(&self, row: &Row<K>) -> String {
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

    /// The column a row's tick stands in, holding `ticked`'s tick where the row draws one: as wide as a tick of the row's `size` wherever a row of the panel draws one, and out of the row, gap and all, in a panel that has none.
    fn tick_column(
        &self,
        panel: &Rc<Panel<K>>,
        size: ControlSize,
        ticked: Option<Binding<bool>>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let tick = match ticked {
            Some(on) => vec![shared::drawn_mark_while(
                size,
                shared::MarkBeside::Control,
                move || on.get().then_some(shared::Mark::Check),
                |text| text.color,
            )?],
            None => Vec::new(),
        };
        let ticked = panel.ticked;
        let column = move || {
            LayoutStyle::row()
                .width(shared::icon_size(size))
                .shown(ticked.get())
                .shrink(0.0)
                .align(AlignItems::CENTER)
                .justify(telar::JustifyContent::CENTER)
        };
        let column = Container::new(column(), tick)?
            .styled_by(column)
            .a11y_hidden();
        Ok(box_item(column))
    }

    /// A row's label at its `size`, taking the room the row has, in the row's ink; in a menu searched by typing, the characters the query matched drawn strong in the menu's tone, else, for `ink`, the theme's accent.
    fn label_text(
        self: &Rc<Self>,
        size: ControlSize,
        label: Reactive<String>,
        id: &RowId<K>,
        disabled: &Reactive<bool>,
        tone: &Reactive<Tone>,
    ) -> Result<Text, LayoutError> {
        let layout = LayoutStyle::new().grow(1.0).min_width(0.0);
        let style = {
            let (menu, disabled, tone) = (self.clone(), *disabled, *tone);
            move |t| {
                let text = shared::control_text(size, t, 1.0).with_text_wrap(TextWrap::NoWrap);
                match menu.ink(&disabled, &tone) {
                    Some(color) => text.with_color(color),
                    None => text,
                }
            }
        };
        match self.state.query() {
            Some(_) => {
                let (menu, id) = (self.clone(), id.clone());
                Text::spanned_declaring(
                    move || label.get(),
                    move || {
                        let color = tint(&menu.config.tone).unwrap_or_else(shared::accent);
                        marked(menu.marks(&id), color)
                    },
                    layout,
                    style,
                )
            }
            None => Text::declaring(move || label.get(), layout, style),
        }
    }

    /// Text at a row's `size`, quiet in the theme's `muted` ink: a detail, a shortcut, the path to a row found in a submenu.
    fn quiet_text(size: ControlSize, text: Reactive<String>) -> Result<Text, LayoutError> {
        Text::declaring(
            move || text.get(),
            LayoutStyle::new().shrink(0.0),
            move |t| {
                shared::control_text(size, t, DETAIL_RATIO)
                    .with_text_wrap(TextWrap::NoWrap)
                    .with_color(shared::muted())
            },
        )
    }

    /// The panels the submenus open stand in, one for each branch on the open path, built as its branch opens and dropped as it shuts: from the corner each panel beside its row is placed from, or, for a menu whose panels stand on a sheet while the surface is narrow, over the whole window each sheet covers, letting a press where no panel is through to the menu's own.
    fn layers(self: &Rc<Self>) -> Result<Box<dyn LayoutItem>, LayoutError> {
        Ok(match self.follows_width {
            false => box_item(
                self.branches(
                    LayoutStyle::new()
                        .absolute()
                        .inset_top(0.0)
                        .inset_start(0.0),
                )?,
            ),
            true => box_item(
                StyledContainer::new(
                    LayoutStyle::new().absolute_fill(),
                    |_| RectStyle::default(),
                    vec![box_item(self.branches(LayoutStyle::new().absolute_fill())?)],
                )?
                .input_transparent(),
            ),
        })
    }

    /// One panel for each branch on the open path, laid out as `style` says.
    fn branches(self: &Rc<Self>, style: LayoutStyle) -> Result<ReactiveList, LayoutError> {
        let (source, build) = (self.clone(), self.clone());
        ReactiveList::new(
            style,
            move || {
                source
                    .state
                    .open_path()
                    .into_iter()
                    .enumerate()
                    .collect::<Vec<_>>()
            },
            |(level, id): &(usize, RowId<K>)| (*level, id.clone()),
            move |branch| {
                let (level, id) = branch.peek();
                build.submenu_panel(level + 1, id)
            },
        )
    }

    /// The panel at `level` the branch `branch` opens, beside the row it opens from, or on a sheet stacked over its menu's.
    fn submenu_panel(
        self: &Rc<Self>,
        level: usize,
        branch: RowId<K>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let size = untrack(|| {
            self.state
                .entries()
                .iter()
                .find(|row| row.id == branch)
                .and_then(|row| row.item())
                .map_or_else(ControlSize::default, |item| item.size)
        });
        let parent = self
            .panels
            .borrow()
            .get(level - 1)
            .cloned()
            .expect("a submenu opens from a panel that is built");
        let anchored = self.beside(&parent, &branch, size);
        let rows = {
            let menu = self.clone();
            memo(move || menu.state.entries().children_of(Some(&branch)))
        };
        let config = self.config.clone();
        let width = popup::Width::AtLeast(config.panel_width(size));
        let mut made = None;
        let shut = {
            let menu = self.clone();
            Handler::from(move || {
                while menu.state.open_path_now().len() >= level {
                    menu.state.close_branch();
                }
            })
        };
        let opened = popup::popup(
            popup::Popup {
                place: match self.follows_width {
                    true => popup::Place::Opened {
                        anchored,
                        width,
                        dismiss: shut,
                    },
                    false => popup::Place::Anchored { anchored, width },
                },
                padding: MenuTokens::current().pad(size),
                size,
                fill: fill(&config),
            },
            |viewport| {
                let places = RowPlaces::measured(
                    viewport,
                    size,
                    MenuTokens::current().row_height(size),
                    false,
                );
                let panel = Panel::new(level, size, rows, places);
                let list = self.rows(&panel)?;
                let content = popup::Content {
                    rows: box_item(list),
                    cursor: self.cursor_node(&panel),
                    keyboard: popup::Keyboard::Held {
                        pointed: self.pointed(&panel),
                        keys: self.keys(),
                        stop: self.deepest_open(level),
                    },
                    search: None,
                };
                made = Some(panel);
                Ok(content)
            },
            paint(&config, true),
        )?;
        let panel = made.expect("a panel builds its content before it returns");
        let built = opened.panel;
        panel.stand(opened.body, opened.view);
        self.hold(level, panel, opened.list);
        Ok(built)
    }

    /// The panel of the submenu the branch `branch` of the panel at `level` has open, once it is built; `None` while it opens none.
    fn submenu_of(&self, level: usize, branch: &RowId<K>) -> Option<NodeId> {
        if self.state.open_path_now().get(level) != Some(branch) {
            return None;
        }
        let panels = self.panels.borrow();
        let host = panels.get(level + 1)?.host.borrow();
        host.as_ref().map(|host| host.panel)
    }

    /// The list of the submenu the branch `branch` of the panel at `level` has open, read reactively: what the branch controls, and so what names it; `None` while it opens none.
    fn submenu_list(&self, level: usize, branch: &RowId<K>) -> Option<FocusId> {
        if self.state.open_path().get(level) != Some(branch) {
            return None;
        }
        // A submenu holds no search field, so what holds its keyboard is its list.
        self.keyboards
            .with(|keyboards| keyboards.get(level + 1).copied())
    }

    /// Whether the panel at `level` is the deepest open, read reactively: the one the keys move the cursor in, and so the menu's one Tab stop.
    fn deepest_open(self: &Rc<Self>, level: usize) -> Rc<dyn Fn() -> bool> {
        let menu = self.clone();
        Rc::new(move || menu.state.open_path().len() == level)
    }

    /// Records `panel`, built at `level` with its keyboard on `list`, until it is dropped.
    fn hold(self: &Rc<Self>, level: usize, panel: Rc<Panel<K>>, list: FocusId) {
        {
            let mut panels = self.panels.borrow_mut();
            panels.truncate(level);
            panels.push(panel.clone());
        }
        self.keyboards.update(|keyboards| {
            keyboards.truncate(level);
            keyboards.push(list);
        });
        self.lists.borrow_mut().push(list);
        let menu = self.clone();
        on_cleanup(move || {
            let mut panels = menu.panels.borrow_mut();
            if panels
                .get(level)
                .is_some_and(|held| Rc::ptr_eq(held, &panel))
            {
                panels.truncate(level);
            }
            if menu.keyboards.is_alive()
                && menu
                    .keyboards
                    .peek_with(|keyboards| keyboards.get(level) == Some(&list))
            {
                menu.keyboards.update(|keyboards| keyboards.truncate(level));
            }
            menu.lists.borrow_mut().retain(|held| *held != list);
        });
    }

    /// Where the panel the branch `branch` opens stands: beside `parent`, the panel the branch is in, level with the branch's row, on whichever side has the room. Flush against `parent`, so the pointer crosses no gap that belongs to neither on its way in.
    fn beside(&self, parent: &Panel<K>, branch: &RowId<K>, size: ControlSize) -> Placed {
        let row = untrack(|| self.state.built().get(branch))
            .and_then(focus::node_of)
            .and_then(|node| Some((node, layout_signal(node)?)));
        let host = parent.host.borrow().clone();
        let config = self.config.clone();
        let padding = memo(move || MenuTokens::current().pad(size));
        Rc::new(move || {
            let padding = padding.get();
            if let Some(host) = &host {
                host.view.offset().1.get();
            }
            let side = host
                .as_ref()
                .map(|host| telar::anchor_rect(host.panel, &host.rect));
            let row = row
                .as_ref()
                .map(|(node, laid)| telar::anchor_rect(*node, laid));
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

/// A row's paint: `fill` behind it, in the row's corner.
fn row_paint(fill: Option<Color>) -> RectStyle {
    let rect =
        RectStyle::default().with_radius(telar::BorderRadius::all(ListTokens::current().radius()));
    match fill {
        Some(fill) => rect.with_fill(fill),
        None => rect,
    }
}

/// The column what a row writes in its `leading` stands in: as wide as an icon of the row's `size` wherever a row of `panel` has something there, and out of the row, gap and all, in a panel where none has.
fn leading_column<K: RowKey>(
    panel: &Panel<K>,
    size: ControlSize,
    leading: &Children,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let led = panel.led;
    let column = move || {
        LayoutStyle::row()
            .min_width(shared::icon_size(size))
            .shown(led.get())
            .shrink(0.0)
            .align(AlignItems::CENTER)
            .justify(telar::JustifyContent::CENTER)
    };
    let column = Container::new(column(), leading.build()?)?.styled_by(column);
    Ok(box_item(column))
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

/// A menu's panels as the overlay it opens in holds them, built by `build`, in a layer spread as `spread` says: the keyboard taken onto its first panel, with its ring when the keyboard opened the menu, and kept on the deepest panel open, whose list answers the keys.
pub(crate) fn content(
    build: impl FnOnce() -> Result<Built, LayoutError>,
    spread: Spread,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let Built {
        panel,
        layers,
        keyboard,
        deepest,
        from_keyboard,
        ..
    } = build()?;
    let held = layer(LayoutStyle::new().absolute_fill(), vec![panel, layers])?;
    let held = match spread {
        Spread::Surface => held,
        Spread::Panels => held.input_transparent(),
    };
    take_keyboard(vec![held.layout_node()], keyboard, deepest, from_keyboard);
    Ok(box_item(held))
}

/// A menu whose first panel stands on a card of its caller's, built by `build`: that panel, for the caller to place on its card, and the layer its submenus open in, for the caller to lay over everything. The keyboard is taken onto the first panel and kept on the deepest open, as [`content`] keeps it.
pub(crate) fn hosted(
    build: impl FnOnce() -> Result<Built, LayoutError>,
) -> Result<(Box<dyn LayoutItem>, Box<dyn LayoutItem>), LayoutError> {
    let Built {
        panel,
        layers,
        keyboard,
        deepest,
        from_keyboard,
        ..
    } = build()?;
    // No bigger than the corner it hangs from, so a press on the card under it reaches the card rather than landing on a layer that would take it for a press away.
    let corner = LayoutStyle::new()
        .absolute()
        .inset_top(0.0)
        .inset_start(0.0);
    let held = layer(corner, vec![layers])?;
    let within = vec![panel.layout_node(), held.layout_node()];
    take_keyboard(within, keyboard, deepest, from_keyboard);
    Ok((panel, box_item(held)))
}

/// The layer `panels` stand in over everything, laid out as `style` says.
fn layer(
    style: LayoutStyle,
    panels: Vec<Box<dyn LayoutItem>>,
) -> Result<StyledContainer, LayoutError> {
    StyledContainer::new(style, |_| RectStyle::default(), panels)
}

/// Takes the keyboard onto `keyboard`, with its ring when the keyboard opened the menu, and keeps it on the deepest panel open while it stays `within` the menu.
fn take_keyboard(within: Vec<NodeId>, keyboard: FocusId, deepest: Deepest, from_keyboard: bool) {
    match from_keyboard {
        true => focus::request(keyboard),
        false => focus::pass_to(keyboard),
    }
    effect(move || {
        let panel = deepest();
        if within.iter().any(|node| focus::left_within(*node)) {
            focus::pass_to(panel);
        }
    });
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

//! The panel every menu opens, whichever way it was opened: a button dropping it (`menu`), a gesture asking for it at a point (`context_menu`), or a dialog holding it on its card (`command_menu`). One panel, so a row, a submenu, a key and a token mean the same thing in all three.
//!
//! **What it owns:** the rows' look and the cursor, the keys that move and commit, the search field over the rows where its opener asks for one, the submenus that open beside a row, and the keyboard kept on the deepest panel open. **What it does not own:** the overlay the panels stand in and where the first panel is placed — its opener says both — and what the rows are, which are its children: `item`, `separator`, `group` and `submenu`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use telar::{
    AnchorAlign, Anchored, Border, Children, Color, Container, DismissRegistration, Handler,
    HasPopup, Key, LayoutError, LayoutItem, LayoutStyle, NamedKey, NodeId, Props, Reactive, Rect,
    RectStyle, RwSignal, ScrollViewport, Side, StyledContainer, SurfaceStyle, amend_surface,
    box_item, effect,
    focus::{self, FocusId},
    memo, signal, track_layout, use_context,
};

use crate::layout::list::list::{self, Act, ListContext, Mark, RowLook};
use crate::overlays::menu::menu::MenuTokens;
use crate::shared;
use crate::shared::popup;
use crate::shared::search::{self, Searching};
use telar::ControlSize;

/// Where a panel is set, read as it is laid out and drawn.
pub(crate) type Placed = Rc<dyn Fn() -> Anchored>;

/// The keys a panel answers, with whether it took each: a panel with a submenu open offers them to the submenu first.
pub(crate) type Keys = Rc<dyn Fn(&Key) -> bool>;

/// The list of the deepest panel open at or below one, read reactively: the one the keys go to, and so the one that should hold focus.
type Deepest = Rc<dyn Fn() -> FocusId>;

/// What every panel of one menu, its submenus' included, is drawn and closed with.
pub(crate) struct Config {
    /// The menu's own tokens, over the theme's.
    pub(crate) tokens: MenuTokens,
    /// Every panel's width where the caller names one; else the tokens'.
    pub(crate) width: Option<f32>,
    /// The box every panel is kept inside.
    pub(crate) within: Rect,
    /// Amends every panel's paint.
    pub(crate) style: SurfaceStyle,
    /// Tints the rows' washes. `None` leaves the theme's.
    pub(crate) color: Option<Reactive<Color>>,
    /// Closes the whole menu: a pick, Escape on its first panel, a press away.
    pub(crate) close: Handler,
}

impl Config {
    /// The tokens a menu draws with: its own over the theme's, read where they are used so a theme switched while the menu is open repaints it.
    fn look(&self) -> MenuTokens {
        self.tokens.or(MenuTokens::current())
    }

    /// The least width of a panel of `size`: the caller's, else the tokens'.
    pub(crate) fn panel_width(&self, size: ControlSize) -> f32 {
        self.width.unwrap_or_else(|| self.look().width(size))
    }
}

/// Whether a panel is the menu's first or a submenu, which decides what Escape and the leftward arrow do in it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Level {
    Root,
    Sub,
}

/// One panel to open: its rows, what picking one of them reports, and where it goes.
pub(crate) struct Spec {
    pub(crate) rows: Children,
    /// The size of the menu or submenu that opens it, which its padding is drawn at.
    pub(crate) size: ControlSize,
    /// Fired with the index of the picked row among this panel's rows.
    pub(crate) on_select: Option<Handler<fn(usize)>>,
    /// Where the panel stands: floating beside what opens it, or on a card of its caller's.
    pub(crate) place: popup::Place,
    pub(crate) level: Level,
    /// Opens with the cursor on the first row it can take, as a menu opened from the keyboard does.
    pub(crate) seed: bool,
    /// The field its rows are searched with, for a panel searched by typing, which opens with the cursor on its first row and the keyboard in the field.
    pub(crate) search: Option<Searching>,
}

/// One open panel, as its opener or the panel it opened from needs it.
pub(crate) struct Built {
    pub(crate) panel: Box<dyn LayoutItem>,
    /// The panels its submenus open, laid over the menu beside it: inside the row they hang off, they would scroll with the panel and be cut off at its edge.
    pub(crate) layers: Vec<Box<dyn LayoutItem>>,
    pub(crate) keys: Keys,
    pub(crate) list: FocusId,
    /// What holds the keyboard while this panel is the deepest open: its search field, else its list.
    keyboard: FocusId,
    deepest: Deepest,
    /// Puts the cursor on the first row, or on none, as the panel is shown again.
    enter: Handler<fn(bool)>,
    /// Whether the keyboard opened it, which the menu always shows focus for as it takes it.
    from_keyboard: bool,
}

/// The submenus hanging off one panel's rows, and what those rows reach the panel through.
pub(crate) struct Cascade {
    config: Rc<Config>,
    opened: RwSignal<Option<usize>>,
    subs: RefCell<HashMap<usize, Sub>>,
    /// Bumped when a submenu is first built, which is after the row that opens it says it is open.
    built: RwSignal<u64>,
    host: Host,
    layers: RefCell<Vec<Box<dyn LayoutItem>>>,
    /// Set as a submenu not yet built opens from the keyboard, so it is built with the cursor on its first row.
    seeding: Cell<bool>,
}

/// A submenu as the panel it opens from needs it.
#[derive(Clone)]
struct Sub {
    keys: Keys,
    deepest: Deepest,
    enter: Handler<fn(bool)>,
}

/// What a submenu is placed against: the panel its row is in, which exists only once every row has been built.
#[derive(Default)]
struct Host {
    panel: Cell<Option<(NodeId, RwSignal<Rect>)>>,
    view: RefCell<Option<ScrollViewport>>,
}

impl Cascade {
    fn new(config: Rc<Config>) -> Self {
        Self {
            config,
            opened: signal(None),
            subs: RefCell::default(),
            built: signal(0),
            host: Host::default(),
            layers: RefCell::default(),
            seeding: Cell::new(false),
        }
    }

    /// How the panel's rows are drawn: the menu's tokens.
    pub(crate) fn look(&self) -> RowLook {
        let look = self.config.look();
        RowLook {
            row_height: look.row_height,
            label: look.label,
            faint: Some(look.faint()),
            highlight: look.highlight,
        }
    }

    /// The pointer came to rest on row `index`: a submenu's row opens it, as every menu bar there has ever been does, and any other row closes the one that was open, which is what makes hovering back and forth across a list of them show one at a time.
    pub(crate) fn pointed(&self, index: usize, opens: bool) {
        match opens {
            true => self.open(index, false),
            false if self.opened.peek().is_some_and(|open| open != index) => self.opened.set(None),
            false => {}
        }
    }

    /// Opens the submenu hanging off row `index`, with the cursor on its first row when the keyboard opened it.
    fn open(&self, index: usize, seed: bool) {
        let shown = self.opened.peek() == Some(index);
        if seed || !shown {
            let sub = self.subs.borrow().get(&index).cloned();
            match sub {
                Some(sub) => sub.enter.run(seed),
                None => self.seeding.set(seed),
            }
        }
        self.opened.set_if_changed(Some(index));
    }

    fn is_open(&self, index: usize) -> bool {
        self.opened.get() == Some(index)
    }

    /// The list of the deepest submenu open below this panel, if one is.
    fn deepest(&self) -> Option<FocusId> {
        self.built.get();
        let open = self.opened.get()?;
        let sub = self.subs.borrow().get(&open).cloned()?;
        Some((sub.deepest)())
    }

    /// Offers `key` to the submenu open below this panel. `None` while none is; else whether it was taken, the arrow back toward this panel and Escape closing the submenu when nothing deeper took them.
    fn route(&self, key: &Key, arrows: Arrows) -> Option<bool> {
        let open = self.opened.peek()?;
        let keys = self.subs.borrow().get(&open).map(|sub| sub.keys.clone());
        if keys.is_some_and(|keys| keys(key)) {
            return Some(true);
        }
        let closes = *key == arrows.back || matches!(key, Key::Named(NamedKey::Escape));
        if closes {
            self.opened.set(None);
        }
        Some(closes)
    }
}

/// Builds one panel of a menu and everything its rows need from it. Recursive: a submenu is a panel built by its row, placed beside it.
pub(crate) fn panel(spec: Spec, config: Rc<Config>) -> Result<Built, LayoutError> {
    let Spec {
        rows,
        size,
        on_select,
        place,
        level,
        seed,
        search,
    } = spec;
    let cascade = Rc::new(Cascade::new(config.clone()));
    stack_submenus(cascade.opened);
    let highlighted: RwSignal<Option<usize>> = signal(None);
    let pick = {
        let close = config.close.clone();
        Handler::from(move |index: usize| {
            close.run();
            if let Some(on_select) = &on_select {
                on_select.run(index);
            }
        })
    };
    let query = search.as_ref().map(|_| signal(String::new()));
    let list = ListContext::menu(
        pick,
        highlighted,
        config.color.clone(),
        cascade.clone(),
        query,
    );
    let built_rows = rows.build_with(list.clone())?;
    list.claimed_all();
    if seed || search.is_some() {
        list.seed_cursor();
    }
    list.follow_query();
    let layers = cascade.layers.take();
    let column = Container::column(built_rows)?;

    let cursor = {
        let list = list.clone();
        Rc::new(move || highlighted.get().and_then(|at| list.node_of(at)))
    };
    let pointed = {
        let list = list.clone();
        Rc::new(move || highlighted.get().and_then(|at| list.focus_of(at)))
    };
    let floats = matches!(place, popup::Place::Anchored { .. });
    let paint = {
        let config = config.clone();
        move |_| match floats {
            true => {
                let look = config.look();
                let panel = RectStyle::filled(look.background(), look.radius())
                    .with_border(Border::uniform(look.border(), shared::border_width()));
                amend_surface(panel, &config.style)
            }
            false => RectStyle::default(),
        }
    };
    let panel_keys = keys(
        list.clone(),
        cascade.clone(),
        level,
        Arrows::reading(telar::use_direction()),
    );
    let padding = match floats {
        true => config.look().padding(size),
        false => 0.0,
    };
    let controlled = signal(None);
    let field = signal(None);
    let search = match &search {
        Some(searching) => Some(search::head(
            &list,
            searching,
            size,
            panel_keys.clone(),
            controlled,
            field,
        )?),
        None => None,
    };
    let opened = popup::popup(
        popup::Popup {
            place,
            padding,
            cursor,
            keyboard: popup::Keyboard::Held { pointed },
            size,
            fill: {
                let config = config.clone();
                Rc::new(move || config.look().background())
            },
            search,
        },
        box_item(column),
        paint,
    )?;
    // A stroke that starts on the panel is the panel's, not one away from it.
    let panel = opened.panel.holds_stroke();
    let node = panel.layout_node();
    let laid = track_layout(node).expect("a panel is registered");
    cascade.host.panel.set(Some((node, laid)));
    *cascade.host.view.borrow_mut() = Some(opened.view);

    let list_id = opened.list;
    controlled.set(Some(list_id));
    let keyboard = field.peek().unwrap_or(list_id);
    list.held_by(field.peek().into_iter().chain([list_id]).collect());
    let deepest: Deepest = {
        let cascade = cascade.clone();
        Rc::new(move || cascade.deepest().unwrap_or(keyboard))
    };
    let enter = {
        let list = list.clone();
        Handler::from(move |seed: bool| highlighted.set(if seed { list.edge(1) } else { None }))
    };
    Ok(Built {
        panel: box_item(panel),
        layers,
        keys: panel_keys,
        list: list_id,
        keyboard,
        deepest,
        enter,
        from_keyboard: seed,
    })
}

/// Puts the submenu open below a panel on the dismiss stack while one is, so Escape and Back close the deepest one first, as they close whatever opened last, and leave the panel it hangs from open.
fn stack_submenus(opened: RwSignal<Option<usize>>) {
    let held: Cell<Option<DismissRegistration>> = Cell::new(None);
    effect(move || {
        let kept = held.take();
        held.set(match (opened.get().is_some(), kept) {
            (true, Some(kept)) => Some(kept),
            (true, None) => Some(DismissRegistration::new(move || opened.set(None))),
            (false, _) => None,
        });
    });
}

/// The keys a panel answers, and only while it is the deepest one open: a panel with a submenu showing hands the keys to it first, and takes back only the ones that close it.
/// The arrows that open a submenu and close it again: toward where a line reads on and back, so they swap in a surface written right to left, and stay put when a submenu opens on its other side for want of room.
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

fn keys(list: ListContext, cascade: Rc<Cascade>, level: Level, arrows: Arrows) -> Keys {
    Rc::new(move |key| {
        if let Some(taken) = cascade.route(key, arrows.clone()) {
            return taken;
        }
        if list.steer(key) {
            return true;
        }
        let held = list.highlighted().peek();
        let act = held.and_then(|at| list.act_of(at));
        match key {
            key if *key == arrows.on => match (held, act) {
                (Some(at), Some(Act::Opens)) => cascade.open(at, true),
                _ => return false,
            },
            key if list.commits(key) => match (held, act) {
                (Some(at), Some(Act::Opens)) => cascade.open(at, true),
                (Some(at), Some(Act::Run(_))) => list.commit(at),
                _ => {}
            },
            Key::Named(NamedKey::Escape) if level == Level::Root => cascade.config.close.run(),
            _ => return false,
        }
        true
    })
}

/// Where a submenu opens: beside the panel its row is in, level with the row, on whichever side has the room. Flush against that panel, so the pointer crosses no gap that belongs to neither on its way in.
fn beside(row: NodeId, size: ControlSize, cascade: &Rc<Cascade>) -> Placed {
    let cascade = cascade.clone();
    let laid = track_layout(row).expect("a row is registered");
    let config = cascade.config.clone();
    let padding = memo(move || config.look().padding(size));
    Rc::new(move || {
        laid.get();
        let padding = padding.get();
        if let Some(view) = cascade.host.view.borrow().as_ref() {
            view.offset().1.get();
        }
        let row = telar::anchor_rect(row, &laid);
        let side = match cascade.host.panel.get() {
            Some((panel, rect)) => {
                rect.get();
                telar::anchor_rect(panel, &rect)
            }
            None => row,
        };
        // Its own padding above the row, so its first row lines up with the one it opened from.
        let anchor = Rect::new(side.x, row.y - padding, side.width, row.height);
        Anchored::new(anchor, Side::End)
            .align(AnchorAlign::Start)
            .within(cascade.config.within)
    })
}

/// Who answers the keys a menu's panels take.
pub(crate) enum KeysAnswered {
    /// The control that opened the menu, which hands the keys on itself.
    ByOpener,
    /// The overlay the panels are shown in.
    ByOverlay,
}

/// A menu's panels as the overlay it opens in holds them, built by `build`: the keyboard taken onto its first panel, with its ring when the keyboard opened the menu, and kept on the deepest panel open, the one the keys go to; `keys` says whether the panels answer their keys here or the opener hands them on.
pub(crate) fn content(
    build: impl FnOnce() -> Result<Built, LayoutError>,
    keys: KeysAnswered,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let Built {
        panel,
        layers,
        keys: panel_keys,
        keyboard,
        deepest,
        from_keyboard,
        ..
    } = build()?;
    let mut panels = vec![panel];
    panels.extend(layers);
    let held = layer(LayoutStyle::new().absolute_fill(), panels, keys, panel_keys)?;
    take_keyboard(vec![held.layout_node()], keyboard, deepest, from_keyboard);
    Ok(box_item(held))
}

/// A menu whose first panel stands on a card of its caller's, built by `build`: that panel, for the caller to place on its card, and the layer its submenus open in, for the caller to lay over everything, which answers the panels' keys. The keyboard is taken onto the first panel and kept on the deepest open, as [`content`] keeps it.
pub(crate) fn hosted(
    build: impl FnOnce() -> Result<Built, LayoutError>,
) -> Result<(Box<dyn LayoutItem>, Box<dyn LayoutItem>), LayoutError> {
    let Built {
        panel,
        layers,
        keys,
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
    let held = layer(corner, layers, KeysAnswered::ByOverlay, keys)?;
    let within = vec![panel.layout_node(), held.layout_node()];
    take_keyboard(within, keyboard, deepest, from_keyboard);
    Ok((panel, box_item(held)))
}

/// The layer `panels` stand in over everything, laid out as `style` says, which answers `panel_keys` where `keys` says the overlay does.
fn layer(
    style: LayoutStyle,
    panels: Vec<Box<dyn LayoutItem>>,
    keys: KeysAnswered,
    panel_keys: Keys,
) -> Result<StyledContainer, LayoutError> {
    let held = StyledContainer::new(style, |_| RectStyle::default(), panels)?;
    Ok(match keys {
        KeysAnswered::ByOverlay => held.on_key(move |key: &Key| panel_keys(key)),
        KeysAnswered::ByOpener => held,
    })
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

#[derive(Props)]
/// A row of a menu that opens another menu beside it, whose rows are this one's children.
pub struct SubmenuProps {
    /// What the row says, and what a reader and type-ahead know it by.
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
    pub hint: Option<Reactive<String>>,
    /// Grays the row and keeps it shut: there, and unavailable.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fired with the index of the row picked in the submenu, among its own rows.
    #[props(some, default)]
    pub on_select: Option<Handler<fn(usize)>>,
    /// The rows of the menu it opens.
    #[props(default)]
    pub children: Children,
}

/// A row that opens another menu beside it: pointed at, pressed, or reached with the rightward arrow, Enter or Space; and shut again with the leftward arrow or Escape. Belongs inside a `menu` or a `context_menu`.
pub fn submenu(props: SubmenuProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let SubmenuProps {
        label,
        leading,
        size,
        hint,
        disabled,
        on_select,
        children,
    } = props;
    let list = use_context::<ListContext>();
    let Some(cascade) = list.as_ref().and_then(|ctx| ctx.cascade().cloned()) else {
        // Silence here would be a row that vanished: the author wrote it, nothing drew it, and nothing said why.
        return Err(LayoutError::Engine(
            "a `submenu` belongs inside a `menu` or a `context_menu`, which is what opens it"
                .to_string(),
        ));
    };
    let ctx = list.clone().expect("a cascade comes from a list");
    let index = {
        let disabled = disabled.clone();
        ctx.claim(
            Reactive::of(move || !disabled.get()),
            label.clone(),
            Reactive::default(),
        )
    };

    let ink = list::Ink {
        list: list.clone(),
        disabled: disabled.clone(),
        tone: None,
    };
    let mut content = vec![
        list::tick_column(size, &list, None, false)?,
        list::leading_column(size, &list, &leading)?,
        box_item(list::label_text(size, label, ink.clone(), Some(index))?),
    ];
    if let Some(hint) = hint {
        content.push(box_item(list::hint_text(size, hint, &list)?));
    }
    let faint = cascade.clone();
    content.push(shared::mark(
        size,
        || shared::Mark::ChevronForward,
        move |_| faint.look().faint.unwrap_or_else(shared::muted).into(),
    )?);
    let opening = cascade.clone();
    let row = list::styled_row(size, Some(index), ink, content)?
        .on_press(move || opening.open(index, false));
    let row = ctx.present(row, index, Mark::None);
    let shown = cascade.clone();
    let row = row
        .expanded(move || shown.is_open(index))
        .has_popup(HasPopup::Menu);
    if let Some(focus) = row.focus_id() {
        ctx.attach(index, row.layout_node(), focus, Act::Opens);
    }

    let anchoring = beside(row.layout_node(), size, &cascade);
    let (parent, opened) = (cascade.clone(), cascade.opened);
    // Built the first time it is opened: a menu with six submenus is six panels nobody asked for, and the row it hangs off has no place on screen until the panel it is in has one.
    let layer = telar::Lazy::new(
        LayoutStyle::new()
            .absolute()
            .inset_top(0.0)
            .inset_start(0.0),
        move || opened.get() == Some(index),
        move || {
            let config = parent.config.clone();
            let sub = panel(
                Spec {
                    rows: children,
                    size,
                    on_select,
                    place: popup::Place::Anchored {
                        anchored: anchoring,
                        width: popup::Width::AtLeast(config.panel_width(size)),
                    },
                    level: Level::Sub,
                    seed: parent.seeding.take(),
                    search: None,
                },
                config,
            )?;
            parent.subs.borrow_mut().insert(
                index,
                Sub {
                    keys: sub.keys,
                    deepest: sub.deepest,
                    enter: sub.enter,
                },
            );
            parent.built.update(|count| *count += 1);
            let mut layers = vec![sub.panel];
            layers.extend(sub.layers);
            Ok(layers)
        },
    )?;
    cascade.layers.borrow_mut().push(box_item(layer));
    Ok(box_item(row))
}

#[cfg(test)]
#[path = "menu_panel.test.rs"]
mod tests;

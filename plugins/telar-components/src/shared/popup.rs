//! The panel a list opens in beside what it belongs to — a dropdown's under its trigger, a context menu's at a point, a submenu's beside its row — kept inside the surface, and scrolling when it holds more than fits there; on a sheet pinned to the bottom of the window instead while the surface is narrow, moved between the two as the surface is resized while it is open; or the same list standing on a card of its own, as a command menu's.

use crate::shared;
use crate::shared::sheet::{Presentation, Scrim, Sheet, standing};
use std::cell::OnceCell;
use std::rc::Rc;
use std::time::Duration;
use telar::{
    AlignItems, Anchored, CloseRequest, ConsumedKeys, Container, ControlSize, Handler,
    JustifyContent, Key, LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle, Movable, NodeId,
    OwnerCell, Paint, PressAway, Rect, RectStyle, RwSignal, ScrollViewport, StyledContainer, Timer,
    box_item, children, effect,
    focus::{FocusId, Role},
    layout_signal, memo, signal, untrack,
};

/// The box a panel's paint is painted on now, which the strips at the ends of its list lay that paint over.
type Painted = Rc<dyn Fn() -> Option<NodeId>>;

/// What a panel is placed and sized by.
pub(crate) struct Popup {
    pub place: Place,
    pub padding: f32,
    /// The size of the control the list belongs to, which its end strips are drawn at.
    pub size: ControlSize,
    /// The panel's fill laid over the rect the panel stands in, which the strips at the ends of its list are drawn in, so the rows pass under them as under the panel, a gradient's included.
    pub fill: Rc<dyn Fn(Rect) -> Paint>,
}

/// What a panel holds, built once the view its rows scroll in exists, since the rows stand where that view says: the rows, where the keyboard is while it is open, and the field they are searched with.
pub(crate) struct Content {
    pub rows: Box<dyn LayoutItem>,
    /// The row the keyboard is on: kept scrolled into view.
    pub cursor: Rc<dyn Fn() -> Option<NodeId>>,
    pub keyboard: Keyboard,
    /// The field over the rows of a list searched by typing, and what it says in their place while the search finds none. `None` for a list walked by its keys alone.
    pub search: Option<Search>,
}

/// Where a panel stands.
#[derive(Clone)]
pub(crate) enum Place {
    /// Floating where `anchored` says, read whenever it is laid out or drawn, so it follows an anchor that moves and a surface that is resized: a dropdown's, a context menu's, a submenu's.
    Anchored {
        anchored: Rc<dyn Fn() -> Anchored>,
        width: Width,
    },
    /// Where [`Presentation::now`](crate::shared::sheet::Presentation::now) says, moved from one to the other as the surface is resized while it is open: floating where `anchored` reads, as [`Anchored`](Self::Anchored) does, or on a sheet pinned to the bottom of the window, which `dismiss` puts away. A panel opened from a control.
    Opened {
        anchored: Rc<dyn Fn() -> Anchored>,
        width: Width,
        dismiss: Handler,
    },
    /// In the flow of what holds it, as wide as that and as tall as its rows up to `max_height`, past which it scrolls: a command menu's, on its card.
    Inline { max_height: f32 },
}

impl Place {
    /// Whether a panel placed here stands on a sheet while the surface is narrow.
    pub(crate) fn follows_width(&self) -> bool {
        matches!(self, Self::Opened { .. })
    }
}

/// What a list searched by typing stands beside: the field it is searched with, where it has one of its own, and the status said under it or in its place.
pub(crate) struct Search {
    /// The field over the rows, for a list searched in its panel. `None` for one searched by what is typed into the control it drops from.
    pub field: Option<Box<dyn LayoutItem>>,
    /// Said under the rows while [`says`](Self::says) holds: that the search finds none of them, or that more are on their way.
    pub status: Box<dyn LayoutItem>,
    /// Whether the status is said now, read as it changes.
    pub says: Rc<dyn Fn() -> bool>,
    /// Whether the search finds any row, read as it changes: while it finds none, the list is taken out of the panel, and with it out of a reader's way and the order Tab walks.
    pub matches: Rc<dyn Fn() -> bool>,
    /// The space between the field and what stands under it.
    pub gap: f32,
}

/// How wide a panel is.
#[derive(Clone, Copy)]
pub(crate) enum Width {
    /// As wide as this, whatever its rows say: a select's list, lined up under its field.
    Exactly(f32),
    /// As wide as its widest row, and never narrower than this: a menu, whose rows say what they say in full. Never wider than the room the panel has.
    AtLeast(f32),
}

/// Where the keyboard is while a list is open, which is what the widget it belongs to is: the two patterns a list that drops from a control comes in.
pub(crate) enum Keyboard {
    /// A menu's: the list is a menu that takes focus as it opens, unless a search field over it takes it, answers `keys` while it holds focus, and points a reader at the row its cursor is on, `pointed`. It is called what the control opening it is, a menu button or a submenu row, which controls it, a context menu opened by none staying unnamed, and is a Tab stop only while `stop` reads true, so of a menu and the submenus open from it only the panel holding the keyboard is one.
    Held {
        pointed: Rc<dyn Fn() -> Option<FocusId>>,
        keys: Rc<dyn Fn(&Key) -> bool>,
        stop: Rc<dyn Fn() -> bool>,
    },
    /// A select's or a combobox's: focus stays on the control that opened the list, which names the list as what it controls and points into it itself. The list is a list box of options, announced and no Tab stop, which says it takes several of them where `multiselectable`.
    Stays { multiselectable: bool },
}

/// An open panel, and what the widget it belongs to needs of it.
pub(crate) struct Opened {
    /// The panel, with whatever it stands in where it is placed.
    pub panel: Box<dyn LayoutItem>,
    /// The box the panel's padding and what it holds are laid out in, which a panel opening beside it lines up with: the same box whichever form the panel takes.
    pub body: NodeId,
    pub view: telar::ScrollViewport,
    /// The list's own control: what a menu hands focus to, and what a select's control names as the one it controls.
    pub list: FocusId,
}

/// What a menu's list keeps on top of its role's keys: Left and Right, which open a submenu and go back from one, Escape, which closes one or the menu, and the characters it finds a row by.
const MENU_KEYS: ConsumedKeys = ConsumedKeys::HORIZONTAL_ARROWS
    .with(ConsumedKeys::ESCAPE)
    .with(ConsumedKeys::TAB)
    .with(ConsumedKeys::CHARACTERS);

/// A panel holding what `content` builds in the view its rows scroll in, set where `place` says: as tall as the rows are up to the room it has there, and never wider than that room.
///
/// The list scrolls inside it as one control whose rows are not Tab stops: a menu that takes the keyboard or, for a list whose keyboard stays where it opened from, a list box that is only announced. A list searched by typing stands under its field, and gives way to the status that says nothing matches while the search finds none of its rows.
pub(crate) fn popup(
    spec: Popup,
    content: impl FnOnce(ScrollViewport) -> Result<Content, LayoutError>,
    paint: impl Fn(Rect) -> RectStyle + 'static,
) -> Result<Opened, LayoutError> {
    let Popup {
        place,
        padding,
        size,
        fill,
    } = spec;
    let mut handed = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().shrink(1.0), |viewport| {
        let Content {
            rows,
            cursor,
            keyboard,
            search,
        } = content(viewport.clone())?;
        handed = Some((viewport, cursor, keyboard, search));
        Ok(rows)
    })?;
    let (view, cursor, keyboard, search) =
        handed.expect("a scroll area builds its content before it returns");
    let menu = matches!(keyboard, Keyboard::Held { .. });
    let scroll = match keyboard {
        Keyboard::Held {
            pointed,
            keys,
            stop,
        } => {
            let resting = pointed.clone();
            // The cursor's row wears the ring while there is one, so the menu wears it only while its cursor rests on no row.
            scroll
                .stop(Role::Menu)
                .stop_while(move || stop())
                .consumes_keys(|| MENU_KEYS)
                .on_key(move |key: &Key| keys(key))
                .focus_ring(move || resting().is_none().then(crate::shared::focus_ring))
                .active_descendant(move || pointed())
        }
        Keyboard::Stays {
            multiselectable: false,
        } => scroll.presented(Role::ListBox),
        Keyboard::Stays {
            multiselectable: true,
        } => scroll.presented(Role::ListBox).multiselectable(),
    };
    let scroll = scroll.reserve_bar();
    let list = scroll
        .focus_id()
        .expect("a list that is a control has a focus id");
    {
        let view = view.clone();
        // Rows come and go as the list scrolls, and only the cursor's row moving to another is a reason to bring it back into view.
        let cursor = memo(move || cursor());
        effect(move || {
            view.rect().get();
            if let Some(node) = cursor.get() {
                // Clear of the strip an end wears while there is more that way, and never past the end, where that strip is gone.
                // Not followed: rows arriving are no reason to bring the cursor back into view.
                let max = untrack(|| view.max_offset_y()).unwrap_or(0.0);
                let margin = if max > 0.0 { edge_height(size) } else { 0.0 };
                view.reveal(node, margin);
                let (x, y) = view.peek_offset();
                if y > max {
                    view.scroll_to(x, max);
                }
            }
        });
    }

    let gap = search.as_ref().map_or(0.0, |search| search.gap);
    let panel_box = move || LayoutStyle::column().pad(padding).gap(gap);
    let shrunk_box = move || panel_box().min_height(0.0).shrink(1.0);
    let painted: Rc<OnceCell<Painted>> = Rc::default();
    let strips: Rc<dyn Fn() -> Option<Paint>> = {
        let painted = Rc::clone(&painted);
        Rc::new(move || {
            let node = painted.get().and_then(|painted| painted())?;
            layout_signal(node).map(|rect| fill(rect.get()))
        })
    };
    let top = edge(&view, End::Top, size, Rc::clone(&strips))?;
    let bottom = edge(&view, End::Bottom, size, strips)?;
    let list_box = {
        let matches = search.as_ref().map(|search| Rc::clone(&search.matches));
        let max_height = match place {
            Place::Inline { max_height } => Some(max_height),
            Place::Anchored { .. } | Place::Opened { .. } => None,
        };
        move || {
            let list_box = LayoutStyle::column().shrink(1.0).min_height(0.0);
            let list_box = match max_height {
                Some(max_height) => list_box.max_height(max_height),
                None => list_box,
            };
            match &matches {
                Some(matches) => list_box.shown(matches()),
                None => list_box,
            }
        }
    };
    let list_box = Container::new(
        list_box(),
        vec![box_item(scroll), box_item(top), box_item(bottom)],
    )?
    .styled_by(list_box);
    let parts = match search {
        Some(Search {
            field,
            status,
            says,
            ..
        }) => {
            let status_box = move || LayoutStyle::column().shown(says());
            let status = Container::new(status_box(), vec![status])?.styled_by(status_box);
            field
                .into_iter()
                .chain([box_item(list_box), box_item(status)])
                .collect()
        }
        None => vec![box_item(list_box)],
    };
    // A stroke that starts on a menu's panel is the panel's, not one away from it; on a sheet it goes on to the sheet, which a swipe down puts away.
    let held = |panel: StyledContainer| match menu {
        true => panel.holds_stroke(),
        false => panel,
    };
    // A press on a floating panel's own padding is not a press away from it. Answering one would make the box a button, so it says it is the group it is.
    let (panel, body, painted_now) = match place {
        Place::Anchored { anchored, width } => {
            let placed = signal(None);
            let panel_box = {
                let anchored = Rc::clone(&anchored);
                move || widened(panel_box(), &*anchored, width, placed)
            };
            let panel = StyledContainer::new(panel_box(), paint, parts)?;
            let body = panel.layout_node();
            placed.set(Some(body));
            let panel = held(panel)
                .styled_by(panel_box)
                .anchored(move || anchored())?
                .presence(shared::motion::emerging())
                .on_press(|_| {})
                .role(Role::Group);
            (
                box_item(panel),
                body,
                Rc::new(move || Some(body)) as Painted,
            )
        }
        Place::Opened {
            anchored,
            width,
            dismiss,
        } => {
            let body = Movable::new(move || {
                let body = StyledContainer::new(shrunk_box(), |_| RectStyle::default(), parts)?
                    .styled_by(shrunk_box)
                    .on_press(|_| {})
                    .role(Role::Group);
                Ok(box_item(body))
            })?;
            let node = body.layout_node().expect("a panel's body is built");
            let paint = Rc::new(paint);
            let beside = {
                let paint = Rc::clone(&paint);
                move |outlet| floating(Rc::clone(&anchored), width, outlet, Rc::clone(&paint))
            };
            let sheet = Sheet {
                size,
                dismiss: Handler::from(move |_: CloseRequest| dismiss.run()),
                press_away: PressAway::DismissesOnPress,
                scrim: Scrim::OnSheet,
                on_arrived: None,
            };
            let standing = standing(body, Presentation::now, beside, sheet, move |rect| {
                paint(rect)
            })?;
            let shown = standing.painted;
            (standing.item, node, Rc::new(move || shown.get()) as Painted)
        }
        Place::Inline { .. } => {
            let panel = StyledContainer::new(shrunk_box(), paint, parts)?.styled_by(shrunk_box);
            let body = panel.layout_node();
            (
                box_item(held(panel)),
                body,
                Rc::new(move || Some(body)) as Painted,
            )
        }
    };
    assert!(
        painted.set(painted_now).is_ok(),
        "a panel is painted on one box at a time"
    );
    Ok(Opened {
        panel,
        body,
        view,
        list,
    })
}

/// `style` as wide as `width` says for a panel floating where `anchored` reads, once `placed` names the box set there.
fn widened(
    style: LayoutStyle,
    anchored: &dyn Fn() -> Anchored,
    width: Width,
    placed: RwSignal<Option<NodeId>>,
) -> LayoutStyle {
    match width {
        Width::Exactly(width) => style.width(width),
        Width::AtLeast(width) => {
            let room = placed
                .get()
                .and_then(|node| anchored().anchoring(node))
                .map(|anchoring| anchoring.room().width);
            style.min_width(room.map_or(width, |room| width.min(room)))
        }
    }
}

/// The box a panel opened from a control floats in while it stands beside the control: where `anchored` reads, as wide as `width` says, painted by `paint`, emerging out of the control as it arrives and going back into it as it leaves, and holding `body`, the box the panel is shown in.
fn floating(
    anchored: Rc<dyn Fn() -> Anchored>,
    width: Width,
    body: Box<dyn LayoutItem>,
    paint: Rc<impl Fn(Rect) -> RectStyle + 'static>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let placed = signal(None);
    let frame = {
        let anchored = Rc::clone(&anchored);
        move || {
            let frame = LayoutStyle::column().align(AlignItems::STRETCH);
            widened(frame, &*anchored, width, placed)
        }
    };
    let panel = StyledContainer::new(frame(), move |rect| paint(rect), vec![body])?;
    placed.set(Some(panel.layout_node()));
    Ok(box_item(
        panel
            .styled_by(frame)
            .anchored(move || anchored())?
            .presence(shared::motion::emerging()),
    ))
}

/// How far a list scrolls each tick while the pointer rests on one of its ends: about a row every tenth of a second.
const EDGE_STEP: f32 = 5.0;

/// How often a list scrolling under the pointer moves.
const EDGE_TICK: Duration = Duration::from_millis(16);

/// Which end of a list a strip stands at.
#[derive(Clone, Copy)]
enum End {
    Top,
    Bottom,
}

/// How tall the strip at an end of a list of `size` is: room for its chevron and a little either side.
fn edge_height(size: ControlSize) -> f32 {
    shared::side_around(shared::icon_size(size), shared::gap_xs(size))
}

/// Whether `view` holds more of its list beyond its `end`, read as it scrolls and as it is laid out.
fn more(view: &ScrollViewport, end: End) -> impl Fn() -> bool + Clone + 'static {
    let view = view.clone();
    move || {
        let at = view.offset().1.get();
        match end {
            End::Top => at > 0.5,
            End::Bottom => view.max_offset_y().is_some_and(|max| at < max - 0.5),
        }
    }
}

/// A strip over one end of a list while there is more of it that way, with a chevron saying so, that scrolls the list that way while the pointer rests on it: a list too long for its panel is read by the pointer without a wheel. Drawn over the list in the panel's `fill`, laid over the panel, so the rows pass under it and the list runs to the panel's edge once it is scrolled all the way; heard by no reader, whose keyboard walks the list.
fn edge(
    view: &ScrollViewport,
    end: End,
    size: ControlSize,
    fill: Rc<dyn Fn() -> Option<Paint>>,
) -> Result<StyledContainer, LayoutError> {
    let more = more(view, end);
    let strip = {
        let more = more.clone();
        move || {
            let strip = LayoutStyle::row()
                .absolute()
                .inset_start(0.0)
                .inset_end(0.0)
                .height(edge_height(size))
                .align(AlignItems::CENTER)
                .justify(JustifyContent::CENTER)
                .shown(more());
            match end {
                End::Top => strip.inset_top(0.0),
                End::Bottom => strip.inset_bottom(0.0),
            }
        }
    };
    let chevron = shared::drawn_mark(
        size,
        shared::MarkBeside::Control,
        move || match end {
            End::Top => shared::Mark::ChevronUp,
            End::Bottom => shared::Mark::ChevronDown,
        },
        |text| text.color.faded(shared::QUIET_ALPHA),
    )?;
    let ticking = OwnerCell::new(None::<Timer>);
    let view = view.clone();
    let hover = move |resting: bool| {
        let started = resting.then(|| {
            let view = view.clone();
            telar::run_after(EDGE_TICK, move || scroll_toward(view, end, ticking))
        });
        ticking.update(|ticking| *ticking = started);
    };
    Ok(StyledContainer::new(
        strip(),
        move |_| RectStyle {
            fill: fill(),
            ..RectStyle::default()
        },
        children![chevron],
    )?
    .styled_by(strip)
    .inert(move || !more())
    .on_hover(hover))
}

/// Scrolls `view` a step toward `end`, and again a tick later until it gets there or `ticking` is emptied, which it is as the list goes.
fn scroll_toward(view: ScrollViewport, end: End, ticking: OwnerCell<Option<Timer>>) {
    let (x, y) = view.peek_offset();
    let max = view.max_offset_y().unwrap_or(0.0);
    let next = match end {
        End::Top => (y - EDGE_STEP).max(0.0),
        End::Bottom => (y + EDGE_STEP).min(max),
    };
    view.scroll_to(x, next);
    let more = match end {
        End::Top => next > 0.0,
        End::Bottom => next < max,
    };
    let again =
        more.then(|| telar::run_after(EDGE_TICK, move || scroll_toward(view, end, ticking)));
    ticking.update(|ticking| *ticking = again);
}

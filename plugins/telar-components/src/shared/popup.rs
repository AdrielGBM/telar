//! The panel a list opens in beside what it belongs to — a dropdown's under its trigger, a context menu's at a point, a submenu's beside its row — kept inside the surface, and scrolling when it holds more than fits there.

use crate::shared;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use telar::{
    AlignItems, Anchoring, Color, Container, ControlSize, JustifyContent, LayoutError, LayoutItem,
    LayoutScrollArea, LayoutStyle, NodeId, Rect, RectStyle, ScrollViewport, ShapeStyle, Size,
    StyledContainer, Timer, Transform, children, effect,
    focus::{self, FocusId, Role},
};

/// What a panel is placed and sized by, and where the keyboard is while it is open.
pub(crate) struct Popup {
    /// Read whenever the panel is laid out or drawn, so a panel follows an anchor that moves and a surface that is resized.
    pub anchoring: Rc<dyn Fn() -> Anchoring>,
    pub width: Width,
    pub padding: f32,
    /// The row the keyboard is on: kept scrolled into view.
    pub cursor: Rc<dyn Fn() -> Option<NodeId>>,
    pub keyboard: Keyboard,
    /// The size of the control the list belongs to, which its end strips are drawn at.
    pub size: ControlSize,
    /// The panel's fill, which the strips at the ends of its list are drawn in, so the rows pass under them.
    pub fill: Rc<dyn Fn() -> Color>,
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
    /// A menu's: the list is a menu that takes focus as it opens and points a reader at the row its cursor is on, `pointed`.
    Held {
        pointed: Rc<dyn Fn() -> Option<FocusId>>,
    },
    /// A select's: focus stays on the combobox that opened the list, which names the list as what it controls and points into it itself. The list is a list box of options, announced and no Tab stop.
    Stays,
}

/// An open panel, and what the widget it belongs to needs of it.
pub(crate) struct Opened {
    pub panel: StyledContainer,
    pub view: telar::ScrollViewport,
    /// The list's own control: what a menu hands focus to, and what a select's control names as the one it controls.
    pub list: FocusId,
}

/// The area a panel may occupy: the overlay's, which is unbounded until the surface has been laid out.
pub(crate) fn viewport() -> Rect {
    telar::overlay_viewport().unwrap_or_else(|| Rect::new(0.0, 0.0, f32::MAX, f32::MAX))
}

/// A panel holding `rows`, laid out as tall as they are up to the room [`Anchoring::room`] allows and drawn where [`Anchoring::place`] puts it.
///
/// Placed by a transform rather than by layout, so it is drawn on the right side of its anchor in the frame it is first laid out in: which side that is depends on how tall the rows turn out to be, and a layout placed from that would be a frame late. The panel is laid out at the top-left of the box it is in, which has to be one filling the overlay.
///
/// The list scrolls inside it as one control whose rows are not Tab stops: a menu that takes the keyboard or, for a list whose keyboard stays where it opened from, a list box that is only announced.
pub(crate) fn popup(
    spec: Popup,
    rows: Box<dyn LayoutItem>,
    paint: impl Fn(Rect) -> RectStyle + 'static,
) -> Result<Opened, LayoutError> {
    let Popup {
        anchoring,
        width,
        padding,
        cursor,
        keyboard,
        size,
        fill,
    } = spec;
    let mut handed = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().flex_shrink(1.0), |viewport| {
        handed = Some(viewport);
        Ok(rows)
    })?;
    let view = handed.expect("a scroll area builds its content before it returns");
    let scroll = match keyboard {
        Keyboard::Held { pointed } => {
            let resting = pointed.clone();
            // The cursor's row wears the ring while there is one, so the menu wears it only while its cursor rests on no row.
            scroll
                .control(Role::Menu)
                .focus_ring(move || resting().is_none().then(crate::shared::focus_ring))
                .active_descendant(move || pointed())
        }
        Keyboard::Stays => scroll.presented(Role::ListBox),
    };
    let list = scroll
        .focus_id()
        .expect("a list that is a control has a focus id");
    {
        let view = view.clone();
        effect(move || {
            view.rect().get();
            if let Some(node) = cursor() {
                // Clear of the strip an end wears while there is more that way, and never past the end, where that strip is gone.
                let max = view.max_offset_y().unwrap_or(0.0);
                let margin = if max > 0.0 { edge_height(size) } else { 0.0 };
                view.reveal(node, margin);
                let (x, y) = view.peek_offset();
                if y > max {
                    view.scroll_to(x, max);
                }
            }
        });
    }

    let sheet = {
        let anchoring = anchoring.clone();
        move || {
            telar::use_surface_size();
            let room = anchoring().room();
            let sheet = LayoutStyle::column()
                .absolute()
                .inset_top(0.0)
                .inset_start(0.0)
                .max_height(room.height)
                .padding_all(padding);
            match width {
                Width::Exactly(width) => sheet.width(width),
                Width::AtLeast(width) => {
                    sheet.min_width(width.min(room.width)).max_width(room.width)
                }
            }
        }
    };
    let top = edge(&view, End::Top, size, Rc::clone(&fill))?;
    let bottom = edge(&view, End::Bottom, size, fill)?;
    let list_box = Container::new(
        LayoutStyle::column().flex_shrink(1.0).min_height(0.0),
        children![scroll, top, bottom],
    )?;
    let panel = StyledContainer::new(sheet(), paint, children![list_box])?
        .styled_by(sheet)
        .with_transform(move |laid| {
            let spot = anchoring().place(Size::new(laid.width, laid.height));
            Some(Transform::translate(spot.x - laid.x, spot.y - laid.y))
        })
        // A press on its own padding is not a press away from it. Answering one would make the box a button, so it says it is the group it is.
        .on_press(|| {})
        .role(Role::Group);
    Ok(Opened { panel, view, list })
}

/// Where the keyboard was when a popup opened, so that every way of closing it — a pick, Escape, a press away — puts the keyboard back there rather than leaving it nowhere.
///
/// Given back only when the keyboard is still inside the popup or was dropped with it: one that went somewhere else while the popup was up stays where it went.
#[derive(Clone, Default)]
pub(crate) struct Handback(Rc<std::cell::Cell<Option<(focus::Remembered, NodeId)>>>);

impl Handback {
    /// Remembers where focus is as a popup whose content hangs from `content` opens.
    pub(crate) fn remember(&self, content: NodeId) {
        self.0.set(focus::remember().map(|back| (back, content)));
    }

    /// Gives focus back as the popup closes.
    pub(crate) fn give_back(&self) {
        if let Some((back, content)) = self.0.take()
            && focus::left_within(content)
        {
            back.restore();
        }
    }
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
    shared::icon_size(size) + 2.0 * shared::gap_xs(size)
}

/// Whether `view` holds more of its list beyond its `end`, read as it scrolls and as it is laid out.
fn more(view: &ScrollViewport, end: End) -> impl Fn() -> bool + Clone + 'static {
    let view = view.clone();
    move || {
        view.rect().get();
        let at = view.offset().1.get();
        match end {
            End::Top => at > 0.5,
            End::Bottom => view.max_offset_y().is_some_and(|max| at < max - 0.5),
        }
    }
}

/// A strip over one end of a list while there is more of it that way, with a chevron saying so, that scrolls the list that way while the pointer rests on it: a list too long for its panel is read by the pointer without a wheel. Drawn over the list in the panel's `fill`, so the rows pass under it and the list runs to the panel's edge once it is scrolled all the way; heard by no reader, whose keyboard walks the list.
fn edge(
    view: &ScrollViewport,
    end: End,
    size: ControlSize,
    fill: Rc<dyn Fn() -> Color>,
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
                .align_items(AlignItems::CENTER)
                .justify_content(JustifyContent::CENTER)
                .shown(more());
            match end {
                End::Top => strip.inset_top(0.0),
                End::Bottom => strip.inset_bottom(0.0),
            }
        }
    };
    let chevron = shared::mark(
        size,
        move || match end {
            End::Top => shared::Mark::ChevronUp,
            End::Bottom => shared::Mark::ChevronDown,
        },
        |text| text.color.faded(shared::QUIET_ALPHA),
    )?;
    let ticking: Rc<RefCell<Option<Timer>>> = Rc::default();
    let view = view.clone();
    let hover = move |resting: bool| {
        let started = resting.then(|| {
            let (view, ticking) = (view.clone(), Rc::clone(&ticking));
            telar::run_after(EDGE_TICK, move || scroll_toward(view, end, ticking))
        });
        *ticking.borrow_mut() = started;
    };
    Ok(StyledContainer::new(
        strip(),
        move |_r| RectStyle::default().with_fill(fill()),
        children![chevron],
    )?
    .styled_by(strip)
    .inert(move || !more())
    .on_hover(hover))
}

/// Scrolls `view` a step toward `end`, and again a tick later until it gets there or `ticking` is emptied.
fn scroll_toward(view: ScrollViewport, end: End, ticking: Rc<RefCell<Option<Timer>>>) {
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
    let again = more.then(|| {
        let (view, ticking) = (view.clone(), Rc::clone(&ticking));
        telar::run_after(EDGE_TICK, move || scroll_toward(view, end, ticking))
    });
    *ticking.borrow_mut() = again;
}

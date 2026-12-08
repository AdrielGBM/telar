//! [`Overlay`]: a top layer — content laid out out-of-flow, hoisted to the top at compose time, and hit-tested ahead of the tree.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use geometry_core::{Rect, Size};
use i18n_core::Direction;
use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::Event;
use reactive_core::RwSignal;
use ui_tree::{
    Component, EventResult, OverlaySink, RenderNode, register_overlay, unregister_overlay,
};

use crate::context::{attach_overlay, track_layout, use_direction};
use crate::dismiss::DismissRegistration;
use crate::handler::Handler;
use crate::inherit::direction_at;
use crate::input_region::{
    Answering, InputHandle, receives_input, track_hidden, visible_rect, withhold,
};
use crate::layout_item::{LayoutItem, TrackedChildren, register_container};
use crate::pointer::dispatch_container_event;
use crate::presence::Departure;
use crate::surface_context::HomeSurface;

/// Which side of the thing it belongs to a panel opens on, written the way the line reads: [`Start`](Self::Start) and [`End`](Self::End) are the left and the right in a left-to-right surface and the other way round in a right-to-left one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Above it — a menu opening upward.
    Above,
    /// Below it — a menu dropping down from its button.
    Below,
    /// Beside it on its leading side — where a tooltip goes when the trigger sits in a vertical rail and the room is sideways.
    Start,
    /// Beside it on its trailing side.
    End,
}

impl Side {
    /// Whether the side lies past the thing along its axis, below it or to its right, in a surface written `direction`.
    fn after(self, direction: Direction) -> bool {
        match self {
            Self::Below => true,
            Self::Above => false,
            Self::End => direction == Direction::Ltr,
            Self::Start => direction == Direction::Rtl,
        }
    }

    fn vertical(self) -> bool {
        matches!(self, Self::Above | Self::Below)
    }
}

/// The world-vs-local anchor fallback shared by the anchored menu/select/tooltip panels.
///
/// Uses the trigger's *on-screen* rect, not its laid-out one: a trigger inside a scrolled viewport is drawn somewhere other than where it was laid out, and a panel placed at the laid-out spot lands off by the scroll offset.
pub fn anchor_rect(node: NodeId, fallback: &RwSignal<Rect>) -> Rect {
    visible_rect(node).unwrap_or_else(|| fallback.peek())
}

/// Gap kept between an anchored panel and the edge it was pushed off, so a shifted bubble does not sit flush against the window.
const EDGE_MARGIN: f32 = 4.0;

/// The area an anchored panel has to stay inside. Falls back to an unbounded box before the host has been laid out (the very first frame), where clamping to nothing is the same as not clamping.
fn anchor_viewport() -> Rect {
    crate::context::overlay_viewport().unwrap_or(Rect::new(0.0, 0.0, f32::MAX, f32::MAX))
}

/// Which part of the anchor's edge a panel lines up with, across the side it opens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorAlign {
    /// The anchor's leading edge: a menu under its button, a submenu level with its row.
    Start,
    /// The anchor's middle: a tooltip beside a button in a rail.
    Center,
    /// The anchor's trailing edge: a menu under a button at the end of a toolbar.
    End,
}

/// How a panel is set beside the thing it belongs to and kept inside the area it may occupy: one rule for every anchored panel, whether a transform moves it there (a tooltip) or it is sized to the room it has (a dropdown's list, a context menu and its submenus).
///
/// A panel is placed from its anchor and then kept on screen. It **flips** to the other side when the asked-for one is too small for it and the other has more room, it is **capped** to the room on the side it ends up on — which is what makes a long list scroll instead of running off the surface — and it **shifts** along the anchor's edge when it overflows across it. Without the second half a tooltip on the rightmost button of a toolbar runs past the window, which is not a rare case but the common one. The anchor is never covered: a flip moves the panel to its other side, and a shift only slides along the edge it is already on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchoring {
    /// What the panel opens beside, as drawn: a trigger's on-screen rect, or a rect of no size at the point a context menu was asked for.
    pub anchor: Rect,
    /// Which side of the anchor the panel opens on.
    pub side: Side,
    /// How the panel lines up along that side.
    pub align: AnchorAlign,
    /// Between the anchor and the panel.
    pub gap: f32,
    /// The area the panel has to stay inside: the overlay's, see [`overlay_viewport`](crate::overlay_viewport).
    pub viewport: Rect,
    /// The way the surface reads, which [`Side::Start`], [`Side::End`], [`AnchorAlign::Start`] and [`AnchorAlign::End`] are resolved against.
    pub direction: Direction,
}

impl Anchoring {
    /// No gap, and the alignment `side` reads as: a panel above or below its anchor starts where the anchor starts, one beside it is centered on it.
    pub fn new(anchor: Rect, side: Side, viewport: Rect, direction: Direction) -> Self {
        let align = match side.vertical() {
            true => AnchorAlign::Start,
            false => AnchorAlign::Center,
        };
        Self {
            anchor,
            side,
            align,
            gap: 0.0,
            viewport,
            direction,
        }
    }

    /// The anchoring with `gap` logical pixels between the anchor and the panel.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// The anchoring with the panel aligned to `align`.
    pub fn align(mut self, align: AnchorAlign) -> Self {
        self.align = align;
        self
    }

    /// The largest panel [`place`](Self::place) sets down without leaving the viewport: the roomier side of the anchor along its side, the whole viewport across it.
    ///
    /// What a panel is capped to *before* it is laid out, so it can be sized by its content and placed after. The roomier side and not the side it opens on, because that side is not known until its size is — and it does not have to be: a panel that fits where it was asked to open is no bigger than the room there, and one that does not opens on the roomier side, which is this.
    pub fn room(&self) -> Size {
        let (after, before) = self.rooms();
        let along = after.max(before);
        match self.side.vertical() {
            true => Size::new(across(self.viewport.width), along),
            false => Size::new(along, across(self.viewport.height)),
        }
    }

    /// Where a panel of `size` goes and how big it may be there: the rect to draw it in, on whole pixels.
    pub fn place(&self, size: Size) -> Rect {
        let (after, before) = self.rooms();
        let vertical = self.side.vertical();
        let (along, across_size) = match vertical {
            true => (size.height, size.width),
            false => (size.width, size.height),
        };
        let asked_after = self.side.after(self.direction);
        let (asked, other) = match asked_after {
            true => (after, before),
            false => (before, after),
        };
        let stays = along <= asked || asked >= other;
        let opens_after = asked_after == stays;
        let along = along.min(if opens_after { after } else { before });

        let (a, v) = (self.anchor, self.viewport);
        let (a_start, a_extent, a_cross, a_cross_extent, v_cross, v_cross_extent) = match vertical {
            true => (a.y, a.height, a.x, a.width, v.x, v.width),
            false => (a.x, a.width, a.y, a.height, v.y, v.height),
        };
        let main = match opens_after {
            true => a_start + a_extent + self.gap,
            false => a_start - self.gap - along,
        };
        let across_size = across_size.min(across(v_cross_extent));
        let leads_from_right = vertical && self.direction == Direction::Rtl;
        let cross = match (self.align, leads_from_right) {
            (AnchorAlign::Start, false) => a_cross,
            (AnchorAlign::Start, true) => a_cross + a_cross_extent - across_size,
            (AnchorAlign::Center, _) => a_cross + (a_cross_extent - across_size) / 2.0,
            (AnchorAlign::End, false) => a_cross + a_cross_extent - across_size,
            (AnchorAlign::End, true) => a_cross,
        };
        // Slid along the edge rather than clamped blindly, so a panel wider than the viewport keeps its leading edge — where its content starts — visible: the clamp applied last wins.
        let (lowest, highest) = (
            v_cross + EDGE_MARGIN,
            v_cross + v_cross_extent - EDGE_MARGIN - across_size,
        );
        let cross = match leads_from_right {
            false => cross.min(highest).max(lowest),
            true => cross.max(lowest).min(highest),
        };
        // A centered panel lands on a half pixel whenever the two differ by an odd size, and a surface at a half pixel has soft edges and softer text.
        let (main, cross) = (main.round(), cross.round());
        match vertical {
            true => Rect::new(cross, main, across_size, along),
            false => Rect::new(main, cross, along, across_size),
        }
    }

    /// The room past the anchor's far edge along its side's axis (below it, or to its right) and before its near edge, each short of the gap and the edge margin.
    fn rooms(&self) -> (f32, f32) {
        let (a, v) = (self.anchor, self.viewport);
        let (a_start, a_end, v_start, v_end) = match self.side.vertical() {
            true => (a.y, a.y + a.height, v.y, v.y + v.height),
            false => (a.x, a.x + a.width, v.x, v.x + v.width),
        };
        let after = v_end - EDGE_MARGIN - (a_end + self.gap);
        let before = a_start - self.gap - (v_start + EDGE_MARGIN);
        (after.max(0.0), before.max(0.0))
    }
}

/// What a panel is set beside: a box, followed wherever it is drawn, or a rect read as it stands, a point being one of no size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnchorTarget {
    /// A box, followed wherever it is drawn.
    Node(NodeId),
    /// A rect, read as it stands.
    Rect(Rect),
}

/// What a panel may be set beside: a box or a rect, one held in an `Option` or in the signal a box writes its node into (`node_id:`), which sets the panel nowhere while it holds none.
pub trait IntoAnchorTarget {
    /// The target the panel is set beside, or `None` while there is none.
    fn anchor_target(&self) -> Option<AnchorTarget>;
}

impl IntoAnchorTarget for NodeId {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        Some(AnchorTarget::Node(*self))
    }
}

impl IntoAnchorTarget for Rect {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        Some(AnchorTarget::Rect(*self))
    }
}

impl<T: IntoAnchorTarget> IntoAnchorTarget for Option<T> {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        self.as_ref().and_then(T::anchor_target)
    }
}

impl IntoAnchorTarget for RwSignal<Option<NodeId>> {
    fn anchor_target(&self) -> Option<AnchorTarget> {
        self.get().map(AnchorTarget::Node)
    }
}

/// Where a box drawn in an overlay is set: beside its target on `side`, by the rule [`Anchoring`] states, kept inside the overlay and inside the rect [`within`](Self::within) names. What a box's `anchored:` takes, re-read as the box is laid out and drawn, so it follows a target that moves, a surface that is resized and a theme that changes the gap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchored {
    target: Option<AnchorTarget>,
    side: Side,
    align: Option<AnchorAlign>,
    gap: f32,
    within: Option<Rect>,
}

impl Anchored {
    /// Beside `target` on `side`, with no gap, lined up as [`Anchoring::new`] lines a panel on that side up.
    pub fn new(target: impl IntoAnchorTarget, side: Side) -> Self {
        Self {
            target: target.anchor_target(),
            side,
            align: None,
            gap: 0.0,
            within: None,
        }
    }

    /// Under `target`, starting where it starts: a menu under its button.
    pub fn below(target: impl IntoAnchorTarget) -> Self {
        Self::new(target, Side::Below)
    }

    /// Under the point `at`, in surface coordinates: a menu asked for at the pointer.
    pub fn at(at: (f32, f32)) -> Self {
        Self::below(Rect::new(at.0, at.1, 0.0, 0.0))
    }

    /// The placement with `gap` logical pixels between the anchor and the panel.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// The placement with the panel aligned to `align`.
    pub fn align(mut self, align: AnchorAlign) -> Self {
        self.align = Some(align);
        self
    }

    /// Kept inside `area` as well as inside the overlay: a menu that belongs to a pane.
    pub fn within(mut self, area: Rect) -> Self {
        self.within = Some(area);
        self
    }

    /// The placement this reads as now, following the target's box and the surface's size; `None` while there is no target, or its box is not laid out.
    pub fn anchoring(&self) -> Option<Anchoring> {
        layout_reactive::use_surface_size();
        let (anchor, direction) = match self.target? {
            AnchorTarget::Node(node) => {
                let laid = track_layout(node)?;
                laid.get();
                (anchor_rect(node, &laid), direction_at(node))
            }
            AnchorTarget::Rect(rect) => (rect, use_direction()),
        };
        let surface = anchor_viewport();
        let viewport = self
            .within
            .and_then(|area| surface.intersect(area))
            .unwrap_or(surface);
        let placed = Anchoring::new(anchor, self.side, viewport, direction).gap(self.gap);
        Some(match self.align {
            Some(align) => placed.align(align),
            None => placed,
        })
    }
}

/// What a viewport `extent` across leaves a panel once the edge margin is kept on both sides.
fn across(extent: f32) -> f32 {
    (extent - EDGE_MARGIN * 2.0).max(0.0)
}

/// The overlay's hook into priority pointer routing. Shares the same `Rc<RefCell>` child handles as the `Overlay` widget (`Child` is a cheap clonable handle), so a pointer event dispatched through the sink reaches the very same content the widget renders. `content_rect` is the content container's layout rect, used as the hit-test barrier (a full-viewport scrim blocks everything; an anchored panel only itself).
struct OverlaySinkImpl {
    content_rect: RwSignal<Rect>,
    children: RefCell<TrackedChildren>,
    // Modal (swallow every event over the barrier) vs click-through (only where a child handled it).
    blocking: bool,
    content: NodeId,
}

impl OverlaySink for OverlaySinkImpl {
    fn content_rect(&self) -> Rect {
        if !receives_input(self.content) {
            return Rect::default();
        }
        // `peek`, not `get`: routing runs during batched event dispatch, not inside a tracking effect.
        self.content_rect.peek()
    }

    fn dispatch(&self, event: &Event) -> EventResult {
        if !receives_input(self.content) {
            return withhold(event, |event| {
                dispatch_container_event(&mut self.children.borrow_mut(), event)
            });
        }
        dispatch_container_event(&mut self.children.borrow_mut(), event)
    }

    fn blocking(&self) -> bool {
        self.blocking
    }
}

/// The control an overlay was opened from: a box, one held in an `Option`, or the signal a box writes its node into (`node_id:`), naming none while it holds none.
pub trait IntoOverlayOwner {
    /// The control the overlay was opened from, or `None` while there is none.
    fn overlay_owner(&self) -> Option<NodeId>;
}

impl IntoOverlayOwner for NodeId {
    fn overlay_owner(&self) -> Option<NodeId> {
        Some(*self)
    }
}

impl IntoOverlayOwner for Option<NodeId> {
    fn overlay_owner(&self) -> Option<NodeId> {
        *self
    }
}

impl IntoOverlayOwner for RwSignal<Option<NodeId>> {
    fn overlay_owner(&self) -> Option<NodeId> {
        self.peek()
    }
}

/// What a press on a dismissable overlay away from what it holds does. Escape and Back ask it to close whichever this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressAway {
    /// Asks it to close, as Escape does: a menu, a popover, a dialog that can be set aside.
    Dismisses,
    /// Is held there and does nothing, so the overlay stays until Escape, Back or what it holds closes it: a dialog that asks for an answer.
    Holds,
}

/// The see-through sheet a dismissable overlay lays what it holds out in, by `style`, as large as the surface however much it holds: a stroke that starts on it rather than on what it holds runs `dismiss` as the button goes down, whichever button it is, when a press away [dismisses](PressAway::Dismisses) the overlay.
fn backdrop(
    style: &LayoutStyle,
    dismiss: Handler,
    press_away: PressAway,
    children: Vec<Box<dyn LayoutItem>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let sheet = crate::StyledContainer::new(
        style.clone().flex_grow(1.0).min_width(0.0).min_height(0.0),
        |_| renderer_core::RectStyle::default(),
        children,
    )?;
    Ok(match press_away {
        PressAway::Dismisses => Box::new(
            sheet
                .on_drag(move |_x, _y| dismiss.run())
                .drag_button(platform_core::PointerButton::Secondary),
        ),
        PressAway::Holds => Box::new(sheet),
    })
}

/// A top layer: its content is laid out out-of-flow, filling the viewport, and hoisted to the top at compose time — drawn above everything and free of any ancestor clip/transform. A base primitive: unstyled; wrap content in a `box` for a scrim/panel, and position it with normal flex (`align`/`justify`).
///
/// The content is a separate layout node **attached to the layout root** (the overlay host), not to the box it is declared in — so an overlay declared deep in the tree (e.g. inside a reactive `if`) still covers the whole window instead of collapsing to its parent's box. The widget hands that box only an empty placeholder, which takes no room in the flow, so it never affects sibling layout. An overlay open before its surface has been laid out — built open, with its tree — waits for the host and is attached on the first layout pass.
///
/// Every constructor takes the content as a builder the overlay runs once, where no [`Membership`](crate::Membership) is in force: a menu opened from a toolbar button holds items that are not members of that toolbar, while the theme and every ordinary context reach them as they would inline.
///
/// Positioned pointer events reach the content with priority via a thread-local overlay registry (see `ui_tree::overlay_dispatch`): a click on the overlay is routed here before the main tree walk and does not fall through to the content behind it, so a scrim that fills the viewport reads as a modal.
///
/// Variants (all are hoisted the same way, they differ in how they route clicks and where the content sits):
/// - [`Overlay::new`] — modal: blocks every click inside its content rect (a full-viewport scrim), holds the keyboard inside itself, and marks its top boxes [`Modal`](renderer_core::Modal), so a document makes the rest of the surface inert while it shows.
/// - [`Overlay::click_through`] — fills the viewport like a modal and takes no pointer, so whatever its content places anywhere on the surface leaves the tree behind it usable.
pub struct Overlay {
    // Handed to the box it is declared in: an empty placeholder when hoisted, the content itself otherwise.
    layout_node: NodeId,
    // The viewport-filling content node; `Some` and attached to the host only when hoisted.
    hoisted_content: Option<NodeId>,
    children: TrackedChildren,
    // Registry id for priority pointer routing; removed on drop.
    overlay_id: u64,
    // Focus-scope registration, withdrawn on drop alongside the pointer one.
    focus_scope: crate::focus::ScopeId,
    home: HomeSurface,
    dismissal: Option<Rc<Dismissal>>,
    _input: InputHandle,
}

/// What closes a dismissable overlay, and where on the dismiss stack it stands: within the control it was opened from once that is named, within its own content until then.
struct Dismissal {
    dismiss: Handler,
    registration: Cell<Option<DismissRegistration>>,
    within: Cell<Option<NodeId>>,
}

impl Dismissal {
    fn register_within(&self, node: NodeId) {
        drop(self.registration.take());
        self.within.set(Some(node));
        self.registration.set(Some(DismissRegistration::within(
            node,
            self.dismiss.clone(),
        )));
    }

    /// Takes the overlay off the dismiss stack while it plays its exit, so Escape and Back reach what is under it.
    fn withdraw(&self) {
        drop(self.registration.take());
    }

    /// Puts an overlay turned back mid-exit on top of the dismiss stack again.
    fn restore(&self) {
        if let Some(node) = self.within.get() {
            self.register_within(node);
        }
    }
}

impl Overlay {
    /// A modal overlay: the content fills the viewport and blocks every click behind it.
    pub fn new(
        layout_style: LayoutStyle,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::build(layout_style, content, true, None)
    }

    /// A modal overlay that something asks to close: Escape and Back run `dismiss`, which closes it by taking it out, and so does a stroke on the overlay away from what it holds when `press_away` [dismisses](PressAway::Dismisses) it — the moment a button goes down there, since a hand that presses away and keeps moving never releases over it. It takes the keyboard as it opens, onto the first stop inside it unless what it holds took the keyboard itself, showing it there only as the focus it takes over showed it, so one opened with a press shows no ring; and as it goes it gives the keyboard back to where it was, unless the keyboard went somewhere else while it was open.
    pub fn dismissable(
        layout_style: LayoutStyle,
        dismiss: impl Into<Handler>,
        press_away: PressAway,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::build(
            layout_style,
            content,
            true,
            Some((dismiss.into(), press_away)),
        )
    }

    /// An overlay whose content fills the viewport, as a modal's does, but takes no pointer of its own: an event reaches what is behind it unless a child of the content handles it. For something drawn over the whole surface that only follows what the user does, such as the label carried with a drag, or for a box set beside its trigger with [`anchored`](crate::StyledContainer::anchored) that shows because the pointer is near, such as a tooltip's bubble.
    pub fn click_through(
        layout_style: LayoutStyle,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        Self::build(layout_style, content, false, None)
    }

    fn build(
        layout_style: LayoutStyle,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
        blocking: bool,
        dismiss: Option<(Handler, PressAway)>,
    ) -> Result<Self, LayoutError> {
        let back = dismiss.as_ref().and(crate::focus::remember());
        let children = crate::children::outside_memberships(|| {
            let children = content()?;
            let children = match &dismiss {
                Some((dismiss, press_away)) => {
                    vec![backdrop(
                        &layout_style,
                        dismiss.clone(),
                        *press_away,
                        children,
                    )?]
                }
                None => children,
            };
            // Marked before the content is mounted, which draws it: a box drawn before its mark never reads it.
            if blocking && let Some(first) = children.first().map(|child| child.layout_node()) {
                for child in &children {
                    crate::annotation::mark_modal(child.layout_node(), first);
                }
            }
            Ok(children)
        })?;
        // `absolute_fill` takes the layer out of flow and sizes it to its container, which attaching to the host makes the viewport. An anchored overlay instead sizes intrinsically and moves with a transform.
        let (content, content_rect, children) = register_container(
            match dismiss {
                Some(_) => LayoutStyle::column().absolute_fill(),
                None => layout_style.absolute_fill(),
            },
            children,
        )?;
        let dismissal = dismiss.map(|(dismiss, _)| {
            let dismissal = Rc::new(Dismissal {
                dismiss,
                registration: Cell::new(None),
                within: Cell::new(None),
            });
            dismissal.register_within(content);
            dismissal
        });
        let departure = Departure::current();
        let leaving = {
            let departure = departure.clone();
            move || departure.as_ref().is_some_and(Departure::is_leaving)
        };

        // The sink shares the same child handles as the widget.
        let sink: Rc<dyn OverlaySink> = Rc::new(OverlaySinkImpl {
            content_rect,
            children: RefCell::new(children.clone()),
            blocking,
            content,
        });
        let overlay_id = register_overlay(sink);
        // Named by node rather than by the ids inside it: the children were built before this overlay existed, so ancestry has to answer at the moment Tab is pressed.
        let focus_scope = crate::focus::register_scope(content, move || !leaving(), blocking);
        let mut input = InputHandle::new();
        if blocking {
            input.answer(content, content_rect.read_only(), Answering::Watches);
        }

        let attached = attach_overlay(content);
        let back = Rc::new(Cell::new(back));
        if dismissal.is_some() {
            take_keyboard(content);
            let back = Rc::clone(&back);
            // Registered after the content is attached, so it runs while the content still hangs where the keyboard is asked about.
            reactive_core::on_cleanup(move || give_keyboard_back(content, back.get()));
        }
        if let Some(departure) = departure {
            let gone = {
                let departure = departure.clone();
                move || departure.is_leaving()
            };
            for child in &children {
                crate::annotation::withdrawn_while(child.node(), gone.clone());
            }
            let dismissal = dismissal.clone();
            let shown = Cell::new(true);
            reactive_core::effect(move || {
                let leaving = departure.is_leaving();
                if shown.replace(!leaving) == !leaving {
                    return;
                }
                let Some(dismissal) = &dismissal else {
                    return;
                };
                reactive_core::untrack(|| match leaving {
                    true => {
                        dismissal.withdraw();
                        give_keyboard_back(content, back.get());
                    }
                    false => {
                        back.set(crate::focus::remember());
                        take_keyboard(content);
                        dismissal.restore();
                    }
                });
            });
        }
        if attached {
            // An empty leaf takes no room in the flow, and left auto-sized it fills the space it is laid out in when the overlay is the root itself, which then hosts the overlay.
            let (placeholder, _r) = crate::context::new_leaf(LayoutStyle::new())?;
            layout_reactive::free_with(content, placeholder);
            let home = HomeSurface::here();
            // Only taken off the host here, and freed with its placeholder: a cleanup registered after this one may still climb to the content, as a menu giving the keyboard back does.
            reactive_core::on_cleanup(move || {
                home.with_entered(|| {
                    layout_reactive::detach_overlay(content);
                });
            });
            input.link(content, placeholder, true);
            Ok(Overlay {
                layout_node: placeholder,
                hoisted_content: Some(content),
                children,
                overlay_id,
                focus_scope,
                home,
                dismissal,
                _input: input,
            })
        } else {
            // Refused by a host that sits inside the content, so the content covers its parent rather than the viewport.
            Ok(Overlay {
                layout_node: content,
                hoisted_content: None,
                children,
                overlay_id,
                focus_scope,
                home: HomeSurface::here(),
                dismissal,
                _input: input,
            })
        }
    }
}

/// Takes the keyboard into `content` as a dismissable overlay opens, unless what it holds took it already.
fn take_keyboard(content: NodeId) {
    if !crate::focus::holds_within(content) {
        crate::focus::pass_to_first_in(content);
    }
}

/// Gives the keyboard back to `back` as a dismissable overlay goes, unless it went somewhere else while the overlay was open.
fn give_keyboard_back(content: NodeId, back: Option<crate::focus::Remembered>) {
    if let Some(back) = back
        && crate::focus::left_within(content)
    {
        back.restore();
    }
}

impl Overlay {
    /// Declares the control this overlay was opened from, which stays in what a reader is told while the overlay holds focus inside itself. See [`focus::set_scope_owner`](crate::focus::set_scope_owner).
    pub fn owned_by(self, owner: impl IntoOverlayOwner) -> Self {
        let Some(owner) = owner.overlay_owner() else {
            return self;
        };
        crate::focus::set_scope_owner(self.focus_scope, owner);
        if let Some(dismissal) = &self.dismissal {
            dismissal.register_within(owner);
        }
        for child in &self.children {
            crate::annotation::modal_opened_from(child.node(), owner);
        }
        self
    }

    /// The node its content actually hangs from, which is the hoisted one unless the host refused it. What a caller asks for to reason about the content by ancestry — autofocusing what is inside it, say — since [`layout_node`](LayoutItem::layout_node) is an empty placeholder once hoisted.
    pub fn content_node(&self) -> NodeId {
        self.hoisted_content.unwrap_or(self.layout_node)
    }
}

impl LayoutItem for Overlay {
    fn layout_node(&self) -> NodeId {
        self.layout_node
    }

    /// Reached through the overlay registry ahead of the tree walk, so its in-tree node never covers its siblings, which matters when the host refused the content and it is laid out in place.
    fn occludes(&self) -> bool {
        false
    }
}

impl Component for Overlay {
    fn view(&self) -> RenderNode {
        // A root of its own, it is not hidden by a box hiding where it was declared unless it asks.
        if track_hidden(self.layout_node) {
            return RenderNode::Empty;
        }
        let boundaries = self.children.iter().map(|c| c.segment.boundary());
        RenderNode::overlay(boundaries)
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        // Positioned pointer events already arrive with priority through the overlay registry, so dispatching them here too would double-fire. Non-positioned ones still flow through the tree.
        if matches!(
            event,
            Event::PointerPressed { .. }
                | Event::PointerMoved { .. }
                | Event::PointerReleased { .. }
        ) {
            return EventResult::Ignored;
        }
        if !receives_input(self.content_node()) {
            return withhold(event, |event| {
                dispatch_container_event(&mut self.children, event)
            });
        }
        dispatch_container_event(&mut self.children, event)
    }

    fn debug_name(&self) -> &'static str {
        "Overlay"
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.home.with_entered(|| {
            unregister_overlay(self.overlay_id);
            crate::focus::unregister_scope(self.focus_scope);
        });
    }
}

#[cfg(test)]
#[path = "overlay.test.rs"]
mod tests;

#[cfg(test)]
#[path = "overlay.exit.test.rs"]
mod exit_tests;

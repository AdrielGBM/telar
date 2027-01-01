//! [`SurfaceFrame`]: a [`NestedCanvas`] placed in another tree, as one of its widgets.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use geometry_core::{Rect, Size, Transform};
use layout_core::{LayoutError, LayoutStyle, NodeId};
use layout_reactive::RelayoutHook;
use platform_core::{ConsumedKeys, Event, ImeTarget, PointerButton, SurfaceKey, WindowCommand};
use reactive_core::{OwnerId, dispose_owner, effect, owner_scope};
use ui_tree::{Component, EventResult, RenderNode};

use crate::focus::{self, FocusId, Keyboard};
use crate::frame_focus::{FrameFocus, Inside, KeyRoute};
use crate::layout_item::LayoutItem;
use crate::layout_leaf::LayoutLeaf;
use crate::surface_canvas::{NestedCanvas, SurfaceCanvas, composite_surface};
use crate::surface_context::{HomeSurface, Surface};

/// A [`NestedCanvas`] drawn where the layout puts this widget, at the canvas's [`scale`](SurfaceCanvas::scale).
///
/// The canvas keeps its own world, so whatever opens inside it stays inside it: a dialog covers the frame and is clipped to it, Escape reaches the frame's dismiss stack and not the page's, and its size, safe area and breakpoints are the frame's.
///
/// - **Pointer.** A press inside the frame, the moves and wheel over it, and every move and release of a gesture that began inside it reach the canvas, mapped into its coordinates; the surface's overlays see them first. A pointer leaving the frame reaches it as [`Event::CursorLeft`].
/// - **Drags.** A drag hovering the frame, a file from another application included, and what is dropped on it reach the canvas the same way, and what the canvas would take of it is answered to the window; one leaving the frame, or passing under something drawn over it, reaches it as [`Event::DragLeft`]. A drag begun inside is the window's, and its end is told inside.
/// - **Keyboard.** The frame is one stop in the outer tab order and holds the keys while it has focus: a press inside it takes focus, arriving by Tab hands focus to the first focusable inside and arriving by Shift+Tab to the last, and leaving it clears focus inside, unless what moved it there was [driven from outside](NestedCanvas::drive_from_outside). Tab moves among the focusables inside and, past the last, on to the stop after the frame, as Shift+Tab past the first does to the stop before it, so the keyboard is never trapped in a canvas; a modal open inside holds Tab within itself until it closes. A key the frame holds reaches the canvas before any of the [commands](crate::StyledContainer::commands) bound around the frame, which hear only the keys the canvas left. Whether a field inside has the caret is what the outer tree hears when it asks [`text_entry_focused`](crate::focus::text_entry_focused).
/// - **Window.** The canvas has no window: only the pointer shapes and the drags it asks for reach the real one.
pub struct SurfaceFrame {
    canvas: Rc<NestedCanvas>,
    home: HomeSurface,
    leaf: LayoutLeaf,
    focus: FrameFocus,
    hovered: Cell<bool>,
    /// Whether the canvas was last told of a drag hovering it.
    dragged_over: Cell<bool>,
    captured: Cell<bool>,
    _relayout: RelayoutHook,
    // What the frame keeps in step with the outer tree, freed with the frame rather than with the scope it was built in.
    owner: OwnerId,
}

#[derive(Clone, Copy, PartialEq)]
enum Sizing {
    Filling,
    Sized,
}

impl SurfaceFrame {
    /// A frame whose box `style` decides; the canvas's logical size follows it, as the box divided by the canvas's scale — a responsive canvas.
    pub fn filling(canvas: Rc<NestedCanvas>, style: LayoutStyle) -> Result<Self, LayoutError> {
        Self::build(canvas, style, Sizing::Filling)
    }

    /// A frame whose box is the canvas's logical size times its scale, kept so as either changes — a device of a fixed size, zoomed. `style` places the box; its width and height are the canvas's to decide.
    pub fn sized(canvas: Rc<NestedCanvas>, style: LayoutStyle) -> Result<Self, LayoutError> {
        Self::build(canvas, style, Sizing::Sized)
    }

    /// The canvas the frame draws.
    pub fn canvas(&self) -> &Rc<NestedCanvas> {
        &self.canvas
    }

    fn build(
        canvas: Rc<NestedCanvas>,
        style: LayoutStyle,
        sizing: Sizing,
    ) -> Result<Self, LayoutError> {
        let leaf = LayoutLeaf::register(match sizing {
            Sizing::Filling => style.clone(),
            Sizing::Sized => sized_style(style.clone(), canvas.size_now(), canvas.scale_now()),
        })?;
        let focus = FrameFocus::register(
            leaf.node,
            SurfaceKey(canvas.surface().handle().raw()),
            Rc::downgrade(&canvas),
        );
        let id = focus.id();
        let surface = Rc::downgrade(canvas.surface());

        let relayout = layout_reactive::on_relayout({
            let canvas = Rc::downgrade(&canvas);
            let rect = leaf.rect;
            let laid_out = Cell::new(None);
            move || {
                if let Some(canvas) = canvas.upgrade() {
                    keep_up(&canvas, rect.peek(), sizing, &laid_out);
                }
            }
        });

        let scope = owner_scope();
        follow_inner_focus(id, surface);
        follow_scale_factor(&canvas);
        if sizing == Sizing::Sized {
            follow_canvas_size(&canvas, leaf.node, style);
        }
        let owner = scope.id();
        drop(scope);

        Ok(Self {
            canvas,
            home: HomeSurface::here(),
            leaf,
            focus,
            hovered: Cell::new(false),
            dragged_over: Cell::new(false),
            captured: Cell::new(false),
            _relayout: relayout,
            owner,
        })
    }

    fn placement_now(&self) -> Transform {
        placement(self.leaf.rect.peek(), self.canvas.scale_now())
    }

    fn forward(&self, event: &Event) -> EventResult {
        let result = self.canvas.dispatch(event);
        forward_pointer_shape(&self.canvas);
        result
    }

    /// Hands the canvas an event of the window's that may begin a drag or answer one, and the window what the canvas asked of it about drags.
    fn forward_drag(&self, event: &Event) -> EventResult {
        // What the canvas asked for while the window was handing it nothing, as a scripted play makes it, is no answer to this event.
        forward_pointer_shape(&self.canvas);
        let result = self.canvas.dispatch(event);
        for command in self.canvas.take_window_commands() {
            if command.is_about_drags() || matches!(command, WindowCommand::SetCursor(_)) {
                platform_core::push_window_command(command);
            }
        }
        result
    }

    /// A drag at a point of the window, hovering or dropped: the canvas's while it is over the frame with nothing drawn over that, and otherwise told as having left it.
    fn dragged(&self, event: &Event, inside: bool) -> EventResult {
        if !inside || crate::pointer::pointer_occluded() {
            return self.drag_left();
        }
        self.dragged_over
            .set(matches!(event, Event::DragOver { .. }));
        self.forward_drag(event)
    }

    fn drag_left(&self) -> EventResult {
        if self.dragged_over.replace(false) {
            self.forward_drag(&Event::DragLeft);
        }
        EventResult::Ignored
    }

    fn press(&self, event: &Event, button: PointerButton) -> EventResult {
        self.captured.set(true);
        self.hovered.set(true);
        if button == PointerButton::Primary {
            focus::request_from_pointer(self.focus.id());
        }
        self.forward(event)
    }

    fn moved(&self, event: &Event, inside: bool) -> EventResult {
        let was_hovered = self.hovered.replace(inside);
        if inside || self.captured.get() {
            return self.forward_drag(event);
        }
        if was_hovered {
            self.forward(&Event::CursorLeft);
        }
        EventResult::Ignored
    }

    /// A box event or a screen reader's action for a box drawn inside this frame, or inside a frame nested in it. Focus either moved onto a box in there brings the frame the outer focus too, so the keys that follow reach the box.
    fn in_surface(&self, event: &Event) -> EventResult {
        let result = self.canvas.dispatch_in_surface(event);
        if result == EventResult::Handled {
            self.focus.follow_inside();
        }
        result
    }

    /// Tab inside the canvas, and once it steps past the canvas's last focusable or Shift+Tab past its first, on through the outer tree from the frame.
    fn tab(&self, event: &Event) -> EventResult {
        self.focus.tab(event);
        forward_pointer_shape(&self.canvas);
        EventResult::Handled
    }
}

/// The canvas a frame draws, as its focus stop drives it: gone with the canvas, it holds nothing and takes nothing.
impl Keyboard for Weak<NestedCanvas> {
    fn text_entry_focused(&self) -> Option<bool> {
        Some(self.upgrade()?.text_entry_focused())
    }

    fn consumed_keys(&self) -> Option<ConsumedKeys> {
        Some(self.upgrade()?.consumed_keys())
    }

    fn command_keys(&self) -> Option<ConsumedKeys> {
        Some(self.upgrade()?.command_keys())
    }
}

impl Inside for Weak<NestedCanvas> {
    fn arrive(&self, backwards: bool) {
        if let Some(canvas) = self.upgrade() {
            canvas.arrive(backwards);
        }
    }

    fn tab(&self, key: &Event) -> bool {
        self.upgrade().is_some_and(|canvas| canvas.tab(key))
    }

    fn take_keyboard(&self) {
        if let Some(canvas) = self.upgrade() {
            canvas.with_entered(focus::take_keyboard);
        }
    }

    fn blur(&self) {
        if let Some(canvas) = self.upgrade()
            && !canvas.with_entered(focus::is_only_shown)
        {
            canvas.blur();
        }
    }

    fn holds_focus(&self) -> bool {
        self.upgrade().is_some_and(|canvas| canvas.holds_focus())
    }

    fn ime_target(&self) -> Option<(ImeTarget, Transform)> {
        let canvas = self.upgrade()?;
        Some((canvas.ime_target()?, zoom(canvas.scale_now())))
    }
}

impl LayoutItem for SurfaceFrame {
    fn layout_node(&self) -> NodeId {
        self.leaf.node
    }
}

impl Component for SurfaceFrame {
    fn view(&self) -> RenderNode {
        self.leaf.at_layout_position(composite_surface(
            zoom(self.canvas.scale()),
            self.canvas.size(),
            [self.canvas.boundary()],
        ))
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let rect = self.leaf.rect.peek();
        self.canvas.set_placement(self.placement_now());
        let inside = |x: f64, y: f64| rect.contains(x as f32, y as f32);
        match self.focus.key_route(event) {
            Some(KeyRoute::Tab) => return self.tab(event),
            Some(KeyRoute::Inside) => return self.forward(event),
            Some(KeyRoute::Outside) => return EventResult::Ignored,
            None => {}
        }
        match event {
            Event::PointerPressed { x, y, button, .. } if inside(*x, *y) => {
                self.press(event, *button)
            }
            Event::PointerMoved { x, y, .. } => self.moved(event, inside(*x, *y)),
            Event::PointerReleased { .. } => {
                self.captured.set(false);
                self.forward(event)
            }
            Event::Scrolled { x, y, .. } | Event::ScrollEnded { x, y } if inside(*x, *y) => {
                self.forward(event)
            }
            Event::CursorLeft if self.hovered.replace(false) => {
                self.forward(event);
                EventResult::Ignored
            }
            Event::DragOver { x, y, .. } | Event::Dropped { x, y, .. } => {
                self.dragged(event, inside(*x, *y))
            }
            Event::DragLeft => self.drag_left(),
            Event::InSurface { .. } => self.in_surface(event),
            // What everything in the window hears, so the frame passes it on and never keeps it from the siblings after it.
            Event::ModifiersChanged { .. }
            | Event::FocusChanged { .. }
            | Event::CursorEntered
            | Event::ScaleFactorChanged { .. }
            | Event::SystemPreferencesChanged { .. }
            | Event::DragEnded { .. } => {
                self.canvas.dispatch_tree(event);
                EventResult::Ignored
            }
            _ => EventResult::Ignored,
        }
    }

    fn debug_name(&self) -> &'static str {
        "SurfaceFrame"
    }
}

impl Drop for SurfaceFrame {
    fn drop(&mut self) {
        self.home.with_entered(|| dispose_owner(self.owner));
    }
}

fn zoom(scale: f32) -> Transform {
    Transform::scale_around(scale, scale, 0.0, 0.0)
}

fn placement(rect: Rect, scale: f32) -> Transform {
    zoom(scale).then(Transform::translate(rect.x, rect.y))
}

fn sized_style(style: LayoutStyle, size: Size, scale: f32) -> LayoutStyle {
    style.width(size.width * scale).height(size.height * scale)
}

/// Run after every layout pass of the tree around the frame, which is what gives the frame its box: places the canvas there, lays it out when its size changed and otherwise picks up what its own changes dirtied.
fn keep_up(canvas: &SurfaceCanvas, rect: Rect, sizing: Sizing, laid_out: &Cell<Option<Size>>) {
    let scale = canvas.scale_now();
    canvas.set_placement(placement(rect, scale));
    let size = match sizing {
        Sizing::Filling => Size::new(rect.width / scale, rect.height / scale),
        Sizing::Sized => canvas.size_now(),
    };
    if laid_out.replace(Some(size)) != Some(size) {
        canvas.resize(size);
    }
    canvas.relayout_if_dirty();
    forward_pointer_shape(canvas);
}

/// The pointer shape is all a surface may ask of the window around it at any moment; a title bar's drag or close inside a frame is the frame's content, not the window's.
fn forward_pointer_shape(canvas: &SurfaceCanvas) {
    for command in canvas.take_window_commands() {
        if let WindowCommand::SetCursor(_) = command {
            platform_core::push_window_command(command);
        }
    }
}

/// Brings the frame the outer focus whenever focus moves onto a box inside, however it moved there — a press, a play step, a field focusing itself — so the box that shows the focus is the one the keys reach. The frame only follows: whether focus out here shows its ring is left to the last press or key out here, so a press inside does not leave the surface around showing the keyboard's ring on what it opens next.
fn follow_inner_focus(id: FocusId, surface: Weak<Surface>) {
    effect(move || {
        let Some(surface) = surface.upgrade() else {
            return;
        };
        let held_inside = surface.with_entered(|| focus::current().is_some());
        // `pass_to` reads the outer focus without subscribing, so losing it out here never takes it back.
        if held_inside {
            focus::pass_to(id);
        }
    });
}

/// Keeps the canvas at the device pixels one of its units covers where it is drawn: the surface around's factor times the canvas's zoom, so what inside rasterizes ahead of drawing does so at the size it is shown.
fn follow_scale_factor(canvas: &Rc<NestedCanvas>) {
    let canvas = Rc::downgrade(canvas);
    effect(move || {
        let Some(canvas) = canvas.upgrade() else {
            return;
        };
        let factor = layout_reactive::use_surface_scale_factor() * canvas.scale();
        canvas.with_entered(|| layout_reactive::set_surface_scale_factor(factor));
    });
}

fn follow_canvas_size(canvas: &Rc<NestedCanvas>, node: NodeId, style: LayoutStyle) {
    let canvas = Rc::downgrade(canvas);
    effect(move || {
        let Some(canvas) = canvas.upgrade() else {
            return;
        };
        let style = sized_style(style.clone(), canvas.size(), canvas.scale());
        layout_reactive::set_layout_style(node, style);
    });
}

#[cfg(test)]
#[path = "surface_frame.test.rs"]
mod tests;

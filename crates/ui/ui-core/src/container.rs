//! [`Container`]: the plain flex box — children, an optional tap gesture, and nothing painted.

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::{Event, PointerButton};
use reactive_core::{ReadSignal, RwSignal};
use renderer_core::{Declared, PointerReach};
use ui_tree::{Component, EventResult, RenderNode};

use crate::child_host::{ChildSlot, DynHost};
use crate::context::{layout_signal, new_container};
use crate::input_region::{self, Answering, InputHandle, InputMode};
use crate::layout_item::{LayoutItem, TrackedChildren, register_container};
use crate::pointer::dispatch_container_event;
use crate::press::{Press, PressGesture};
use crate::{Handler, KeptHandler};

/// The plain flex box: children, an optional tap gesture, and nothing painted.
pub struct Container {
    node: NodeId,
    rect: ReadSignal<Rect>,
    // Empty when `dyn_host` is set: a container holding a reactive region routes every child through the host so they interleave in the layout node.
    children: TrackedChildren,
    dyn_host: Option<DynHost>,
    // Optional tap gesture so a plain row/col can be pressable; children still hit-test first.
    press: PressGesture,
    // What the box is, where it is more than a box. `None` reads it from what the box does.
    role: Option<renderer_core::Role>,
    input: InputHandle,
    input_mode: InputMode,
}

impl Container {
    /// A box that lays out `children` by `layout_style` and paints nothing: what a view's `col`, `row` and `grid` build, from [`LayoutStyle::column`] or [`LayoutStyle::row`] plus their attributes. A box that paints or takes focus is a [`StyledContainer`](crate::StyledContainer).
    pub fn new(
        layout_style: LayoutStyle,
        children: Vec<Box<dyn LayoutItem>>,
    ) -> Result<Self, LayoutError> {
        let (node, rect, children) = register_container(layout_style, children)?;
        Ok(Container {
            node,
            rect,
            children,
            dyn_host: None,
            press: PressGesture::default(),
            role: None,
            input: InputHandle::new(),
            input_mode: InputMode::Auto,
        })
    }

    /// A container whose children are a mix of static widgets and reactive fragments (`ChildSlot`s). The fragments reconcile into this container's own node, those standing in one another included, so their items are real siblings of the static children and inherit this container's flex direction/gap — the transparent `for`/`if` path.
    pub fn from_slots(
        layout_style: LayoutStyle,
        slots: Vec<ChildSlot>,
    ) -> Result<Self, LayoutError> {
        let slots = match crate::child_host::fixed(slots) {
            Ok(children) => return Self::new(layout_style, children),
            Err(slots) => slots,
        };
        let node = new_container(layout_style, &[])?;
        let rect = layout_signal(node).expect("new_container always registers a signal");
        let dyn_host = DynHost::build(node, slots);
        Ok(Container {
            node,
            rect,
            children: Vec::new(),
            dyn_host: Some(dyn_host),
            press: PressGesture::default(),
            role: None,
            input: InputHandle::new(),
            input_mode: InputMode::Auto,
        })
    }

    fn dispatch_children(&mut self, event: &Event) -> EventResult {
        match &self.dyn_host {
            Some(host) => host.dispatch(event),
            None => dispatch_container_event(&mut self.children, event),
        }
    }

    /// Says what the text below this container looks like — everything under it, not the container itself, which draws no text at all.
    ///
    /// Re-run when a signal the declaration read changes, and withdrawn when this container goes, so a subtree that is rebuilt does not inherit from the one it replaced.
    pub fn declaring(self, declared: impl Fn() -> Declared + 'static) -> Self {
        let node = self.node;
        reactive_core::effect(move || crate::inherit::declare(node, declared()));
        self
    }

    /// Keeps this container's layout style in step with the reactive state it was built from — see [`StyledContainer::styled_by`](crate::StyledContainer::styled_by), which is the same thing on a box that also paints.
    pub fn styled_by(self, style: impl Fn() -> LayoutStyle + 'static) -> Self {
        let node = self.node;
        crate::styled_container::style_follows(node, style);
        self
    }

    /// Keeps `text` at what this box knows of its text — see [`StyledContainer::track_text`](crate::StyledContainer::track_text).
    pub fn track_text(self, text: RwSignal<crate::BoxText>) -> Self {
        crate::styled_container::text_follows(self.node, text);
        self
    }

    /// What this box *is*, beyond a box: a region of the screen, a list, a heading.
    ///
    /// Only a description — it does not make the box focusable, because a region is not something the keyboard stops at. A control says so with [`StyledContainer::stop`](crate::StyledContainer::stop), which declares the role *and* joins the tab order.
    ///
    /// What it buys: a screen reader that can jump between the regions of a screen, and a document backend that writes `<nav>` where a box said it was the navigation. A target that has no use for it drops it.
    pub fn role(mut self, role: renderer_core::Role) -> Self {
        crate::text_selection::given_role(self.node, &role);
        self.role = Some(role);
        self
    }

    /// [`role`](Self::role) for a role worked out when the box is built: `None` leaves the box with no role. It only describes, whatever the role, as [`StyledContainer::maybe_described_role`](crate::StyledContainer::maybe_described_role) does. See [`IntoRole`](crate::IntoRole).
    pub fn maybe_described_role(self, role: impl crate::IntoRole) -> Self {
        match role.into_role() {
            Some(role) => self.role(role),
            None => self,
        }
    }

    /// Make the container itself pressable: `f(press)` fires on a tap (release, not press) inside it; a child widget that handles the press wins, and a scroll gesture started on it does not fire it. [`Press`] tells whether the press opens a link, which a plain container never does.
    pub fn on_press(self, f: impl Fn(Press) + 'static) -> Self {
        self.pressed(KeptHandler::from(f))
    }

    /// [`on_press`](Self::on_press) for a handler the caller may not have supplied.
    ///
    /// Markup hands this form any `on_press:` whose value is not a closure literal, through [`IntoHandler`](crate::IntoHandler), which is how a wrapper component forwards its own handler. `None` leaves the container untouched: a no-op handler would still report the tap `Handled`, turning a display-only row into one that swallows it.
    #[track_caller]
    pub fn maybe_on_press(self, on_press: Option<Handler<fn(Press)>>) -> Self {
        match on_press {
            Some(on_press) => self.pressed(on_press.keep()),
            None => self,
        }
    }

    fn pressed(mut self, on_press: KeptHandler<fn(Press)>) -> Self {
        self.press.set(on_press);
        self.mark_interactive();
        self
    }

    fn mark_interactive(&mut self) {
        debug_assert_ne!(
            self.input_mode,
            InputMode::Transparent,
            "an input_transparent box cannot answer the pointer: its handlers claim its rect"
        );
        self.input.answer(self.node, self.rect, Answering::Operated);
    }

    /// Lets the pointer through this box to what is beneath it while its children still draw and answer for themselves — see [`StyledContainer::input_transparent`](crate::StyledContainer::input_transparent), which is the same thing on a box that also paints.
    pub fn input_transparent(mut self) -> Self {
        debug_assert!(
            !self.press.is_set(),
            "an input_transparent box cannot answer the pointer: its handlers claim its rect"
        );
        self.input_mode = InputMode::Transparent;
        self.input
            .declare(self.node, self.rect, InputMode::Transparent);
        self
    }

    /// A bare flex column over `children`: a view's `col` with no attributes.
    pub fn column(children: Vec<Box<dyn LayoutItem>>) -> Result<Self, LayoutError> {
        Self::new(LayoutStyle::new().flex_column(), children)
    }
}

impl LayoutItem for Container {
    fn layout_node(&self) -> NodeId {
        self.node
    }

    fn occludes(&self) -> bool {
        self.input_mode != InputMode::Transparent
    }
}

impl Component for Container {
    fn view(&self) -> RenderNode {
        // Each child is its own segment, referenced by a cheap `Rc` clone, so this `view()` neither re-runs them nor subscribes to their signals.
        let content = match &self.dyn_host {
            Some(host) => RenderNode::group(host.child_boundaries(&[])),
            None => RenderNode::group(
                crate::layout_item::paint_order(self.children.iter().collect(), &[])
                    .into_iter()
                    .map(|c| c.segment.boundary()),
            ),
        };
        // A transparent box still owns a layout node, and its children are laid out by it, so attaching them to its parent would put them in the wrong flow.
        let role = crate::element::role_of(self.role.as_ref(), self.press.activates());
        let element = crate::element::for_target(self.node, role.clone(), || {
            let mut semantics = renderer_core::Semantics::of(role);
            semantics.pointer = match self.input_mode {
                InputMode::Transparent => PointerReach::Passed,
                InputMode::Opaque => PointerReach::Taken,
                InputMode::Auto if self.press.is_set() => PointerReach::Taken,
                InputMode::Auto => PointerReach::Inherited,
            };
            crate::element::with_semantics(self.node, semantics)
        });
        crate::element::holding(element, [content])
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        // No tap handler, so this is pure child routing.
        if !self.press.is_set() {
            return self.dispatch_children(event);
        }
        let rect = self.rect.get();
        match event {
            Event::PointerMoved { .. } => {
                self.press.track_move(event);
                self.dispatch_children(event)
            }
            Event::PointerPressed {
                button: PointerButton::Primary,
                ..
            } => {
                if self.dispatch_children(event) == EventResult::Handled {
                    self.press.cancel();
                    return EventResult::Handled;
                }
                self.press.arm(
                    event,
                    rect,
                    input_region::target_for(self.node, rect, event),
                )
            }
            Event::PointerReleased {
                button: PointerButton::Primary,
                ..
            } => {
                if self.dispatch_children(event) == EventResult::Handled {
                    self.press.cancel();
                    return EventResult::Handled;
                }
                self.press.release(
                    event,
                    rect,
                    input_region::target_for(self.node, rect, event),
                )
            }
            Event::Scrolled { .. } => {
                let (child, scrolled) =
                    crate::press::scrolled_within(|| self.dispatch_children(event));
                if scrolled {
                    self.press.cancel();
                }
                child
            }
            // Neither delivers the release a tap needs, and a press left armed would pair with the next release and fire a click nobody made.
            Event::CursorLeft | Event::FocusChanged { is_focused: false } => {
                self.press.cancel();
                self.dispatch_children(event)
            }
            _ => self.dispatch_children(event),
        }
    }

    fn debug_name(&self) -> &'static str {
        "Container"
    }
}

#[cfg(test)]
#[path = "container.test.rs"]
mod tests;

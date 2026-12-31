//! [`FixedLayer`]: boxes that stand against the surface over the page, out of its flow and its scroll, and take the pointer only where they are.

use std::cell::RefCell;
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::Event;
use renderer_core::Semantics;
use ui_tree::{
    Component, EventResult, OverlaySink, RenderNode, register_overlay, unregister_overlay,
};

use crate::context::{new_leaf, stand_against_surface};
use crate::input_region::{
    InputHandle, pointable, receives_input, use_hidden, visible_rect, withhold,
};
use crate::layout_item::{LayoutItem, TrackedChildren, register_container};
use crate::pointer::dispatch_container_event;
use crate::pointer_trace;
use crate::surface_context::HomeSurface;

/// A non-modal layer fixed to the surface, drawn over the primary scroll: a bar that stays at the top of the window while the page scrolls under it.
///
/// Its content is a layout root of its own, laid out at the surface's size and origin from the first frame (see [`layout_reactive::lay_out_against_surface`]), so `align`/`justify`/`pad` and the children's own sizes place its boxes against the surface. The page never scrolls it, its sticky boxes never cover it, and it takes no room where it is declared.
///
/// It is not a modal, which is what sets it apart from an [`Overlay`](crate::Overlay):
///
/// - **Pointer.** It is hit-tested before the page, but only over its children's boxes. A press anywhere else, the empty part of the surface it spans included, reaches the page under it.
/// - **Keyboard.** Its focusables keep their place in the Tab order, where the layer was declared, and focus walks in and out of it freely.
/// - **Stacking.** It is drawn over every box of the page, sticky ones included, and under every overlay, whatever order the two were declared in. Layers among themselves stack in the order they were declared.
/// - **Arrival.** A box of it that stands against the top or the bottom edge of the surface, and not both, is a bar over that edge, and a [`ScrollPage`](crate::ScrollPage) that declares no arrival margin of its own stops what it brings into view short of it.
///
/// Like an overlay, its content inherits from where it is declared, as a scroll's content inherits from its area: a `theme:`, a text style, a `dir:` or a `lang:` around the layer reaches it, though its boxes are placed against the surface. Unlike that, its content is built where no [`Membership`](crate::Membership) is in force: a button in a layer declared inside a toolbar is drawn over the page, not in the toolbar, so it is no member of it, while every ordinary context still reaches it.
pub struct FixedLayer {
    /// What its parent holds where it was declared: a box out of the flow and of no size, which takes no room and adds no gap.
    place: NodeId,
    content: NodeId,
    children: TrackedChildren,
    overlay_id: u64,
    home: HomeSurface,
    _input: InputHandle,
    _covers: crate::scroll_viewports::LayerRegistration,
}

impl FixedLayer {
    /// A layer laid out by `layout_style` against the surface, holding what `content` builds, which it runs once.
    pub fn new(
        layout_style: LayoutStyle,
        content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Self, LayoutError> {
        let children =
            crate::children::outside_memberships(|| crate::presence::on_own_layer(content))?;
        let (content, _rect, children) = register_container(layout_style, children)?;
        let (place, _rect) = new_leaf(LayoutStyle::new().absolute().width(0.0).height(0.0))?;
        let input = stand_against_surface(content, place)?;
        let sink: Rc<dyn OverlaySink> = Rc::new(LayerSink {
            children: RefCell::new(children.clone()),
            content,
        });
        let overlay_id = register_overlay(sink);
        let covers = crate::scroll_viewports::register_layer(
            children.iter().map(|child| child.node()).collect(),
        );
        Ok(Self {
            place,
            content,
            children,
            overlay_id,
            home: HomeSurface::here(),
            _input: input,
            _covers: covers,
        })
    }

    /// The root its boxes hang from, laid out against the surface.
    pub fn content_node(&self) -> NodeId {
        self.content
    }

    /// Keeps the layer's own layout style — the one [`new`](Self::new) took, which places its boxes against the surface — in step with the reactive state it was built from. The place where the layer was declared keeps taking no room.
    pub fn styled_by(self, style: impl Fn() -> LayoutStyle + 'static) -> Self {
        crate::styled_container::style_follows(self.content, style);
        self
    }
}

/// The layer's hook into priority pointer routing, sharing the widget's child handles.
struct LayerSink {
    children: RefCell<TrackedChildren>,
    content: NodeId,
}

impl OverlaySink for LayerSink {
    fn content_rect(&self) -> Rect {
        self.children
            .borrow()
            .iter()
            .filter_map(|child| visible_rect(child.node()))
            .reduce(Rect::union)
            .unwrap_or_default()
    }

    fn dispatch(&self, event: &Event) -> EventResult {
        let mark = pointer_trace::mark(event);
        let result = crate::focus_mode::point(event, |event| {
            dispatch_container_event(&mut self.children.borrow_mut(), event)
        });
        mark.landed(self.content);
        result
    }

    fn hits(&self, x: f32, y: f32) -> bool {
        receives_input(self.content)
            && self
                .children
                .borrow()
                .iter()
                .any(|child| receives_input(child.node()) && pointable(child.node(), x, y))
    }

    fn fixed(&self) -> bool {
        true
    }

    fn drawn_boxes(&self) -> Vec<Rect> {
        match receives_input(self.content) {
            true => crate::overlay::standing_boxes(vec![self.content]),
            false => Vec::new(),
        }
    }
}

impl LayoutItem for FixedLayer {
    fn layout_node(&self) -> NodeId {
        self.place
    }

    /// Reached through the overlay registry ahead of the tree walk; its place in the tree covers nothing.
    fn occludes(&self) -> bool {
        false
    }
}

impl Component for FixedLayer {
    fn view(&self) -> RenderNode {
        let place = crate::element::for_target(self.place, renderer_core::Role::Group, || {
            crate::element::with_semantics(self.place, Semantics::group())
        });
        // Its content is a root of its own, so a box hiding the place it was declared in does not hide it on its own.
        if use_hidden(self.place) {
            return RenderNode::element(place, []);
        }
        let content = crate::element::for_target(self.content, renderer_core::Role::Group, || {
            crate::element::fixed_at(
                self.content,
                renderer_core::FixedAt::InPlaceOf(renderer_core::ElementId(self.place.into())),
            )
        });
        let boundaries = self.children.iter().map(|child| child.segment.boundary());
        RenderNode::group([
            RenderNode::element(place, []),
            RenderNode::fixed([crate::element::holding(content, boundaries)]),
        ])
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        // Positioned pointer events arrive through the overlay registry, in surface coordinates; the tree walk would hand them over a second time, in the page's.
        if event.point().is_some() {
            return EventResult::Ignored;
        }
        if !receives_input(self.content) {
            return withhold(event, |event| {
                dispatch_container_event(&mut self.children, event)
            });
        }
        dispatch_container_event(&mut self.children, event)
    }

    fn debug_name(&self) -> &'static str {
        "FixedLayer"
    }
}

impl Drop for FixedLayer {
    fn drop(&mut self) {
        self.home.with_entered(|| {
            unregister_overlay(self.overlay_id);
        });
    }
}

#[cfg(test)]
#[path = "fixed_layer.test.rs"]
mod tests;

//! [`Rectangle`]: the painted leaf with no children, and the simplest thing that draws.

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle};
use platform_core::Event;
use renderer_core::RectStyle;
use ui_tree::{Component, EventResult, RenderNode};

use crate::impl_leaf_widget;
use crate::layout_leaf::LayoutLeaf;

/// A painted leaf with no children: the simplest thing that draws.
pub struct Rectangle {
    leaf: LayoutLeaf,
    style: Box<dyn Fn() -> RectStyle>,
}

impl Rectangle {
    /// A rectangle laid out by `layout_style` and painted as `style` says, read each time it is drawn.
    pub fn new(
        layout_style: LayoutStyle,
        style: impl Fn() -> RectStyle + 'static,
    ) -> Result<Self, LayoutError> {
        let leaf = LayoutLeaf::register(layout_style)?;
        Ok(Self {
            leaf,
            style: Box::new(style),
        })
    }
}

impl Component for Rectangle {
    fn view(&self) -> RenderNode {
        let r = self.leaf.rect.get();
        let style = (self.style)();
        self.leaf.at_layout_position(RenderNode::rect(
            Rect {
                x: 0.0,
                y: 0.0,
                width: r.width,
                height: r.height,
            },
            style,
        ))
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }

    fn debug_name(&self) -> &'static str {
        "Rectangle"
    }
}

impl_leaf_widget!(Rectangle);

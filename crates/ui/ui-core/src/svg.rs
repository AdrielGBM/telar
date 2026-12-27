//! [`Svg`]: a vector-artwork leaf, sized by `object-fit` and optionally tinted.

use std::rc::Rc;
use std::sync::Arc;

use geometry_core::{ObjectFit, Rect};
use layout_core::{LayoutError, LayoutStyle};
use platform_core::Event;
use renderer_assets::{ArtworkStroke, SvgData};
use renderer_core::{BorderRadius, Color};
use ui_tree::{Component, EventResult, NodeVec, RenderNode};

use crate::impl_leaf_widget;
use crate::layout_item::LayoutItem;
use crate::layout_leaf::{LayoutLeaf, PictureBox};

/// A vector-artwork leaf, sized by `object-fit` and optionally tinted.
pub struct Svg {
    data: Rc<dyn Fn() -> Arc<SvgData>>,
    tint: Box<dyn Fn() -> Option<Color>>,
    stroke_width: Box<dyn Fn() -> Option<f32>>,
    stroke_in_pixels: Box<dyn Fn() -> bool>,
    fit: Box<dyn Fn() -> ObjectFit>,
    leaf: LayoutLeaf,
    picture_box: Rc<PictureBox>,
}

impl Svg {
    /// An SVG laid out by `layout_style` that draws what `data_fn` gives, tinted by `tint_fn`. A side left at `auto` is the picture's own, or worked out from its proportions where the other is set in pixels, and follows the picture as `data_fn` gives another.
    pub fn new(
        layout_style: LayoutStyle,
        data_fn: impl Fn() -> Arc<SvgData> + 'static,
        tint_fn: impl Fn() -> Option<Color> + 'static,
        fit_fn: impl Fn() -> ObjectFit + 'static,
    ) -> Result<Self, LayoutError> {
        let data: Rc<dyn Fn() -> Arc<SvgData>> = Rc::new(data_fn);
        let picture_box = {
            let data = Rc::clone(&data);
            PictureBox::new(layout_style, move || data().intrinsic_size())
        };
        let leaf = LayoutLeaf::register(picture_box.initial_style())?;
        picture_box.follow_picture(leaf.node);
        Ok(Self {
            data,
            tint: Box::new(tint_fn),
            stroke_width: Box::new(|| None),
            stroke_in_pixels: Box::new(|| false),
            fit: Box::new(fit_fn),
            leaf,
            picture_box,
        })
    }

    /// Keeps the picture's layout style, the one [`new`](Self::new) took, in step with the reactive state it was built from, as [`StyledContainer::styled_by`](crate::StyledContainer::styled_by) keeps a box's: a side it leaves out is still worked out from the picture.
    pub fn styled_by(self, style: impl Fn() -> LayoutStyle + 'static) -> Self {
        self.picture_box.styled_by(self.layout_node(), style);
        self
    }

    /// Overrides every stroked path's width, in the units the picture was drawn in, or in px where [`stroke_in_pixels`](Self::stroke_in_pixels) says so: `2` is the weight a set drawn at 2 has. Reactive like `tint`: re-read on every `view()`, so a live theme change restrokes the picture. `None` keeps the picture's own widths. A picture with no stroke, for every shape of it is filled or it is drawn as pixels for a filter, a mask, a pattern or another feature with no drawing primitive, ignores it.
    pub fn stroke_width(mut self, stroke_fn: impl Fn() -> Option<f32> + 'static) -> Self {
        self.stroke_width = Box::new(stroke_fn);
        self
    }

    /// Whether every stroke is as many px wide as its width says, and its dashes as long, whatever size the picture is drawn at, rather than growing with it. Reactive as [`stroke_width`](Self::stroke_width) is.
    pub fn stroke_in_pixels(mut self, in_pixels_fn: impl Fn() -> bool + 'static) -> Self {
        self.stroke_in_pixels = Box::new(in_pixels_fn);
        self
    }
}

impl Component for Svg {
    fn view(&self) -> RenderNode {
        let r = self.leaf.rect.get();
        let fit = (self.fit)();
        let stroke = ArtworkStroke {
            width: (self.stroke_width)(),
            in_pixels: (self.stroke_in_pixels)(),
            grid: None,
        };
        let commands = (self.data)().commands_for(r.width, r.height, (self.tint)(), stroke, fit);
        let children = NodeVec::collect(commands.iter().cloned().map(RenderNode::Primitive));
        let group = RenderNode::Group { children };
        // Cover scales the paths past the box. The renderer maps clip rects through the active matrix, so a local (0,0,w,h) clip composes with this widget's transform and any scroll.
        let node = if fit == ObjectFit::Cover {
            RenderNode::clip(
                Rect::new(0.0, 0.0, r.width, r.height),
                BorderRadius::zero(),
                [group],
            )
        } else {
            group
        };
        self.leaf
            .at_layout_position_as(renderer_core::Role::Drawing, node)
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }

    fn debug_name(&self) -> &'static str {
        "Svg"
    }
}

impl_leaf_widget!(Svg);

// Gated on `dynamic-svg`: these build `SvgData` with `from_str`, unavailable under bare `svg`.
#[cfg(all(test, feature = "dynamic-svg"))]
#[path = "svg.test.rs"]
mod tests;

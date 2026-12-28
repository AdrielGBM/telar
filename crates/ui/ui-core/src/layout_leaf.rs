//! [`LayoutLeaf`]: the shared base for a widget that measures its own content and draws at its laid-out rect.

use std::cell::RefCell;
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle, MeasureInput, NodeId};
use reactive_core::{ReadSignal, untrack, without_state};
use renderer_core::{Role, Semantics};
use ui_tree::RenderNode;

use crate::context;
use crate::styled_container::style_follows;

/// A layout node and the rect layout last gave it: what a widget that draws its own content stands on.
///
/// Public so a widget outside the kernel can be a leaf of its own rather than a composition of the kernel's, and be placed the way every kernel leaf is: through [`at_layout_position`](Self::at_layout_position), which is where a document backend learns that the box exists.
pub struct LayoutLeaf {
    /// The layout node the leaf registered.
    pub node: NodeId,
    /// The rect layout last gave the node, in logical pixels; reactive.
    pub rect: ReadSignal<Rect>,
}

impl LayoutLeaf {
    /// Registers a layout node with `layout_style` and returns the leaf standing on it, or the layout error that refused it.
    pub fn register(layout_style: LayoutStyle) -> Result<Self, LayoutError> {
        let (node, rect) = context::new_leaf(layout_style)?;
        Ok(Self { node, rect })
    }

    /// Registers a scroll container, whose content is laid out inside it but shown at the offset the widget moves it by.
    pub(crate) fn scroll(layout_style: LayoutStyle) -> Result<Self, LayoutError> {
        let (node, rect) = layout_reactive::new_scroll(layout_style)?;
        Ok(Self { node, rect })
    }

    /// A leaf sized by `measure`, which layout asks for a `(width, height)` in the space it offers. Layout only asks again once the node is dirty, so a leaf whose measure reads state calls [`mark_dirty`](crate::mark_dirty) on its node when that state changes.
    pub fn measured(
        layout_style: LayoutStyle,
        mut measure: impl FnMut(MeasureInput) -> (f32, f32) + 'static,
    ) -> Result<Self, LayoutError> {
        let (node, rect) =
            context::new_drawn_leaf(layout_style, Box::new(move |input| measure(input).into()))?;
        Ok(Self { node, rect })
    }

    /// `content`, drawn from the leaf's top-left corner, wherever layout put it.
    pub fn at_layout_position(&self, content: RenderNode) -> RenderNode {
        self.at_layout_position_as(Role::Group, content)
    }

    /// As [`Self::at_layout_position`], for text: `links`, how the keyboard reaches the links among its words, and `held`, the boxes set among them, each drawn where layout put it, after `content` and inside the leaf, where a document sets them among what it lays out.
    pub(crate) fn words_at_layout_position(
        &self,
        content: RenderNode,
        links: Option<renderer_core::WordLinks>,
        held: impl IntoIterator<Item = RenderNode>,
    ) -> RenderNode {
        if crate::conventions::reads_elements() {
            let element = crate::element::of_words(self.node, links);
            return crate::element::holding(element, std::iter::once(content).chain(held));
        }
        let r = self.rect.get();
        crate::element::holding(
            crate::element::identity_as(self.node, Semantics::of(Role::Group)),
            std::iter::once(RenderNode::translate(r.x, r.y, [content])).chain(held),
        )
    }

    /// As [`Self::at_layout_position_as`], for a picture a document can show by its address: there the box is the picture, and `content` is what every other target draws.
    pub(crate) fn picture_at_layout_position(
        &self,
        picture: impl FnOnce() -> Option<renderer_core::Picture>,
        role: Role,
        content: RenderNode,
    ) -> RenderNode {
        if crate::conventions::reads_elements()
            && let Some(picture) = picture()
        {
            let element = crate::element::showing(self.node, Semantics::of(role), picture);
            return crate::element::holding(element, [content]);
        }
        self.at_layout_position_as(role, content)
    }

    /// As [`Self::described_at_layout_position`], for a field that says what it shows while it holds the keyboard, its caret in the leaf's own coordinates. `editing` is only called on the target that reads it. See [`renderer_core::Element::editing`].
    pub(crate) fn at_layout_position_editing(
        &self,
        role: Role,
        semantics: impl FnOnce() -> Semantics,
        editing: impl FnOnce() -> renderer_core::Editing,
        content: RenderNode,
    ) -> RenderNode {
        if crate::conventions::reads_elements() {
            let element =
                crate::element::editing(self.node, semantics().with_role(role), editing());
            return crate::element::holding(element, [content]);
        }
        self.described_at_layout_position(role, semantics, content)
    }

    /// As [`Self::at_layout_position`], for a leaf that is more than a box — artwork, a bitmap — and says what it is with `role`. The role travels on every target, because the accessibility snapshot reads it along the frame's element nesting: a canvas is a picture to a reader wherever it is drawn.
    pub fn at_layout_position_as(&self, role: Role, content: RenderNode) -> RenderNode {
        self.described_at_layout_position(role, Semantics::group, content)
    }

    /// As [`Self::at_layout_position_as`], for a leaf that says more of itself than its role where the box becomes an element: `semantics`, with `role` in place of its own. `semantics` is only called on that target, so a view that builds no element is not subscribed to what it reads.
    pub(crate) fn described_at_layout_position(
        &self,
        role: Role,
        semantics: impl FnOnce() -> Semantics,
        content: RenderNode,
    ) -> RenderNode {
        // Every leaf is placed through here, which makes it the one place a document backend has to be told about them. The translation is dropped there rather than carried: it says where the box goes, which on that target is already what the element says, and emitting both stepped a row of cards diagonally down the page.
        if crate::conventions::reads_elements() {
            let element = crate::element::with_semantics(self.node, semantics().with_role(role));
            return crate::element::holding(element, [content]);
        }
        let r = self.rect.get();
        crate::element::holding(
            crate::element::identity_as(self.node, Semantics::of(role)),
            [RenderNode::translate(r.x, r.y, [content])],
        )
    }
}

/// Resolves the `auto` sides of a media leaf (img/svg) against an intrinsic size: both auto → the intrinsic size; one auto with the other a px length → derive the auto side from the intrinsic aspect ratio; a percent side is left untouched. A style that declares an `aspect` of its own keeps it over the picture's: only the width of a box with both sides auto is the intrinsic one. `intrinsic` is only evaluated when needed.
fn resolve_intrinsic_size(
    style: LayoutStyle,
    intrinsic: impl FnOnce() -> (f32, f32),
) -> LayoutStyle {
    match (style.is_width_auto(), style.is_height_auto()) {
        (true, true) if style.has_aspect() => style.width(intrinsic().0),
        _ if style.has_aspect() => style,
        (true, true) => {
            let (iw, ih) = intrinsic();
            style.width(iw).height(ih)
        }
        (true, false) => match style.height_px() {
            Some(h) => {
                let (iw, ih) = intrinsic();
                if ih > 0.0 {
                    style.width(h * iw / ih)
                } else {
                    style
                }
            }
            None => style,
        },
        (false, true) => match style.width_px() {
            Some(w) => {
                let (iw, ih) = intrinsic();
                if iw > 0.0 {
                    style.height(w * ih / iw)
                } else {
                    style
                }
            }
            None => style,
        },
        (false, false) => style,
    }
}

/// The box of a picture: the style it declares, an `auto` side worked out from the picture's own size.
pub(crate) struct PictureBox {
    declared: RefCell<Rc<dyn Fn() -> LayoutStyle>>,
    natural_size: Box<dyn Fn() -> (f32, f32)>,
}

impl PictureBox {
    /// The box declaring `style` around a picture of `natural_size`.
    pub(crate) fn new(
        style: LayoutStyle,
        natural_size: impl Fn() -> (f32, f32) + 'static,
    ) -> Rc<Self> {
        Rc::new(Self {
            declared: RefCell::new(Rc::new(move || style.clone())),
            natural_size: Box::new(natural_size),
        })
    }

    /// The style to make a node of the box with, which [`follow_picture`](Self::follow_picture) keeps up from there: what it reads is the box's to follow and not whoever builds it.
    pub(crate) fn initial_style(&self) -> LayoutStyle {
        untrack(|| self.style())
    }

    /// The style a node drawn in the box is laid out by.
    fn style(&self) -> LayoutStyle {
        let declared = Rc::clone(&self.declared.borrow());
        resolve_intrinsic_size(declared(), &self.natural_size)
    }

    /// Restyles `node` whenever what the box read of the picture's size changes: a box that read no state keeps the style it was built with, and costs no effect.
    pub(crate) fn follow_picture(self: &Rc<Self>, node: NodeId) {
        if without_state(|| self.style()).is_none() {
            self.follow(node);
        }
    }

    /// Declares `style` in place of the one the box was built with, and restyles `node` whenever what it reads changes.
    pub(crate) fn styled_by(
        self: &Rc<Self>,
        node: NodeId,
        style: impl Fn() -> LayoutStyle + 'static,
    ) {
        *self.declared.borrow_mut() = Rc::new(style);
        self.follow(node);
    }

    fn follow(self: &Rc<Self>, node: NodeId) {
        let picture_box = Rc::clone(self);
        style_follows(node, move || picture_box.style());
    }
}

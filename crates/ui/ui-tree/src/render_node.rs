//! [`RenderNode`]: what a `view()` returns, before it is flattened into draw commands.

use std::sync::Arc;

use geometry_core::{Rect, Transform};
use renderer_core::{
    BackdropBlur, BlendMode, BorderRadius, DrawCommand, PathData, PathStyle, RectStyle, Span,
    TextStyle,
};

reactive_core::dropless_thread_local! {
    static NODE_VEC_POOL: released Vec<Vec<RenderNode>> = const { Vec::new() };
}

/// A pooled `Vec<RenderNode>`, returned to the pool when it drops.
pub struct NodeVec(Vec<RenderNode>);

impl NodeVec {
    pub fn collect(iter: impl IntoIterator<Item = RenderNode>) -> Self {
        let mut v = NODE_VEC_POOL
            .with(|pool| pool.borrow_mut().pop())
            .unwrap_or_default();
        v.extend(iter);
        NodeVec(v)
    }
}

impl Drop for NodeVec {
    fn drop(&mut self) {
        let mut v = std::mem::take(&mut self.0);
        v.clear();
        NODE_VEC_POOL.with(|pool| {
            let mut pool = pool.borrow_mut();
            if pool.len() < 32 {
                pool.push(v);
            }
        });
    }
}

impl std::ops::Deref for NodeVec {
    type Target = [RenderNode];
    fn deref(&self) -> &[RenderNode] {
        &self.0
    }
}

impl IntoIterator for NodeVec {
    type Item = RenderNode;
    type IntoIter = std::vec::IntoIter<RenderNode>;
    fn into_iter(self) -> Self::IntoIter {
        // `ManuallyDrop` suppresses `NodeVec`'s `Drop`, which would return the vec to the pool.
        let mut md = std::mem::ManuallyDrop::new(self);
        let v = std::mem::take(&mut md.0);
        v.into_iter()
    }
}

/// What a `view()` returns: a draw command, a group of them, or a boundary the compositor treats specially.
pub enum RenderNode {
    Empty,
    Primitive(DrawCommand),
    Group {
        children: NodeVec,
    },
    Transform {
        matrix: Transform,
        children: NodeVec,
    },
    Clip {
        rect: Rect,
        radius: BorderRadius,
        children: NodeVec,
    },
    Layer {
        opacity: f32,
        backdrop_blur: Option<BackdropBlur>,
        blend: BlendMode,
        mask: renderer_core::LayerMask,
        children: NodeVec,
    },
    /// A rasterizer draws straight through it, since the commands inside are already positioned, and pairs one frame with the last by its identity.
    Element {
        element: std::sync::Arc<renderer_core::Element>,
        children: NodeVec,
    },
    // A portal: its subtree is hoisted to the top layer at compose time, drawn last and escaping any ancestor clip, transform or layer. Positioning is the caller's job.
    Overlay {
        children: NodeVec,
    },
    /// A layer fixed over the page: hoisted like an [`Overlay`](Self::Overlay), escaping any ancestor clip, transform or layer, but composed under every overlay whatever order the two were declared in.
    Fixed {
        children: NodeVec,
    },
    // A reactive boundary: the child segment maintains its own flattened commands via its own effect.
    Boundary {
        child: std::rc::Rc<crate::segment::Segment>,
    },
}

impl RenderNode {
    pub fn group(children: impl IntoIterator<Item = RenderNode>) -> Self {
        Self::Group {
            children: NodeVec::collect(children),
        }
    }

    /// A box painted with `style`, its corners fitted to `rect` so every backend draws the same shape, a [`BorderRadius::FULL`] corner included. A style that [paints nothing](RectStyle::paints) is no command at all, so nothing reads a box that is not drawn as one that is.
    pub fn rect(rect: Rect, mut style: RectStyle) -> Self {
        if !style.paints() {
            return Self::Empty;
        }
        style.radius = style.radius.fitted(rect.width, rect.height);
        Self::Primitive(DrawCommand::Rect {
            rect,
            style: Arc::new(style),
        })
    }

    pub fn text(text: impl Into<Arc<str>>, rect: Rect, style: TextStyle) -> Self {
        Self::Primitive(DrawCommand::Text {
            text: text.into(),
            spans: None,
            rect,
            style: Arc::new(style),
        })
    }

    /// [`text`](Self::text) with byte ranges that style themselves differently from the paragraph.
    pub fn spanned_text(
        text: impl Into<Arc<str>>,
        spans: Arc<[Span]>,
        rect: Rect,
        style: TextStyle,
    ) -> Self {
        Self::Primitive(DrawCommand::Text {
            text: text.into(),
            spans: (!spans.is_empty()).then_some(spans),
            rect,
            style: Arc::new(style),
        })
    }

    pub fn path(data: Arc<PathData>, style: PathStyle) -> Self {
        Self::Primitive(DrawCommand::Path {
            data,
            style: Arc::new(style),
        })
    }

    pub fn transform_with(
        matrix: Transform,
        children: impl IntoIterator<Item = RenderNode>,
    ) -> Self {
        Self::Transform {
            matrix,
            children: NodeVec::collect(children),
        }
    }

    /// A pure translation, which is what almost every `Transform` in a widget is: a leaf drawing its content in local coordinates and moving it to wherever the layout put it. Spelling it out as a matrix is six numbers where two are meant, and four of them have to be read to see it is not a scale or a rotation.
    pub fn translate(dx: f32, dy: f32, children: impl IntoIterator<Item = RenderNode>) -> Self {
        Self::Transform {
            matrix: Transform::translate(dx, dy),
            children: NodeVec::collect(children),
        }
    }

    /// Cuts its subtree to `rect`, which the renderer maps through the active matrix — so a widget clipping itself passes its own local box and the clip composes with whatever moved it there. Its corners are fitted to `rect` as a painted box's are.
    pub fn clip(
        rect: Rect,
        radius: BorderRadius,
        children: impl IntoIterator<Item = RenderNode>,
    ) -> Self {
        Self::Clip {
            rect,
            radius: radius.fitted(rect.width, rect.height),
            children: NodeVec::collect(children),
        }
    }

    pub fn layer(opacity: f32, children: impl IntoIterator<Item = RenderNode>) -> Self {
        Self::Layer {
            opacity,
            backdrop_blur: None,
            blend: BlendMode::Normal,
            mask: renderer_core::LayerMask::None,
            children: NodeVec::collect(children),
        }
    }

    /// A layer that starts from what is beneath it, blurred over the area `backdrop_blur` names when it names one, then combines with it by `blend` as well as by `opacity`.
    pub fn composite(
        opacity: f32,
        backdrop_blur: Option<BackdropBlur>,
        blend: BlendMode,
        children: impl IntoIterator<Item = RenderNode>,
    ) -> Self {
        Self::Layer {
            opacity,
            backdrop_blur,
            blend,
            mask: renderer_core::LayerMask::None,
            children: NodeVec::collect(children),
        }
    }

    /// `content` shown only as far as `mask` covers it: see [`LayerMask`](renderer_core::LayerMask). What `mask` draws is never shown itself.
    pub fn masked(mask: RenderNode, content: RenderNode) -> Self {
        let layer = |role, child| Self::Layer {
            opacity: 1.0,
            backdrop_blur: None,
            blend: BlendMode::Normal,
            mask: role,
            children: NodeVec::collect([child]),
        };
        Self::group([
            layer(renderer_core::LayerMask::Source, mask),
            layer(renderer_core::LayerMask::Apply, content),
        ])
    }

    pub fn element(
        element: std::sync::Arc<renderer_core::Element>,
        children: impl IntoIterator<Item = RenderNode>,
    ) -> Self {
        Self::Element {
            element,
            children: NodeVec::collect(children),
        }
    }

    /// A portal whose subtree is hoisted to the top layer at compose time (see [`RenderNode::Overlay`]).
    pub fn overlay(children: impl IntoIterator<Item = RenderNode>) -> Self {
        Self::Overlay {
            children: NodeVec::collect(children),
        }
    }

    /// A layer fixed over the page (see [`RenderNode::Fixed`]).
    pub fn fixed(children: impl IntoIterator<Item = RenderNode>) -> Self {
        Self::Fixed {
            children: NodeVec::collect(children),
        }
    }
}

//! [`DrawCommand`]: the flat instruction stream every backend consumes, and the equality that decides whether a frame changed.

use std::sync::Arc;

use geometry_core::{Point, Rect, Transform};

use crate::{
    BlendMode, BorderRadius, Element, ImageData, ImageFill, PathData, PathStyle, Raster, RectStyle,
    Span, Stroke, SurfaceKey, TextStyle,
};

/// Where the links followed on a surface go, as the marker of a surface nested in the frame says it: what a renderer whose elements follow links by themselves needs, since only on a surface whose links go out may it leave a link to the browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceLinks {
    /// Out of the surface, as an app's links go: a route onto the app's history, an external address to the system.
    Out,
    /// To the surface itself, which keeps every link followed on it: nothing followed there may leave it.
    Caught,
}

/// How a layer takes part in a mask: one subtree deciding how much of another shows.
///
/// A mask is two layers side by side. The [`Source`](Self::Source) layer is drawn and never shown: what it covers, and how opaquely, is kept. The [`Apply`](Self::Apply) layer right after it is shown only as far as the source covered it — multiplied by the source's alpha where they overlap, and gone where the source drew nothing. Text drawn as a source over a field drawn as its application is a word that is a window onto the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LayerMask {
    #[default]
    None,
    Source,
    Apply,
}

/// What a layer blurs of whatever was drawn behind it, before its own content draws over it.
///
/// `area` is set by the box that asks for the blur, from where it was laid out, in the coordinates in force at the [`PushLayer`](DrawCommand::PushLayer) as a clip's rect is: the blur covers that rectangle and nothing else, whatever the layer goes on to paint inside or outside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackdropBlur {
    /// How far it blurs, as a radius in the same units as [`Shadow::blur_radius`](crate::Shadow::blur_radius): a backend turns it into a deviation with [`blur_sigma`](crate::blur_sigma), and the dirty margin around the area is measured from that same conversion.
    pub radius: f32,
    pub area: Rect,
}

#[derive(Debug, Clone)]
/// One instruction in a frame: something painted, or a change to the clip, matrix or layer stack.
pub enum DrawCommand {
    Rect {
        rect: Rect,
        style: Arc<RectStyle>,
    },
    /// A paragraph, uniform or mixed. `style` is the paragraph's; `spans` are the byte ranges that differ from it — `None`, overwhelmingly the common case, is text that does not.
    ///
    /// One command rather than two because mixed text is not a different kind of thing from text: the shaper builds one span or many through the same call, and every layer above it was carrying a parallel function for a distinction that stopped at the boundary. Keeping the text whole is also what lets a clamp re-shape it with an ellipsis, which per-run text could never be cut across.
    Text {
        text: Arc<str>,
        spans: Option<Arc<[Span]>>,
        rect: Rect,
        style: Arc<TextStyle>,
    },
    Image {
        data: Arc<ImageData>,
        rect: Rect,
        /// How this picture's samples meet the pixel grid — the same property a glyph takes.
        raster: Raster,
        /// Whichever way this fills `rect`, it never paints outside it, so the damage and culling bounds are `rect` regardless.
        fill: ImageFill,
    },
    Line {
        p1: Point,
        p2: Point,
        style: Arc<Stroke>,
    },
    Path {
        data: Arc<PathData>,
        style: Arc<PathStyle>,
    },
    PushClip {
        rect: Rect,
        radius: BorderRadius,
    },
    PopClip,
    PushMatrix {
        transform: Transform,
    },
    PopMatrix,
    PushLayer {
        opacity: f32,
        /// What of the frame behind this layer is blurred before the layer's content draws over it; `None` blurs nothing.
        backdrop_blur: Option<BackdropBlur>,
        blend: BlendMode,
        /// Whether this layer is a mask: see [`LayerMask`].
        mask: LayerMask,
    },
    PopLayer,
    /// A marker, like [`PushClip`](Self::PushClip): everything until the matching [`PopElement`](Self::PopElement) belongs to this box. A rasterizer draws nothing for either — the commands between them are already positioned — and pairs one frame's commands with the last's by the box that drew them, so a box that appears shifts nothing drawn after it. What a document backend gets is the structure the flattening would otherwise have thrown away, and the identity that lets it move an element instead of rebuilding it.
    PushElement {
        element: Arc<Element>,
    },
    PopElement,
    /// A marker, like [`PushElement`](Self::PushElement): everything until the matching [`PopSurface`](Self::PopSurface) is the frame of another surface drawn inside this one, whose element ids name its own boxes rather than this surface's. `surface` is the key that surface goes by in the runtime that drew the stream, so whoever reads the boxes inside can read them in their own world. `links` is where the links followed on it go, which a surface never takes from the one it is drawn in. A rasterizer draws nothing for either.
    PushSurface {
        surface: SurfaceKey,
        links: SurfaceLinks,
    },
    PopSurface,
}

impl PartialEq for DrawCommand {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                DrawCommand::Rect {
                    rect: r1,
                    style: s1,
                },
                DrawCommand::Rect {
                    rect: r2,
                    style: s2,
                },
            ) => r1 == r2 && s1 == s2,
            (
                DrawCommand::Text {
                    text: t1,
                    spans: p1,
                    rect: r1,
                    style: s1,
                },
                DrawCommand::Text {
                    text: t2,
                    spans: p2,
                    rect: r2,
                    style: s2,
                },
                // Pointer-equal is the cheap case; comparing ranges keeps a rebuilt-but-identical paragraph equal.
            ) => *t1 == *t2 && spans_eq(p1, p2) && r1 == r2 && s1 == s2,
            (
                DrawCommand::Image {
                    data: d1,
                    rect: rect1,
                    raster: raster1,
                    fill: fill1,
                },
                DrawCommand::Image {
                    data: d2,
                    rect: rect2,
                    raster: raster2,
                    fill: fill2,
                },
            ) => d1.id() == d2.id() && rect1 == rect2 && raster1 == raster2 && fill1 == fill2,
            (
                DrawCommand::Line {
                    p1: p1a,
                    p2: p2a,
                    style: s1,
                },
                DrawCommand::Line {
                    p1: p1b,
                    p2: p2b,
                    style: s2,
                },
            ) => p1a == p1b && p2a == p2b && s1 == s2,
            (
                DrawCommand::Path {
                    data: d1,
                    style: s1,
                },
                DrawCommand::Path {
                    data: d2,
                    style: s2,
                },
                // Pointer-equal is the cheap common case (same Arc reused); fall back to comparing geometry so a structurally-identical path rebuilt across frames still counts as unchanged (keeps scroll-blit / dirty-rect alive past path rebuilds).
            ) => (Arc::ptr_eq(d1, d2) || d1 == d2) && s1 == s2,
            (
                DrawCommand::PushClip {
                    rect: r1,
                    radius: br1,
                },
                DrawCommand::PushClip {
                    rect: r2,
                    radius: br2,
                },
            ) => r1 == r2 && br1 == br2,
            (DrawCommand::PopClip, DrawCommand::PopClip) => true,
            (
                DrawCommand::PushMatrix { transform: m1 },
                DrawCommand::PushMatrix { transform: m2 },
            ) => m1 == m2,
            (DrawCommand::PopMatrix, DrawCommand::PopMatrix) => true,
            (
                DrawCommand::PushLayer {
                    opacity: o1,
                    backdrop_blur: b1,
                    blend: m1,
                    mask: k1,
                },
                DrawCommand::PushLayer {
                    opacity: o2,
                    backdrop_blur: b2,
                    blend: m2,
                    mask: k2,
                },
            ) => o1 == o2 && b1 == b2 && m1 == m2 && k1 == k2,
            (DrawCommand::PopLayer, DrawCommand::PopLayer) => true,
            (
                DrawCommand::PushElement { element: e1 },
                DrawCommand::PushElement { element: e2 },
            ) => Arc::ptr_eq(e1, e2) || e1 == e2,
            (DrawCommand::PopElement, DrawCommand::PopElement) => true,
            (
                DrawCommand::PushSurface {
                    surface: s1,
                    links: l1,
                },
                DrawCommand::PushSurface {
                    surface: s2,
                    links: l2,
                },
            ) => s1 == s2 && l1 == l2,
            (DrawCommand::PopSurface, DrawCommand::PopSurface) => true,
            _ => false,
        }
    }
}

fn spans_eq(a: &Option<Arc<[Span]>>, b: &Option<Arc<[Span]>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        _ => false,
    }
}

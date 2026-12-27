[logic]
use telar::{Binding, Rect, Size};

use crate::layout::resizable::resize_handle::{
    ResizeCorner, ResizeEdge, ResizeGrowth, ResizeHandleProps, SizeEdit, resize_handle,
};

const DEFAULT_SIZE: Size = Size::new(240.0, 160.0);
const DEFAULT_STEP: f32 = 16.0;

/// Which handles a [`resizable`] draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum ResizeEdges {
    /// The inline-end edge alone: the width.
    End,
    /// The bottom edge alone: the height.
    Bottom,
    /// Both edges, sharing the corner they meet at: a drag from either taken past the content's other edge, or from the corner, resizes both ways.
    #[default]
    All,
}

impl ResizeEdges {
    fn has_end(self) -> bool {
        self != Self::Bottom
    }

    fn has_bottom(self) -> bool {
        self != Self::End
    }
}

/// Content in a box of the size the user gives it, with handles on its inline-end edge and its bottom edge: dragged, or stepped with the arrow keys, Home and End once one has focus. The end handle runs on past the bottom, over the corner the two meet at, where a drag resizes both ways at once; a drag from either edge taken further than the content's other edge resizes that way too, and while it does, or while the pointer rests on the corner, both handles light, once the pointer has rested there. Every drag is a [`Transaction`](telar::Transaction) on the size, so Escape puts it back, and every key step is one of its own.
#[props(former(size = content_size, default_size = "start the signal of `content_size:` at it", on_start = "bind `transaction:`, a `Transaction` over the size that is open while a drag is", on_end = "bind `transaction:`, a `Transaction` over the size whose `on_commit` and `on_revert` hear a drag end"))]
pub struct Props {
    /// Size of the content in px, bound to a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)). `None` (the default) is a resizable that keeps its own size, starting at 240 × 160.
    #[props(some, into, default)]
    pub content_size: Option<Binding<Size>>,
    /// The transaction every change of the size goes through, joining one already open on the same value: a drag of either edge or of the corner is one commit and a key step another, so an application with a history of its own adds a step to it on each, and one that ends where it began is heard as a revert. `None` makes one over the size.
    #[props(some, default)]
    pub transaction: Option<Transaction<Size>>,
    /// Smallest size of the content, in px.
    #[props(default)]
    pub min: Size,
    /// Largest size of the content, in px. Unbounded on both sides by default, so only [`room`](Self::room) bounds it; a side below [`min`](Self::min) is an error when the resizable is built.
    #[props(default = Size::new(f32::INFINITY, f32::INFINITY))]
    pub max: Size,
    /// The most the content may take right now, such as the space its parent leaves, read whenever a resize is bounded. It narrows [`max`](Self::max), never below [`min`](Self::min). `None` (the default) leaves `max` alone.
    #[props(some, into, default)]
    pub room: Option<Reactive<Size>>,
    /// The handles drawn.
    #[props(default)]
    pub edges: ResizeEdges,
    /// Whether the content stays put at its start or is centered as it grows.
    #[props(default)]
    pub growth: ResizeGrowth,
    /// One unscaled arrow-key step in px, 16 by default; Shift makes it larger. A step that is not above zero is an error when the resizable is built.
    #[props(default = DEFAULT_STEP)]
    pub step: f32,
    /// What a reader calls the width handle. `None` (the default) uses the localized `telar_components.resize_width` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub width_label: Option<Reactive<String>>,
    /// What a reader calls the height handle. `None` (the default) uses the localized `telar_components.resize_height` message.
    #[props(some, into, default)]
    pub height_label: Option<Reactive<String>>,
    /// The radius of the content's corners, in px, for content drawn rounded: the handles' rules run along the straight of each edge, short of the curves. 0 (the default) for square content.
    #[props(into, default)]
    pub radius: Reactive<f32>,
    /// Amends the paint of every handle, the resizable's **principal surface**, at rest, under the pointer and while dragged. See [`telar::amend_surface`] for when a theme token or [`ResizableTokens`](crate::ResizableTokens) is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The content, laid out in a column of that size that clips what overflows it.
    #[props(default)]
    pub children: Children,
}

let (min, max) = (props.min, props.max);
if max.width < min.width || max.height < min.height {
    return Err(LayoutError::Engine(format!(
        "resizable: its max {max:?} is below its min {min:?}"
    )));
}
let transaction = props.transaction.unwrap_or_else(|| {
    Transaction::new(
        props
            .content_size
            .clone()
            .unwrap_or_else(|| signal(DEFAULT_SIZE).into()),
    )
});
let size = transaction.target();
let edges = props.edges;
let edits = SizeEdit::through(transaction, |size: &mut Size, next| *size = next);
let shown = memo(move || {
    let size = size.get();
    Size::new(
        size.width.clamp(min.width, max.width.max(min.width)),
        size.height.clamp(min.height, max.height.max(min.height)),
    )
});
let laid = signal(Rect::default());
let measured = move || {
    let rect = laid.get();
    Size::new(rect.width, rect.height)
};
let room = props.room.clone();
let allowed = move || -> Size {
    match &room {
        Some(room) => {
            let room = room.get();
            Size::new(max.width.min(room.width), max.height.min(room.height))
        }
        None => max,
    }
};
let corner = (edges == ResizeEdges::All).then(ResizeCorner::new);

[view]
row shrink:0
    col shrink:0
        col clip width:($shown.width) height:($shown.height) shrink:0 track_rect:laid
            children props.children
        if edges.has_bottom()
            resize_handle edge:(ResizeEdge::Bottom) content_size:(Reactive::of(measured)) edits:(edits.clone()) min:(min) max:(Reactive::of(allowed.clone())) growth:(props.growth) step:(props.step) corner:corner radius:(props.radius.clone()) label:props.height_label style:props.style
    if edges.has_end()
        resize_handle edge:(ResizeEdge::End) content_size:(Reactive::of(measured)) edits:(edits.clone()) min:(min) max:(Reactive::of(allowed.clone())) growth:(props.growth) step:(props.step) corner:corner radius:(props.radius.clone()) label:props.width_label style:props.style

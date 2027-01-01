[logic]
use std::rc::Rc;

use telar::{
    Axis, Binding, BorderRadius, Color, ControlSize, Cursor, Direction, Handler, Key,
    ModifiersState, NamedKey, NodeId, NumericValue, Point, Rect, RwSignal, Size, Transaction,
    focus::{Role, Step},
    step_factor, untrack, use_direction, use_direction_at,
};

use crate::shared;

use crate::shared::edit::{edit_through, write_through};
use crate::shared::hover::{HoverGroup, HoverIntent, HoverTokens};
use crate::shared::resize::{CORNER_REACH, Folding, Grab, Latch};
use crate::strings;

const DEFAULT_STEP: f32 = 16.0;

/// A resizable's own tokens, which an application's theme supplies through a `#[theme(extension)]` field. A [`resize_handle`] reads them too.
///
/// Every field left `None` follows the role named beside it, read when a handle paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ResizableTokens {
    /// Thickness of an edge handle, and the side of the corner the two edges of content resized both ways meet at. `None` is [`metrics::spacing`](crate::metrics::spacing) at the regular size: a handle is a strip to grab, sized by what it resizes rather than by a size of its own.
    #[token(or = || shared::spacing(ControlSize::Regular))]
    pub thickness: Option<f32>,
    /// How wide the rule is that an edge handle or a split's splitter draws down its middle, at rest and lit alike, whatever the handle's own thickness, short of a gap narrower than it: one width for every rule that says something can be pulled. `None` is half of [`metrics::gap_sm`](crate::metrics::gap_sm) at the regular size.
    #[token(or = || shared::gap_sm(ControlSize::Regular) / 2.0)]
    pub rule_width: Option<f32>,
    /// The rule an edge handle or a split's splitter draws at rest where it also divides what is on either side of it, as between two columns of a table. `None` is the theme's `border`.
    #[token(or = shared::border)]
    pub rule: Option<Color>,
    /// A handle under the pointer or being dragged, a split's splitter included. `None` is the theme's `ink`, the color of its text, which stands out against any surface the handle sits on.
    #[token(or = shared::ink)]
    pub active: Option<Color>,
}

/// Where a [`resize_handle`] sits on the content it resizes, and so what it resizes. Each is a splitter, focusable and stepped with the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum ResizeEdge {
    /// The inline end, the right in a left-to-right layout and the left in a right-to-left one: the width.
    #[default]
    End,
    /// The inline start, across from it: the width of content whose end stays where it is, as what stands against the end of its parent does.
    Start,
    /// The bottom: the height.
    Bottom,
}

impl ResizeEdge {
    fn along(self, size: Size) -> f32 {
        match self {
            Self::Bottom => size.height,
            Self::Start | Self::End => size.width,
        }
    }

    /// `size` made `length` long the way this edge resizes it.
    fn resized(self, size: Size, length: f32) -> Size {
        match self {
            Self::Bottom => Size::new(size.width, length),
            Self::Start | Self::End => Size::new(length, size.height),
        }
    }

    /// Which way along x a wider content takes this edge: `1.0` for the right, `-1.0` for the left.
    fn outward(self, direction: Direction) -> f32 {
        match (self, direction) {
            (Self::Start, Direction::Ltr) | (Self::End | Self::Bottom, Direction::Rtl) => -1.0,
            (Self::Start, Direction::Rtl) | (Self::End | Self::Bottom, Direction::Ltr) => 1.0,
        }
    }

    /// The way a splitter on this edge runs.
    fn orientation(self) -> Axis {
        match self {
            Self::Start | Self::End => Axis::Vertical,
            Self::Bottom => Axis::Horizontal,
        }
    }

    fn cursor(self) -> Cursor {
        match self {
            Self::Start | Self::End => Cursor::EwResize,
            Self::Bottom => Cursor::NsResize,
        }
    }

    fn default_label(self) -> &'static str {
        match self {
            Self::Bottom => strings::RESIZE_HEIGHT,
            Self::Start | Self::End => strings::RESIZE_WIDTH,
        }
    }

    fn width(self, thickness: f32) -> Option<f32> {
        (self != Self::Bottom).then_some(thickness)
    }

    fn height(self, thickness: f32) -> Option<f32> {
        (self == Self::Bottom).then_some(thickness)
    }

    /// The way an edge handle runs, along the edge it sits on, so its rule spans it.
    fn runs(self) -> Axis {
        match self {
            Self::Bottom => Axis::Horizontal,
            Self::Start | Self::End => Axis::Vertical,
        }
    }
}

/// The cursor of a drag that resizes both ways at once, from the corner where the two edges meet.
fn corner_cursor(direction: Direction) -> Cursor {
    match direction {
        Direction::Ltr => Cursor::NwseResize,
        Direction::Rtl => Cursor::NeswResize,
    }
}

/// What the two edge handles of content resized both ways share: the corner where they meet. The end handle runs past the content's bottom over that corner, and a drag taken hold of there resizes both ways at once; a drag from either edge taken further than the content's other edge resizes that way too, as far as the pointer goes. While the pointer rests on the corner, or a drag resizes both ways, both handles light.
#[derive(Clone, Copy)]
pub struct ResizeCorner {
    both: RwSignal<bool>,
}

impl ResizeCorner {
    /// The corner of one piece of content, for both its edge handles to share.
    pub fn new() -> Self {
        Self {
            both: signal(false),
        }
    }
}

impl Default for ResizeCorner {
    fn default() -> Self {
        Self::new()
    }
}

/// How the content grows as a handle moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum ResizeGrowth {
    /// Its inline start and its top stay put, and the edge dragged follows the pointer.
    #[default]
    Anchored,
    /// It is centered in its parent, so it grows on both sides at once: by twice the pointer's travel, for the edge dragged to stay under the pointer.
    Centered,
}

impl ResizeGrowth {
    fn factor(self) -> f32 {
        match self {
            Self::Anchored => 1.0,
            Self::Centered => 2.0,
        }
    }
}

/// What a [`resize_handle`] writes a size into: a value bound to a signal, or a part of one, and how a size goes into it, such as one column's width among a table's. A drag edits it as one [`Transaction`], so Escape puts the whole value back as it stood, and every key step is one of its own.
pub struct SizeEdit<T: 'static> {
    transaction: Transaction<T>,
    apply: Rc<dyn Fn(&mut T, Size)>,
}

impl<T: Clone + PartialEq + 'static> SizeEdit<T> {
    /// Writes into `target`, through a transaction of its own, using `apply` to put a size into its value.
    pub fn new(target: impl Into<Binding<T>>, apply: impl Fn(&mut T, Size) + 'static) -> Self {
        Self::through(Transaction::new(target), apply)
    }

    /// [`new`](Self::new) through the caller's `transaction`, which hears each drag and each key step as one commit, or as a revert where it ends as it began.
    pub fn through(
        transaction: Transaction<T>,
        apply: impl Fn(&mut T, Size) + 'static,
    ) -> Self {
        Self {
            transaction,
            apply: Rc::new(apply),
        }
    }
}

impl<T: 'static> Clone for SizeEdit<T> {
    fn clone(&self) -> Self {
        Self {
            transaction: self.transaction,
            apply: Rc::clone(&self.apply),
        }
    }
}

#[derive(Clone, Copy)]
struct Target {
    size: Reactive<Size>,
    resize: Handler<fn(Size)>,
    min: Reactive<Size>,
    max: Option<Reactive<Size>>,
    growth: ResizeGrowth,
    scale: Reactive<f32>,
    step: f32,
}

impl Target {
    fn bound(&self) -> Size {
        let max = self
            .max
            .as_ref()
            .map_or(Size::new(f32::INFINITY, f32::INFINITY), Reactive::get);
        let min = self.min.get();
        Size::new(max.width.max(min.width), max.height.max(min.height))
    }

    fn request(&self, raw: Size) {
        let (min, bound) = (self.min.get(), self.bound());
        self.resize.run(Size::new(
            raw.width.clamp(min.width, bound.width),
            raw.height.clamp(min.height, bound.height),
        ));
    }

    fn value(&self, edge: ResizeEdge) -> Option<NumericValue> {
        let now = edge.along(self.size.get());
        let (min, max) = (edge.along(self.min.get()), edge.along(self.bound()));
        // A size set from outside, or a bound that shrank before the next request, leaves the box outside the range a drag keeps to, and the reading still has to say how big it is.
        NumericValue::new(
            f64::from(min.min(now))..=f64::from(max.max(now)),
            f64::from(now),
        )
        .ok()
    }

    /// The size a drag of `edge` held as `grab` asks for with the pointer at `pointer`, and whether it resizes both ways. Where the handle shares a corner `corner` px long at the end of the end handle, a drag taken hold of on that corner resizes both ways from the start, and one taken further than the content's other edge resizes that way too, as far as the pointer goes past it.
    fn dragged(
        &self,
        edge: ResizeEdge,
        grab: &Grab,
        pointer: Point,
        corner: Option<f32>,
        direction: Direction,
    ) -> (Size, bool) {
        let reach = self.growth.factor() / self.scale.get();
        let (dx, dy) = grab.travel(pointer);
        let (from, rect) = (grab.from, grab.rect);
        let dx = dx * edge.outward(direction);
        match edge {
            ResizeEdge::Start => (Size::new(from.width + dx * reach, from.height), false),
            ResizeEdge::End => {
                let width = from.width + dx * reach;
                let height = corner.and_then(|corner| {
                    let bottom = rect.y + rect.height - corner;
                    match at_corner(edge, rect, grab.origin, corner, direction) {
                        true => Some(from.height + dy * reach),
                        false => {
                            past(pointer.y - bottom).map(|past| from.height + past * reach)
                        }
                    }
                });
                (
                    Size::new(width, height.unwrap_or(from.height)),
                    height.is_some(),
                )
            }
            ResizeEdge::Bottom => {
                let height = from.height + dy * reach;
                let end = match direction {
                    Direction::Ltr => pointer.x - (rect.x + rect.width),
                    Direction::Rtl => rect.x - pointer.x,
                };
                let width = corner.and_then(|corner| {
                    match at_corner(edge, rect, grab.origin, corner, direction) {
                        true => Some(from.width + dx * reach),
                        false => past(end).map(|past| from.width + past * reach),
                    }
                });
                (
                    Size::new(width.unwrap_or(from.width), height),
                    width.is_some(),
                )
            }
        }
    }

    /// The size `steps` of a step along `edge` reach from where it stands, larger for a positive count whichever way the edge faces: what a reader's increment and decrement ask for.
    fn stepped(&self, edge: ResizeEdge, steps: f32) -> Size {
        let now = self.size.get();
        match edge {
            ResizeEdge::Bottom => Size::new(now.width, now.height + steps * self.step),
            ResizeEdge::Start | ResizeEdge::End => {
                Size::new(now.width + steps * self.step, now.height)
            }
        }
    }

    fn keyed(
        &self,
        edge: ResizeEdge,
        named: &NamedKey,
        held: ModifiersState,
        direction: Direction,
    ) -> Option<Size> {
        let now = self.size.get();
        let step = self.step * step_factor(held);
        let across = step * edge.outward(direction);
        let along = |value: f32| match edge {
            ResizeEdge::Bottom => Size::new(now.width, value),
            ResizeEdge::Start | ResizeEdge::End => Size::new(value, now.height),
        };
        match (edge, named) {
            (ResizeEdge::Start | ResizeEdge::End, NamedKey::ArrowRight) => {
                Some(along(now.width + across))
            }
            (ResizeEdge::Start | ResizeEdge::End, NamedKey::ArrowLeft) => {
                Some(along(now.width - across))
            }
            (ResizeEdge::Bottom, NamedKey::ArrowDown) => Some(along(now.height + step)),
            (ResizeEdge::Bottom, NamedKey::ArrowUp) => Some(along(now.height - step)),
            (_, NamedKey::Home) => Some(along(f32::NEG_INFINITY)),
            (_, NamedKey::End) => {
                let bound = edge.along(self.bound());
                bound.is_finite().then(|| along(bound))
            }
            _ => None,
        }
    }
}

/// Whether `at`, a point in the coordinates of the handle on `edge` laid out at `rect`, is within [`CORNER_REACH`] of the corner it shares, along that edge: the end handle owns the corner, running `extent` past the content's bottom, and the bottom handle stops `extent` short of it.
fn at_corner(
    edge: ResizeEdge,
    rect: Rect,
    at: Point,
    extent: f32,
    direction: Direction,
) -> bool {
    match (edge, direction) {
        (ResizeEdge::Start, _) => false,
        (ResizeEdge::End, _) => at.y >= rect.y + rect.height - CORNER_REACH,
        (ResizeEdge::Bottom, Direction::Ltr) => {
            rect.x + rect.width + extent - at.x <= CORNER_REACH
        }
        (ResizeEdge::Bottom, Direction::Rtl) => at.x - (rect.x - extent) <= CORNER_REACH,
    }
}

/// How far the pointer is past an edge, `None` while it has not reached it.
fn past(by: f32) -> Option<f32> {
    (by > 0.0).then_some(by)
}

/// The rule an edge handle draws down its middle: lit under the pointer or while dragged, and at rest drawn only where it also divides what is on either side of it.
pub(crate) fn rule_fill(lit: bool, divider: bool, tokens: &ResizableTokens) -> Option<Color> {
    match (lit, divider) {
        (true, _) => Some(tokens.active()),
        (false, true) => Some(tokens.rule()),
        (false, false) => None,
    }
}

/// One edge handle of a [`resizable`](crate::resizable), for content whose size is kept elsewhere, such as a canvas its settings size or a column of a table, and laid out by its caller: [`End`](ResizeEdge::End) after the content in a row, whose height it spans, and [`Start`](ResizeEdge::Start) before it; [`Bottom`](ResizeEdge::Bottom) under the content, whose width it spans. Content resized both ways hands its two handles one [`ResizeCorner`] and lays the end handle past the content's bottom, over the corner the two meet at. Every drag is a [`Transaction`] on what [`edits`](Self::edits) writes into, so Escape puts it back whole.
#[props(former(size = content_size, on_resize = "write `edits:`, a `SizeEdit` over the size", on_start = "write `edits:`, through a `Transaction`", on_end = "write `edits:`, through a `Transaction`"))]
pub struct Props<T: Clone + PartialEq + 'static> {
    #[props(default)]
    /// Which edge of the content the handle sits on, and so whether it resizes the width or the height: [`ResizeEdge::End`] by default.
    pub edge: ResizeEdge,
    /// The size the content has now, in the units [`edits`](Self::edits) takes: what a drag and a key step start from, and what a reader hears.
    #[props(into, default)]
    pub content_size: Reactive<Size>,
    /// What every size a drag or a key step asks for is written into, kept within [`min`](Self::min) and [`max`](Self::max).
    pub edits: SizeEdit<T>,
    /// Smallest size, read whenever a resize is bounded.
    #[props(into, default)]
    pub min: Reactive<Size>,
    /// Largest size, read whenever a resize is bounded, and never below [`min`](Self::min). `None` (the default) is unbounded.
    #[props(some, into, default)]
    pub max: Option<Reactive<Size>>,
    /// Whether the content stays put at its start or is centered as it grows.
    #[props(default)]
    pub growth: ResizeGrowth,
    /// Pointer px per unit of size: content drawn zoomed passes its zoom, so the edge dragged stays under the pointer. Default 1.
    #[props(into, default = Reactive::default_to(|| 1.0_f32))]
    pub scale: Reactive<f32>,
    /// One unscaled arrow-key step, in units of size, 16 by default; Shift makes it larger. A step that is not above zero is an error when the handle is built.
    #[props(default = DEFAULT_STEP)]
    pub step: f32,
    /// The corner this handle shares with the other edge of content resized both ways: see [`ResizeCorner`]. Only the end and the bottom edges meet at one. `None` (the default) resizes this edge's way alone.
    #[props(some, default)]
    pub corner: Option<ResizeCorner>,
    /// Whether the content is folded down to [`collapsed_size`](Self::collapsed_size), bound to a signal or a part of a value one holds, for content its handle folds: a press on it or Enter folds and unfolds the content, a drag past halfway from [`min`](Self::min) down to what stays of it folds it, until the drag comes back past that point, and an arrow unfolds it. Folded, it keeps the size it had before the stroke, which unfolding brings back. `None` (the default) only resizes.
    #[props(some, into, default)]
    pub collapsed: Option<Binding<bool>>,
    /// How much of the content stays while it is folded, in units of size: a panel folded down to a strip of icons. `0.0` (the default) folds it away.
    #[props(into, default)]
    pub collapsed_size: Reactive<f32>,
    /// Kept at whether a drag holds the handle, for content that moves with its edge while it does. `None` (the default) keeps nothing.
    #[props(some, default)]
    pub track_dragging: Option<RwSignal<bool>>,
    /// The radius of the content's corners, in px: the rule runs along the straight of the edge, short of the curves. 0 (the default) for square content.
    #[props(into, default)]
    pub radius: Reactive<f32>,
    /// Draw the rule down the middle of the handle at rest, not only under the pointer and while dragged, for a handle on an edge that also divides what is on either side of it, as between two columns of a table. Off by default: the edge of a box shows nothing until a pointer finds it.
    #[props(into, default)]
    pub divider: Reactive<bool>,
    /// Thickness in px. `None` (the default) is the [`ResizableTokens`] thickness.
    #[props(some, default)]
    pub thickness: Option<f32>,
    /// How far past its outer edge the pointer finds it, in px, for a handle on content whose own controls reach near that edge and keep the pointer on their side of it. 0 (the default) finds it as far on either side as makes up the smallest target.
    #[props(into, default)]
    pub reach: Reactive<f32>,
    /// What a reader calls the handle. `None` (the default) uses the localized `telar_components.resize_width` or `telar_components.resize_height` message.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// Amends the paint of the handle at rest, under the pointer and while dragged.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let edge = props.edge;
let step = shared::positive_step("resize_handle", props.step)?;
let thickness = props.thickness;
let reach = props.reach;
let divider = props.divider;
let corner = props.corner;
let SizeEdit { transaction, apply } = props.edits.clone();
let folding = props
    .collapsed
    .map(|collapsed| Folding::new(collapsed, props.collapsed_size));
let target = Target {
    size: {
        let size = props.content_size;
        Reactive::of(move || {
            let size = size.get();
            match folding.as_ref().filter(|folding| folding.is_shut()) {
                Some(folding) => edge.resized(size, folding.collapsed_size()),
                None => size,
            }
        })
    },
    resize: Handler::from(move |size: Size| {
        edit_through(transaction, |value| apply(value, size))
    }),
    min: props.min,
    max: props.max,
    growth: props.growth,
    scale: props.scale,
    step,
};
let tokens = memo(ResizableTokens::current);
let thick = move || thickness.unwrap_or(tokens.get().thickness());
let rule = move || tokens.get().rule_width().min(thick());
let rule_from = move || (thick() - rule()) / 2.0;
let own = signal(Rect::default());
let handle: RwSignal<Option<NodeId>> = signal(None);
let direction = move || handle.get().map_or_else(use_direction, use_direction_at);
let latch = Latch::new();
let dragging = props.track_dragging.unwrap_or_else(|| signal(false));
let cornered = signal(false);
let pointer = HoverIntent::new(
    HoverGroup::alone(),
    HoverTokens::light_delay,
    move || handle.peek(),
    || None,
);
let rested = pointer.shown_when(|rested| rested);
let both = move |now: bool| {
    if let Some(corner) = corner {
        corner.both.set(now);
    }
};
let both_lit = move || corner.is_some_and(|corner| corner.both.get());
let lit = move || rested.get() || dragging.get() || both_lit();
effect(move || {
    if rested.get() && cornered.peek() {
        both(true);
    }
});
let radius = props.radius;
let round = move || radius.get();
// Each rule runs along the straight of its own edge, short of the content's rounded corners, and the end one stops where the content does rather than running on over the corner it covers.
let rule_short = move || match corner {
    Some(_) => thick() + round(),
    None => round(),
};
let request = move |size: Size| {
    if let Some(folding) = &folding {
        folding.open();
    }
    target.request(size);
};
let drag = move |x: f32, y: f32| {
    let (grab, pointer) = latch.hold(own.peek(), (x, y), || {
        dragging.set(true);
        if let Some(folding) = &folding {
            folding.took_hold();
        }
        target.size.get()
    });
    let reach = corner.map(|_| thick());
    let (size, crossing) = target.dragged(edge, &grab, pointer, reach, direction());
    both(crossing);
    match &folding {
        Some(folding) if folding.shuts(edge.along(size), edge.along(target.min.get())) => {
            // Shut by a drag, the content keeps the size it had before the stroke, which is what opening it again brings back.
            if let Some(before) = transaction.before() {
                write_through(transaction, before);
            }
            folding.shut();
        }
        _ => request(size),
    }
};
let release = move || {
    latch.release();
    dragging.set(false);
    both(false);
};
let let_go = move || {
    release();
    if let Some(folding) = &folding {
        folding.let_go();
    }
};
let called_off = move || {
    release();
    if let Some(folding) = &folding {
        folding.cancelled();
    }
};
let toggle = folding.map(|folding| Handler::from(move |_: Press| folding.toggle()));
let unfold = move || {
    let shut = folding.as_ref().filter(|folding| folding.is_shut_now());
    shut.map(Folding::open).is_some()
};
let pointed = move |x: f32, y: f32| {
    if corner.is_none() || dragging.peek() {
        return;
    }
    let rect = own.peek();
    let now = at_corner(
        edge,
        rect,
        Point::new(rect.x + x, rect.y + y),
        thick(),
        direction(),
    );
    cornered.set(now);
    if untrack(|| rested.get()) {
        both(now);
    }
};
let left = {
    let pointer = Rc::clone(&pointer);
    move |now: bool| {
        pointer.over_trigger(now);
        if !now {
            cornered.set(false);
            if !dragging.peek() {
                both(false);
            }
        }
    }
};
let cursor = move || match cornered.get() || both_lit() {
    true => corner_cursor(direction()),
    false => edge.cursor(),
};
let label = props.label;
let name = move || match &label {
    Some(label) => label.get(),
    None => strings::text(edge.default_label()),
};
let reading = move || target.value(edge);
let stepped = move |direction: Step| {
    if folding.as_ref().is_some_and(Folding::is_shut_now) {
        return direction == Step::Increment && unfold();
    }
    let before = edge.along(target.size.get());
    let steps = match direction {
        Step::Increment => 1.0,
        Step::Decrement => -1.0,
    };
    target.request(target.stepped(edge, steps));
    edge.along(target.size.get()) != before
};
let keys = move |key: &Key| -> bool {
    let held = telar::modifiers();
    let Key::Named(named) = key else {
        return false;
    };
    let Some(next) = target.keyed(edge, named, held, direction()) else {
        return false;
    };
    let walks = !matches!(named, NamedKey::Home | NamedKey::End);
    if !(walks && unfold()) {
        request(next);
    }
    true
};
let style = props.style;

[view]
box role:splitter track_node_id:handle oriented:(edge.orientation()) a11y_label:(name()) valued:(reading()) on_step:(move |direction| stepped(direction)) on_key:(move |key: &Key| keys(key))
        axis:(edge.runs())
        width:(edge.width(thick())) height:(edge.height(thick())) shrink:0 min_width:0
        surface:(style.clone()) track_rect:own hit_outset_start:((edge == ResizeEdge::Start).then(|| reach.get()).unwrap_or(0.0)) hit_outset_end:((edge == ResizeEdge::End).then(|| reach.get()).unwrap_or(0.0)) hit_outset_bottom:(edge.height(reach.get()).unwrap_or(0.0))
        cursor:(Reactive::of(cursor)) drag_threshold:(telar::DRAG_THRESHOLD) drag_transaction:transaction
        on_hover:(move |now| left(now)) on_pointer_move:(move |x, y| pointed(x, y))
        on_drag:(move |x, y| drag(x, y)) on_drag_end:(move |_x, _y| let_go()) on_drag_cancel:(move || called_off()) on_press:toggle
    if edge.runs() == Axis::Vertical
        box a11y:hidden absolute radius:(BorderRadius::FULL) inset_top:(round()) inset_bottom:(rule_short()) inset_start:(rule_from()) width:(rule())
                fill:(rule_fill(lit(), $divider, &$tokens))
    else
        box a11y:hidden absolute radius:(BorderRadius::FULL) inset_start:(round()) inset_end:(round()) inset_top:(rule_from()) height:(rule())
                fill:(rule_fill(lit(), $divider, &$tokens))

[logic]
use std::rc::Rc;

use telar::{
    Axis, Binding, Color, ControlSize, Cursor, Direction, Key, NamedKey, NumericValue, Rect,
    Size, SurfaceAmendment, Transaction, current_direction,
    focus::{Role, Step},
    step_factor,
};

use crate::shared;
use crate::shared::edit::edit_through;
use crate::shared::resize::{DRAG_THRESHOLD, Latch};
use crate::strings;

const DEFAULT_STEP: f32 = 16.0;

/// A resizable's own tokens, which an application's theme supplies through a `#[theme(extension)]` field. A [`resize_handle`] reads them too.
///
/// Every field left `None` follows the role named beside it, read when a handle paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ResizableTokens {
    /// Thickness of an edge handle, and the side of the corner one. `None` is [`metrics::spacing`](crate::metrics::spacing) at the regular size: a handle is a strip to grab, sized by what it resizes rather than by a size of its own.
    #[token(or = || shared::spacing(ControlSize::Regular))]
    pub thickness: Option<f32>,
    /// The corner handle at rest. An edge handle is bare until a pointer finds it. `None` is the theme's `border`.
    #[token(or = shared::border)]
    pub grip: Option<Color>,
    /// A handle under the pointer or being dragged. `None` is the theme's accent.
    #[token(or = shared::accent)]
    pub active: Option<Color>,
}

/// Where a [`resize_handle`] sits on the content it resizes, and so what it resizes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum ResizeEdge {
    /// The inline end, the right in a left-to-right layout and the left in a right-to-left one: the width. A splitter, focusable and stepped with the keys.
    #[default]
    End,
    /// The bottom: the height. A splitter, focusable and stepped with the keys.
    Bottom,
    /// The corner between the two: both at once. A pointer's shortcut to the sizes the two edges reach from the keyboard, so it is not focusable: no role a reader knows moves along two axes.
    Corner,
}

impl ResizeEdge {
    fn widens(self) -> bool {
        self != Self::Bottom
    }

    fn deepens(self) -> bool {
        self != Self::End
    }

    fn along(self, size: Size) -> f32 {
        match self {
            Self::Bottom => size.height,
            _ => size.width,
        }
    }

    /// The way a splitter on this edge runs, or `None` for the corner, which is no splitter.
    fn orientation(self) -> Option<Axis> {
        match self {
            Self::End => Some(Axis::Vertical),
            Self::Bottom => Some(Axis::Horizontal),
            Self::Corner => None,
        }
    }

    fn cursor(self) -> Cursor {
        match (self, current_direction()) {
            (Self::End, _) => Cursor::EwResize,
            (Self::Bottom, _) => Cursor::NsResize,
            (Self::Corner, Direction::Ltr) => Cursor::NwseResize,
            (Self::Corner, Direction::Rtl) => Cursor::NeswResize,
        }
    }

    fn default_label(self) -> &'static str {
        match self {
            Self::Bottom => strings::RESIZE_HEIGHT,
            _ => strings::RESIZE_WIDTH,
        }
    }

    fn width(self, thickness: f32) -> Option<f32> {
        self.widens().then_some(thickness)
    }

    fn height(self, thickness: f32) -> Option<f32> {
        self.deepens().then_some(thickness)
    }

    /// The bottom edge takes the row it is laid in beside the corner; the others keep their thickness.
    fn grow(self) -> f32 {
        match self {
            Self::Bottom => 1.0,
            _ => 0.0,
        }
    }

    fn shrink(self) -> f32 {
        match self {
            Self::Bottom => 1.0,
            _ => 0.0,
        }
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
    target: Binding<T>,
    apply: Rc<dyn Fn(&mut T, Size)>,
}

impl<T: 'static> SizeEdit<T> {
    pub fn new(target: impl Into<Binding<T>>, apply: impl Fn(&mut T, Size) + 'static) -> Self {
        Self {
            target: target.into(),
            apply: Rc::new(apply),
        }
    }
}

impl<T: 'static> Clone for SizeEdit<T> {
    fn clone(&self) -> Self {
        Self {
            target: self.target.clone(),
            apply: Rc::clone(&self.apply),
        }
    }
}

struct Target {
    size: Reactive<Size>,
    resize: Rc<dyn Fn(Size)>,
    min: Size,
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
        Size::new(
            max.width.max(self.min.width),
            max.height.max(self.min.height),
        )
    }

    fn request(&self, raw: Size) {
        let bound = self.bound();
        (self.resize)(Size::new(
            raw.width.clamp(self.min.width, bound.width),
            raw.height.clamp(self.min.height, bound.height),
        ));
    }

    fn value(&self, edge: ResizeEdge) -> Option<NumericValue> {
        let now = edge.along(self.size.get());
        let (min, max) = (edge.along(self.min), edge.along(self.bound()));
        // A size set from outside, or a bound that shrank before the next request, leaves the box outside the range a drag keeps to, and the reading still has to say how big it is.
        NumericValue::new(
            f64::from(min.min(now))..=f64::from(max.max(now)),
            f64::from(now),
        )
        .ok()
    }

    fn dragged(&self, edge: ResizeEdge, from: Size, (dx, dy): (f32, f32)) -> Size {
        let reach = self.growth.factor() / self.scale.get();
        let (dx, dy) = (dx * outward() * reach, dy * reach);
        Size::new(
            from.width + if edge.widens() { dx } else { 0.0 },
            from.height + if edge.deepens() { dy } else { 0.0 },
        )
    }

    /// The size `steps` of a step along `edge` reach from where it stands, larger for a positive count whichever way the edge faces: what a reader's increment and decrement ask for.
    fn stepped(&self, edge: ResizeEdge, steps: f32) -> Size {
        let now = self.size.get();
        match edge {
            ResizeEdge::Bottom => Size::new(now.width, now.height + steps * self.step),
            _ => Size::new(now.width + steps * self.step, now.height),
        }
    }

    fn keyed(&self, edge: ResizeEdge, named: &NamedKey) -> Option<Size> {
        let now = self.size.get();
        let step = self.step * step_factor(telar::modifiers());
        let across = step * outward();
        let along = |value: f32| match edge {
            ResizeEdge::Bottom => Size::new(now.width, value),
            _ => Size::new(value, now.height),
        };
        match (edge, named) {
            (ResizeEdge::End, NamedKey::ArrowRight) => Some(along(now.width + across)),
            (ResizeEdge::End, NamedKey::ArrowLeft) => Some(along(now.width - across)),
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

fn outward() -> f32 {
    match current_direction() {
        Direction::Ltr => 1.0,
        Direction::Rtl => -1.0,
    }
}

fn handle_fill(lit: bool, edge: ResizeEdge, tokens: &ResizableTokens) -> Option<Color> {
    match (lit, edge) {
        (true, _) => Some(tokens.active()),
        (false, ResizeEdge::Corner) => Some(tokens.grip()),
        (false, _) => None,
    }
}

/// One handle of a [`resizable`](crate::resizable), for content whose size is kept elsewhere, such as a canvas its settings size or a column of a table, and laid out by its caller: [`End`](ResizeEdge::End) after the content in a row, whose height it spans; [`Bottom`](ResizeEdge::Bottom) in a row under the content, whose width it takes beside the corner; [`Corner`](ResizeEdge::Corner) at the end of that row. Every drag is a [`Transaction`] on what [`edits`](Self::edits) writes into, so Escape puts it back whole.
pub struct Props<T: Clone + PartialEq + 'static> {
    #[props(default)]
    pub edge: ResizeEdge,
    /// The size the content has now, in the units [`edits`](Self::edits) takes: what a drag and a key step start from, and what a reader hears.
    #[props(into, default)]
    pub size: Reactive<Size>,
    /// What every size a drag or a key step asks for is written into, kept within [`min`](Self::min) and [`max`](Self::max).
    pub edits: SizeEdit<T>,
    /// Smallest size.
    #[props(default)]
    pub min: Size,
    /// Largest size, read whenever a resize is bounded, and never below [`min`](Self::min). `None` (the default) is unbounded.
    #[props(some, into, default)]
    pub max: Option<Reactive<Size>>,
    /// Whether the content stays put at its start or is centered as it grows.
    #[props(default)]
    pub growth: ResizeGrowth,
    /// Pointer px per unit of size: content drawn zoomed passes its zoom, so the edge dragged stays under the pointer. Default 1.
    #[props(into, default = Reactive::Const(1.0_f32))]
    pub scale: Reactive<f32>,
    /// One unscaled arrow-key step, in units of size, 16 by default; Shift makes it larger. A step that is not above zero is an error when the handle is built.
    #[props(default = DEFAULT_STEP)]
    pub step: f32,
    /// Thickness in px. `None` (the default) is the [`ResizableTokens`] thickness.
    #[props(some, default)]
    pub thickness: Option<f32>,
    /// What a reader calls an edge handle. `None` (the default) uses the localized `telar_components.resize_width` or `telar_components.resize_height` message. The corner has no name, since a reader never meets it.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// Amends the paint of the handle at rest, under the pointer and while dragged.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
}

let edge = props.edge;
let step = shared::positive_step("resize_handle", props.step)?;
let thickness = props.thickness;
let SizeEdit {
    target: edited,
    apply,
} = props.edits.clone();
let transaction = Transaction::new(edited);
let target = Rc::new(Target {
    size: props.size.clone(),
    resize: Rc::new(move |size| edit_through(transaction, |value| apply(value, size))),
    min: props.min,
    max: props.max.clone(),
    growth: props.growth,
    scale: props.scale.clone(),
    step,
});
let tokens = memo(ResizableTokens::current);
let own = signal(Rect::default());
let latch = Rc::new(Latch::default());
let (hovered, dragging) = (signal(false), signal(false));
let drag = {
    let (target, latch) = (Rc::clone(&target), Rc::clone(&latch));
    move |x: f32, y: f32| {
        let (grab, pointer) = latch.hold(own.peek(), (x, y), || {
            dragging.set(true);
            target.size.get()
        });
        target.request(target.dragged(edge, grab.from, grab.travel(pointer)));
    }
};
let let_go = move || {
    latch.release();
    dragging.set(false);
};
let label = props.label.clone();
let name = move || match &label {
    Some(label) => label.get(),
    None => strings::text(edge.default_label()),
};
let reading = {
    let target = Rc::clone(&target);
    move || target.value(edge)
};
let stepped = {
    let target = Rc::clone(&target);
    move |direction: Step| {
        let before = edge.along(target.size.get());
        let steps = match direction {
            Step::Increment => 1.0,
            Step::Decrement => -1.0,
        };
        target.request(target.stepped(edge, steps));
        edge.along(target.size.get()) != before
    }
};
let keys = move |key: &Key| -> bool {
    let Key::Named(named) = key else {
        return false;
    };
    let Some(next) = target.keyed(edge, named) else {
        return false;
    };
    target.request(next);
    true
};
let style = props.style.clone();

[view]
if let Some(orientation) = edge.orientation()
    box role:splitter oriented:(orientation) a11y_label:(name()) valued:(reading()) stepped:(move |direction| stepped(direction)) on_focused_key:(move |key: &Key| keys(key))
            width:(edge.width(thickness.unwrap_or($tokens.thickness()))) height:(edge.height(thickness.unwrap_or($tokens.thickness()))) grow:(edge.grow()) shrink:(edge.shrink()) min_width:0
            fill:(handle_fill($hovered || $dragging, edge, &$tokens)) surface:(style.clone()) track_rect:own
            cursor:(Reactive::of(move || edge.cursor())) drag_threshold:(DRAG_THRESHOLD) drag_transaction:transaction
            on_hover:(move |now| hovered.set(now)) on_drag:(move |x, y| drag(x, y)) on_drag_end:(move |_x, _y| let_go()) on_drag_cancel:(move || let_go())
else
    box width:(edge.width(thickness.unwrap_or($tokens.thickness()))) height:(edge.height(thickness.unwrap_or($tokens.thickness()))) grow:(edge.grow()) shrink:(edge.shrink()) min_width:0
            fill:(handle_fill($hovered || $dragging, edge, &$tokens)) surface:(style.clone()) track_rect:own
            cursor:(Reactive::of(move || edge.cursor())) drag_threshold:(DRAG_THRESHOLD) drag_transaction:transaction
            on_hover:(move |now| hovered.set(now)) on_drag:(move |x, y| drag(x, y)) on_drag_end:(move |_x, _y| let_go()) on_drag_cancel:(move || let_go())

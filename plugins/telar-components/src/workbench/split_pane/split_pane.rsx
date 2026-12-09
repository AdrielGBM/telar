[logic]
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::{
    Axis, Binding, BorderRadius, Color, ControlSize, Cursor, Direction, DragAxis, Key,
    NamedKey, NodeId, NumericValue, Rect, RwSignal, SizeDimension, SurfaceAmendment, Timer,
    Transaction, direction_at, drag_start, use_direction,
    focus::{Role, Step},
    run_after, step_factor,
};

use crate::shared;
use crate::shared::edit::write_through;
use crate::strings;
use crate::workbench::resizable::resize_handle::{ResizableTokens, rule_fill};

const DEFAULT_SIZE: f32 = 240.0;
const DEFAULT_STEP: f32 = 16.0;

/// A split pane's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the splitter paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct SplitPaneTokens {
    /// Width of the gap between the panes. The splitter is grabbed from a strip reaching half a gap over each pane, and further where a narrow gap needs it to be [`MIN_TARGET`](telar::MIN_TARGET) across, as every control is, so a pointer target the size of any other control stands around the thin rule drawn in the gap; a control in a pane keeps its own rect, and what a pane keeps at its edge past the strip, such as a scrollbar, stays its own. `None` is [`metrics::gap_sm`](crate::metrics::gap_sm) at the regular size.
    #[token(or = || shared::gap_sm(ControlSize::Regular))]
    pub thickness: Option<f32>,
}

/// Which pane [`SplitPaneProps::size`], the limits and the collapse belong to; the other pane takes the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum SizedPane {
    /// The pane at the inline start of a row, or at the top of a column.
    #[default]
    First,
    /// The pane at the inline end of a row, or at the bottom of a column: a panel that keeps its size while the window grows.
    Second,
}

impl SizedPane {
    /// Which way the sized pane grows as the splitter moves toward the end of the split.
    fn toward_end(self) -> f32 {
        match self {
            Self::First => 1.0,
            Self::Second => -1.0,
        }
    }
}

/// The landmark a reader finds the pane that takes the rest in, with the splitter: see [`SplitPaneProps::region`].
#[derive(Clone)]
pub struct SplitRegion {
    /// The landmark role the region has.
    pub role: Role,
    /// What a reader calls the region.
    pub label: Reactive<String>,
}

impl SplitRegion {
    /// A region of `role` that a reader finds under `label`.
    pub fn new(role: Role, label: impl telar::IntoReading<String>) -> Self {
        Self {
            role,
            label: label.into_reading(),
        }
    }
}

/// How far the sized pane may shrink or grow along the split: in px, or as a fraction of the whole split.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaneLimit {
    /// A size in px.
    Px(f32),
    /// A share of the whole split, from `0.0` to `1.0`.
    Fraction(f32),
}

impl PaneLimit {
    fn px(self, total: f32) -> f32 {
        match self {
            Self::Px(px) => px,
            Self::Fraction(fraction) => fraction * total,
        }
    }

    fn dimension(self) -> SizeDimension {
        match self {
            Self::Px(px) => SizeDimension::Px(px),
            Self::Fraction(fraction) => SizeDimension::Percent(fraction),
        }
    }

    fn valid(self) -> bool {
        match self {
            Self::Px(px) => px >= 0.0,
            Self::Fraction(fraction) => (0.0..=1.0).contains(&fraction),
        }
    }
}

/// The room the sized pane may take: at least `min`, and at most `max` where there is one.
#[derive(Clone, Copy)]
struct Limits {
    min: PaneLimit,
    max: Option<PaneLimit>,
}

impl Limits {
    /// `min` and `max`, or the error a split is built with when either cannot be a size or `max` is below `min` in the same unit. A px bound and a fraction are compared once the split's size is known, and the larger one then wins.
    fn new(min: PaneLimit, max: Option<PaneLimit>) -> Result<Self, LayoutError> {
        let refused =
            |reason: String| Err(LayoutError::Engine(format!("split_pane: {reason}")));
        if let Some(limit) = [Some(min), max]
            .into_iter()
            .flatten()
            .find(|limit| !limit.valid())
        {
            return refused(format!("{limit:?} is not a size a pane can take"));
        }
        let inverted = match (min, max) {
            (PaneLimit::Px(min), Some(PaneLimit::Px(max)))
            | (PaneLimit::Fraction(min), Some(PaneLimit::Fraction(max))) => max < min,
            _ => false,
        };
        match inverted {
            true => refused(format!("its max {max:?} is below its min {min:?}")),
            false => Ok(Self { min, max }),
        }
    }

    fn range(self, total: f32, bar: f32) -> (f32, f32) {
        let measured = total > 0.0;
        let room = match measured {
            true => (total - bar).max(0.0),
            false => f32::INFINITY,
        };
        let lo = match (measured, self.min) {
            (false, PaneLimit::Fraction(_)) => 0.0,
            (_, min) => min.px(total),
        };
        let hi = match (measured, self.max) {
            (_, None) | (false, Some(PaneLimit::Fraction(_))) => room,
            (_, Some(max)) => max.px(total),
        };
        let hi = hi.min(room);
        (lo.min(hi), hi)
    }
}

/// The sized pane's size along the split, bound in the unit it keeps while the split itself is resized. A drag or a key writes it back in the same unit.
#[derive(Clone)]
pub enum PaneSize {
    /// In px: the pane keeps its size while the split grows, as a sidebar does.
    Px(Binding<f32>),
    /// As a share of the whole split, from `0.0` to `1.0`: both panes keep their proportion while the split grows.
    Fraction(Binding<f32>),
}

impl PaneSize {
    fn bound(&self) -> Binding<f32> {
        match self {
            Self::Px(bound) | Self::Fraction(bound) => bound.clone(),
        }
    }

    fn unit(&self) -> Unit {
        match self {
            Self::Px(_) => Unit::Px,
            Self::Fraction(_) => Unit::Fraction,
        }
    }
}

#[derive(Clone, Copy)]
enum Unit {
    Px,
    Fraction,
}

impl Unit {
    fn px(self, value: f32, total: f32) -> f32 {
        match self {
            Self::Px => value,
            Self::Fraction => value * total,
        }
    }

    /// `px` in this unit, or `None` for a share of a split not measured yet.
    fn of_px(self, px: f32, total: f32) -> Option<f32> {
        match self {
            Self::Px => Some(px),
            Self::Fraction => (total > 0.0).then(|| px / total),
        }
    }

    fn dimension(self, value: f32) -> SizeDimension {
        match self {
            Self::Px => SizeDimension::Px(value),
            Self::Fraction => SizeDimension::Percent(value),
        }
    }

    /// How a reader is told the size: in px, or in percent of the split.
    fn reading_scale(self, total: f32) -> Option<f32> {
        match self {
            Self::Px => Some(1.0),
            Self::Fraction => (total > 0.0).then(|| 100.0 / total),
        }
    }
}

/// How the sized pane is laid out along the split, open or collapsed.
#[derive(Clone, Copy)]
struct Sizing {
    orientation: Axis,
    unit: Unit,
    limits: Limits,
    collapsed_size: f32,
}

impl Sizing {
    fn extent(self, axis: Axis, size: f32, collapsed: bool) -> Option<SizeDimension> {
        let extent = match collapsed {
            true => SizeDimension::Px(self.collapsed_size),
            false => self.unit.dimension(size),
        };
        (axis == self.orientation).then_some(extent)
    }

    fn least(self, axis: Axis, collapsed: bool) -> Option<SizeDimension> {
        (axis == self.orientation && !collapsed).then(|| self.limits.min.dimension())
    }

    fn most(self, axis: Axis, collapsed: bool) -> Option<SizeDimension> {
        let max = self
            .limits
            .max
            .filter(|_| axis == self.orientation && !collapsed)?;
        Some(max.dimension())
    }

    fn shown(self, collapsed: bool) -> bool {
        !collapsed || self.collapsed_size > 0.0
    }

    /// Where a drag to `raw` closes the pane, when it can be collapsed: past halfway from its least open size down to what stays of it collapsed.
    fn shuts(self, raw: f32, least: f32) -> bool {
        least > self.collapsed_size && raw < (least + self.collapsed_size) / 2.0
    }
}

/// `length` along `axis` when the split runs that way: the gap's and the rule's extent along the split, their cross extent left to stretch.
fn along_split(orientation: Axis, axis: Axis, length: f32) -> Option<f32> {
    (axis == orientation).then_some(length)
}

fn main(orientation: Axis, rect: Rect) -> f32 {
    match orientation {
        Axis::Horizontal => rect.width,
        Axis::Vertical => rect.height,
    }
}

fn along(orientation: Axis, x: f32, y: f32) -> f32 {
    match orientation {
        Axis::Horizontal => x,
        Axis::Vertical => y,
    }
}

pub(crate) fn bar_thickness() -> f32 {
    SplitPaneTokens::current().thickness()
}

/// The space the splitter keeps along `axis` at each end of the gap: the panes' corner `radius` along the gap, which runs across the split, and none across it.
fn short_of_curves(orientation: Axis, axis: Axis, radius: f32) -> f32 {
    match axis == orientation {
        true => 0.0,
        false => radius,
    }
}

/// Two panes, [`first`](Self::first) and [`second`](Self::second), divided by a splitter, dragged or stepped with the keys to resize one of them, the first unless [`sized`](Self::sized) says otherwise; the other takes the rest. A drag is undone whole by Escape. Splits nest for more panes: a sidebar beside an editor stacked over a panel is a split inside the second pane of another.
pub struct Props {
    /// Which way the panes are laid: across (the default), the first at the inline start, or stacked, the first on top. The splitter runs the other way.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// The pane the size, the limits and the collapse apply to.
    #[props(default)]
    pub sized: SizedPane,
    /// Size of the sized pane along the split, in px or as a share of the split, bound to a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)). It keeps the size a collapse will restore, so a caller persisting it never stores zero. `None` (the default) is a split that keeps its own size, starting at 240 px.
    #[props(some, default)]
    pub size: Option<PaneSize>,
    /// Smallest size of the sized pane. Nothing by default.
    #[props(default = PaneLimit::Px(0.0))]
    pub min: PaneLimit,
    /// Largest size of the sized pane. `None` (the default) leaves it bounded only by the room the split has. One below [`min`](Self::min) in the same unit, a negative size or a fraction outside `0.0..=1.0` is an error when the split is built.
    #[props(some, default)]
    pub max: Option<PaneLimit>,
    /// Whether the sized pane is collapsed, bound to a signal or a part of a value one holds. A collapsed pane takes [`collapsed_size`](Self::collapsed_size) while [`size`](Self::size) keeps its last value. `None` (the default) is a split that keeps its own, starting open.
    #[props(some, into, default)]
    pub collapsed: Option<Binding<bool>>,
    /// How much of the sized pane stays while it is collapsed, in px along the split: a panel folded down to its strip of tabs, which a press brings back. `0.0` (the default) folds it away entirely.
    #[props(default)]
    pub collapsed_size: f32,
    /// Whether the sized pane collapses: on a double-click or Enter on the splitter, and when a drag takes the splitter past halfway from [`min`](Self::min) down to [`collapsed_size`](Self::collapsed_size), where it snaps shut until the drag comes back past that point, opening it at `min`. On by default.
    #[props(default = true)]
    pub collapsible: bool,
    /// Whether a quiet rule shows in the gap at rest. On by default, for panes that do not set themselves apart; an application whose panes are framed surfaces turns it off, and the gap is only the background between them. A drag shows the rule either way.
    #[props(default = true)]
    pub divider: bool,
    /// The radius of the panes' corners, in px, for panes drawn rounded: the rule keeps that far from each end of the gap, so it runs between the straights of the panes' edges rather than past their curves. 0 (the default) for square panes.
    #[props(into, default)]
    pub radius: Reactive<f32>,
    /// One unscaled arrow-key step in px, 16 by default; Shift makes it larger. A step that is not above zero is an error when the split is built.
    #[props(default = DEFAULT_STEP)]
    pub step: f32,
    /// What a reader calls the splitter. `None` (the default) uses the localized `telar_components.resize` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// A landmark around the pane that takes the rest and the splitter, for a split whose panes are landmarks: a reader then finds the splitter inside a region rather than between two, collapsed or not. The sized pane stays the caller's to announce. `None` (the default) leaves the splitter between the panes.
    #[props(some, default)]
    pub region: Option<SplitRegion>,
    /// Amends the paint of the rule drawn in the gap — the split's **principal surface** — at rest and while dragged. See [`telar::SurfaceStyle`] for when a theme token or [`SplitPaneTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What the first pane holds: at the inline start of a row, or at the top of a column.
    #[props(default)]
    pub first: Children,
    /// What the second pane holds: at the inline end of a row, or at the bottom of a column.
    #[props(default)]
    pub second: Children,
}

let limits = Limits::new(props.min, props.max)?;
let step = shared::positive_step("split_pane", props.step)?;
let orientation = props.orientation;
let sized = props.sized;
let collapsible = props.collapsible;
let divider = props.divider;
let pane_size = props
    .size
    .clone()
    .unwrap_or_else(|| PaneSize::Px(signal(DEFAULT_SIZE).into()));
let unit = pane_size.unit();
let size = pane_size.bound();
let sizing = Sizing {
    orientation,
    unit,
    limits,
    collapsed_size: props.collapsed_size.max(0.0),
};
let collapsed: Binding<bool> = props
    .collapsed
    .clone()
    .unwrap_or_else(|| signal(false).into());
let transaction = Transaction::new(size.clone());
let tokens = memo(SplitPaneTokens::current);
let sized_rect = signal(Rect::default());
let rest_rect = signal(Rect::default());
let dragging = signal(false);
let handles = memo(ResizableTokens::current);
let (hovered, rested) = (signal(false), signal(false));
let resting: Rc<Cell<Option<Timer>>> = Rc::default();
let rest = move |now: bool| {
    hovered.set(now);
    rested.set(false);
    resting.set(now.then(|| {
        let delay = Duration::from_secs_f64(f64::from(handles.get().hover_delay()) / 1_000.0);
        run_after(delay, move || rested.set(true))
    }));
};

let applied: Rc<dyn Fn() -> f32> = {
    let collapsed = collapsed.clone();
    Rc::new(move || match collapsed.get() {
        true => sizing.collapsed_size,
        false => main(orientation, sized_rect.get()),
    })
};
let total: Rc<dyn Fn() -> f32> = {
    let applied = Rc::clone(&applied);
    Rc::new(move || applied() + main(orientation, rest_rect.get()) + bar_thickness())
};
let range: Rc<dyn Fn() -> (f32, f32)> = {
    let total = Rc::clone(&total);
    Rc::new(move || limits.range(total(), bar_thickness()))
};
let bound_px = {
    let total = Rc::clone(&total);
    move || unit.px(transaction.target().peek(), total())
};
let toward_end = sized.toward_end();
let splitter: RwSignal<Option<NodeId>> = signal(None);
let sign = move || {
    let rtl = splitter.get().map_or_else(use_direction, direction_at) == Direction::Rtl;
    let reading = match orientation == Axis::Horizontal && rtl {
        true => -1.0,
        false => 1.0,
    };
    reading * toward_end
};
let open = {
    let collapsed = collapsed.clone();
    move || {
        if collapsed.peek() {
            collapsed.set(false);
        }
    }
};
let toggle: Rc<dyn Fn()> = {
    let collapsed = collapsed.clone();
    Rc::new(move || {
        if collapsible {
            collapsed.set(!collapsed.peek());
        }
    })
};
let move_to: Rc<dyn Fn(f32)> = {
    let (range, total, open) = (Rc::clone(&range), Rc::clone(&total), open.clone());
    Rc::new(move |raw: f32| {
        let (lo, hi) = range();
        let Some(next) = unit.of_px(raw.clamp(lo, hi), total()) else {
            return;
        };
        open();
        write_through(transaction, next);
    })
};
let drag_to = {
    let (range, move_to, collapsed) =
        (Rc::clone(&range), Rc::clone(&move_to), collapsed.clone());
    move |raw: f32| {
        let (lo, _) = range();
        if !(collapsible && sizing.shuts(raw, lo)) {
            move_to(raw);
            return;
        }
        // Shut by a drag, the pane keeps the size it had before the stroke, which is what opening it again brings back.
        if let Some(before) = transaction.before() {
            write_through(transaction, before);
        }
        if !collapsed.peek() {
            collapsed.set(true);
        }
    }
};
let collapsed_before: Rc<Cell<Option<bool>>> = Rc::default();
let drag = {
    let (applied, collapsed, collapsed_before) = (
        Rc::clone(&applied),
        collapsed.clone(),
        Rc::clone(&collapsed_before),
    );
    move |x: f32, y: f32| {
        if !dragging.peek() {
            collapsed_before.set(Some(collapsed.peek()));
            dragging.set(true);
        }
        let local = along(orientation, x, y);
        let grabbed =
            drag_start().map_or(local, |start| along(orientation, start.at.0, start.at.1));
        drag_to(applied() + (local - grabbed) * sign());
    }
};
let let_go = {
    let collapsed_before = Rc::clone(&collapsed_before);
    move || {
        dragging.set(false);
        collapsed_before.set(None);
    }
};
let cancel = {
    let collapsed = collapsed.clone();
    move || {
        dragging.set(false);
        if let Some(was) = collapsed_before.take() {
            collapsed.set(was);
        }
    }
};
let stepped = {
    let (collapsed, move_to, open, bound_px) = (
        collapsed.clone(),
        Rc::clone(&move_to),
        open.clone(),
        bound_px.clone(),
    );
    move |direction: Step| match (direction, collapsed.peek()) {
        (Step::Increment, true) => {
            open();
            true
        }
        (Step::Decrement, true) => false,
        (direction, false) => {
            let before = transaction.target().peek();
            let grows = match direction {
                Step::Increment => step,
                Step::Decrement => -step,
            };
            move_to(bound_px() + grows);
            transaction.target().peek() != before
        }
    }
};
let keys = {
    let (collapsed, toggle) = (collapsed.clone(), Rc::clone(&toggle));
    move |key: &Key| -> bool {
        let held = telar::modifiers();
        let Key::Named(named) = key else {
            return false;
        };
        let grows = match (orientation, named) {
            (Axis::Horizontal, NamedKey::ArrowRight) => sign(),
            (Axis::Horizontal, NamedKey::ArrowLeft) => -sign(),
            (Axis::Vertical, NamedKey::ArrowDown) => toward_end,
            (Axis::Vertical, NamedKey::ArrowUp) => -toward_end,
            _ => 0.0,
        };
        if grows != 0.0 {
            match collapsed.peek() {
                true => open(),
                false => move_to(bound_px() + grows * step * step_factor(held)),
            }
            return true;
        }
        match named {
            NamedKey::Home => move_to(f32::NEG_INFINITY),
            NamedKey::End => move_to(f32::INFINITY),
            NamedKey::Enter if collapsible => toggle(),
            _ => return false,
        }
        true
    }
};
let reading = move || {
    let (lo, hi) = range();
    let now = applied();
    let scale = unit.reading_scale(total())?;
    // A collapsed pane, or a window shrunk past the limits before the next layout, puts the bar outside the range a drag keeps to, and the reading still has to say where it stands.
    NumericValue::new(
        f64::from(lo.min(now) * scale)..=f64::from(hi.max(now) * scale),
        f64::from(now * scale),
    )
    .ok()
};
let label = props.label.clone();
let name = move || match &label {
    Some(label) => label.get(),
    None => strings::text(strings::RESIZE),
};
let region_role = props.region.as_ref().map(|region| region.role.clone());
let region_label = props.region.as_ref().map(|region| region.label.clone());
let region_name = move || region_label.as_ref().map(Reactive::get).unwrap_or_default();
let (splitter_axis, held_to, resize_cursor) = match orientation {
    Axis::Horizontal => (Axis::Vertical, DragAxis::Horizontal, Cursor::ColResize),
    Axis::Vertical => (Axis::Horizontal, DragAxis::Vertical, Cursor::RowResize),
};

[view]
box axis:(orientation) grow:1 min_width:0 min_height:0
    if sized == SizedPane::First
        col clip shrink:0 track_rect:sized_rect shown:(sizing.shown($collapsed))
                width:(sizing.extent(Axis::Horizontal, $size, $collapsed)) height:(sizing.extent(Axis::Vertical, $size, $collapsed))
                min_width:(sizing.least(Axis::Horizontal, $collapsed)) min_height:(sizing.least(Axis::Vertical, $collapsed))
                max_width:(sizing.most(Axis::Horizontal, $collapsed)) max_height:(sizing.most(Axis::Vertical, $collapsed))
            children props.first
    box role:(region_role) a11y_label:(region_name()) axis:(orientation) grow:1 shrink:1 min_width:0 min_height:0
        if sized == SizedPane::Second
            col clip grow:1 shrink:1 min_width:0 min_height:0 track_rect:rest_rect
                children props.first
        box role:splitter node_id:splitter oriented:(splitter_axis) a11y_label:(name()) valued:(reading())
                axis:(orientation) justify:center shrink:0
                pad_x:(short_of_curves(orientation, Axis::Horizontal, props.radius.get())) pad_y:(short_of_curves(orientation, Axis::Vertical, props.radius.get()))
                width:(along_split(orientation, Axis::Horizontal, $tokens.thickness())) height:(along_split(orientation, Axis::Vertical, $tokens.thickness()))
                hit_outset_x:(along_split(orientation, Axis::Horizontal, $tokens.thickness() / 2.0).unwrap_or(0.0))
                hit_outset_y:(along_split(orientation, Axis::Vertical, $tokens.thickness() / 2.0).unwrap_or(0.0))
                cursor:(resize_cursor) drag_threshold:(telar::DRAG_THRESHOLD) drag_axis:(held_to) drag_transaction:transaction
                on_drag:(move |x, y| drag(x, y)) on_drag_end:(move |_x, _y| let_go()) on_drag_cancel:(move || cancel())
                on_double_press:(move || toggle()) stepped:(move |direction| stepped(direction)) on_key:(move |key: &Key| keys(key))
                on_hover:(move |now| rest(now))
            box a11y:hidden shrink:0 axis:(splitter_axis) justify:center align:center
                    width:(along_split(orientation, Axis::Horizontal, $handles.rule_width().min($tokens.thickness()))) height:(along_split(orientation, Axis::Vertical, $handles.rule_width().min($tokens.thickness())))
                    fill:(rule_fill(($hovered && $rested) || $dragging, divider, &$handles)) radius:(BorderRadius::FULL) surface:(props.style.clone())
        if sized == SizedPane::First
            col clip grow:1 shrink:1 min_width:0 min_height:0 track_rect:rest_rect
                children props.second
    if sized == SizedPane::Second
        col clip shrink:0 track_rect:sized_rect shown:(sizing.shown($collapsed))
                width:(sizing.extent(Axis::Horizontal, $size, $collapsed)) height:(sizing.extent(Axis::Vertical, $size, $collapsed))
                min_width:(sizing.least(Axis::Horizontal, $collapsed)) min_height:(sizing.least(Axis::Vertical, $collapsed))
                max_width:(sizing.most(Axis::Horizontal, $collapsed)) max_height:(sizing.most(Axis::Vertical, $collapsed))
            children props.second

//! [`StyledContainer`]: the painted box every interactive widget is built on — state styles, gestures, focus and transforms.

use std::cell::Cell;
use std::rc::Rc;

use crate::painting::painting;
use crate::transform_origin::{TransformOrigin, box_transform_about};
use geometry_core::{BorderRadius, Insets, Point, Rect, Transform};
use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::{
    Axis, ConsumedKeys, Cursor, Destination, DragOutcome, DroppedData, Event, IntoDestination, Key,
    KeyPress, NamedKey, OutgoingDrag, PointerButton, PointerHover, PointerSource, Toggled, Value,
    WindowCommand,
};
use reactive_core::{IntoReactive, Reactive, ReactiveSource, ReadSignal, RwSignal, effect, signal};
use renderer_core::{BackdropBlur, BlendMode, Border, Declared, PointerReach, RectStyle};
use theme_core::use_theme_tokens;
use ui_tree::{Component, EventResult, RenderNode};

use crate::child_host::{ChildSlot, DynHost};
use crate::context::{layout_signal, new_container};
use crate::cursor::{self, CursorClaim};
use crate::drag::DragGesture;
use crate::focus::{self, FocusId};
use crate::focus_ring::{FocusRing, band_inside, ring_of};
use crate::input_region::{self, Answering, InputHandle, InputMode, Placement};
use crate::layout_item::{LayoutItem, TrackedChildren, register_container};
use crate::link::Prefetches;
use crate::link_ahead::{self, LinkId};
use crate::pointer::{Pointing, dispatch_container_event, transform_pointer};
use crate::presence::{Departure, Mount, ShownFollower, Stance, Transition};
use crate::press::{Press, PressGesture, PressedBy};
use crate::press_away::{AwayGesture, PressAway};
use crate::surface_context::HomeSurface;
use crate::{Handler, KeptHandler};

/// The bool is [`KeyAnswer::took`], resolved at the builder so dispatch has one shape to call.
type KeyTable = Rc<dyn Fn(&Key) -> bool>;

type TransformFn = dyn Fn(Rect) -> Option<Transform>;
type AnchoredFn = dyn Fn() -> crate::Anchored;

/// What a key handler answers, which is either nothing at all or whether it took the key.
///
/// A binding on a key the runtime *also* uses has to be able to end it, and answers `bool`: Tab moves the focus and Space presses a control where nothing took them. A handler that only watches the keys it is offered answers `()`, and lets every one through.
pub trait KeyAnswer {
    /// Whether the handler took the key, leaving nothing for anyone else.
    fn took(self) -> bool;
}

impl KeyAnswer for () {
    fn took(self) -> bool {
        false
    }
}

impl KeyAnswer for bool {
    fn took(self) -> bool {
        self
    }
}

/// Sets `text` to what `node` knows of its text now, and again whenever a declaration it reads changes.
pub(crate) fn text_follows(node: NodeId, text: RwSignal<crate::BoxText>) {
    effect(move || {
        let now = crate::BoxText::of(node);
        if text.peek() != now {
            text.set(now);
        }
    });
}

/// Re-resolves `node`'s layout style whenever the reactive state `style` reads changes, and once now.
///
/// A style the node has nothing to apply part of to ([`LayoutError::Idle`]) leaves the node with the one it had, and is reported as [`set_layout_style`](layout_reactive::set_layout_style) reports it: nobody is there to be handed the error.
///
/// The general form of [`StyledContainer::styled_by`], for a widget that is not a container — a text leaf sized off the theme's `font_size`, a slider thumb sized off its `spacing`. It follows for as long as the owner it is called under lives.
pub fn style_follows(node: NodeId, style: impl Fn() -> LayoutStyle + 'static) {
    effect(move || crate::context::set_layout_style(node, style()));
}

/// What markup hands `role:` when it is an expression, `role:(Role::Heading(level))` or `role:(props.filter.then_some(Role::Button))`: a role, or an `Option` of one whose `None` leaves the box with no role at all: markup makes the box a Tab stop with [`StyledContainer::stop`] for a role a person operates, and describes it with [`StyledContainer::maybe_described_role`] otherwise.
pub trait IntoRole {
    /// The role to give, `None` for a box with none.
    fn into_role(self) -> Option<renderer_core::Role>;
}

impl IntoRole for renderer_core::Role {
    fn into_role(self) -> Option<renderer_core::Role> {
        Some(self)
    }
}

impl IntoRole for Option<renderer_core::Role> {
    fn into_role(self) -> Option<renderer_core::Role> {
        self
    }
}

/// What markup hands `reached_by:`: a closure, the way an owner's cursor reaches the box, a [`ReachedBy`](focus::ReachedBy), or an `Option` of one whose `None` leaves the box what its role makes it. Markup [presents](StyledContainer::presented) the box with what it holds.
pub trait IntoReachedBy {
    /// What drives the box, `None` for a box that is a control of its own or only described.
    fn into_reached_by(self) -> Option<focus::ReachedBy>;
}

impl<F: Fn() + 'static> IntoReachedBy for F {
    fn into_reached_by(self) -> Option<focus::ReachedBy> {
        Some(focus::ReachedBy::from(self))
    }
}

impl IntoReachedBy for focus::ReachedBy {
    fn into_reached_by(self) -> Option<focus::ReachedBy> {
        Some(self)
    }
}

impl IntoReachedBy for Option<focus::ReachedBy> {
    fn into_reached_by(self) -> Option<focus::ReachedBy> {
        self
    }
}

/// What markup hands `toggled:` as a handle written bare, `toggled:selected`: a state a component may or may not have been handed, decided by the value's type as an event's handler is. A signal, a binding or a reading is the state, and `None` is no state at all, for [`StyledContainer::maybe_toggled`].
pub trait IntoToggled {
    /// The state to follow, `None` for a box with no on/off state.
    fn into_toggled(self) -> Option<Reactive<bool>>;
}

impl IntoToggled for RwSignal<bool> {
    fn into_toggled(self) -> Option<Reactive<bool>> {
        Some(self.into_reactive())
    }
}

impl IntoToggled for reactive_core::Binding<bool> {
    fn into_toggled(self) -> Option<Reactive<bool>> {
        Some(self.into_reactive())
    }
}

impl IntoToggled for Reactive<bool> {
    fn into_toggled(self) -> Option<Reactive<bool>> {
        Some(self)
    }
}

impl<T: IntoToggled> IntoToggled for Option<T> {
    fn into_toggled(self) -> Option<Reactive<bool>> {
        self.and_then(IntoToggled::into_toggled)
    }
}

/// What markup hands `checked:` as a handle written bare: a check a component may or may not have been handed, a `bool` or one that may be ticked in part, `None` being no check at all, for [`StyledContainer::maybe_checked`].
pub trait IntoChecked {
    /// The check to follow, `None` for a box without one.
    fn into_checked(self) -> Option<Reactive<Toggled>>;
}

macro_rules! check_handles {
    ($($handle:ty),*) => {$(
        impl IntoChecked for $handle {
            fn into_checked(self) -> Option<Reactive<Toggled>> {
                Some(Reactive::of(move || self.get().into()))
            }
        }
    )*};
}

check_handles!(
    RwSignal<bool>,
    RwSignal<Toggled>,
    reactive_core::Binding<bool>,
    reactive_core::Binding<Toggled>,
    Reactive<bool>,
    Reactive<Toggled>
);

impl<T: IntoChecked> IntoChecked for Option<T> {
    fn into_checked(self) -> Option<Reactive<Toggled>> {
        self.and_then(IntoChecked::into_checked)
    }
}

/// Where a link goes, re-read whenever what it reads changes: anything [`StyledContainer::to`] takes — a typed route, a [`Location`](platform_core::Location), a [`page_anchor`](platform_core::page_anchor) or an [`external`](platform_core::external) address — or an `Option` of one, `None` being nowhere to go right now. What a component takes for its destination and hands a box's `to:`.
#[derive(Clone)]
pub struct LinkTarget {
    destination: Rc<dyn Fn() -> Option<Destination>>,
    prefetch: Option<Prefetches>,
}

impl LinkTarget {
    /// A destination worked out from what `read` reads, so the link follows a signal.
    pub fn of<D: IntoDestination>(read: impl Fn() -> D + 'static) -> Self {
        Self {
            destination: Rc::new(move || read().into_destination()),
            prefetch: None,
        }
    }

    /// Whether the link prepares its page as a person comes to it, as [`StyledContainer::prefetch`] says of a box: how a component that takes its destination is told, whichever it is. It does unless this reads false.
    pub fn prefetch(self, prefetch: impl Fn() -> bool + 'static) -> Self {
        Self {
            prefetch: Some(Rc::new(prefetch)),
            ..self
        }
    }

    /// Where the link goes now, `None` while it has nowhere to go.
    pub fn read(&self) -> Option<Destination> {
        (self.destination)()
    }

    /// Whether the link goes outside the application now: an [`external`](platform_core::external) address, which a link says it leaves for.
    pub fn leaves(&self) -> bool {
        matches!(self.read(), Some(Destination::External(_)))
    }
}

impl<D: IntoDestination + Clone + 'static> From<D> for LinkTarget {
    fn from(destination: D) -> Self {
        Self::of(move || destination.clone())
    }
}

/// What markup hands `to:` as a handle written bare, `to:target`: a destination a component may or may not have been handed, decided when the box is built. A [`LinkTarget`] makes the box a link, and `None` leaves it what it was, for [`StyledContainer::maybe_to`].
#[diagnostic::on_unimplemented(
    message = "`to:` written bare hands a `LinkTarget` or an `Option<LinkTarget>`, and `{Self}` is neither",
    label = "not a `LinkTarget` or an `Option<LinkTarget>`",
    note = "a destination read as it changes is written as an expression, such as `to:page.clone()` or `to:Page::Home`, or made a `LinkTarget` first"
)]
pub trait IntoLinkTarget {
    /// The destination to make the box a link to, `None` for a box that is no link.
    fn into_link_target(self) -> Option<LinkTarget>;
}

impl IntoLinkTarget for LinkTarget {
    fn into_link_target(self) -> Option<LinkTarget> {
        Some(self)
    }
}

impl IntoLinkTarget for Option<LinkTarget> {
    fn into_link_target(self) -> Option<LinkTarget> {
        self
    }
}

/// Lays `place` over the style `node` declares, now, whenever the node declares another, and whenever what `place` reads changes: how a caller sizes and positions an item it places (`width:`, `grow:`, `self:` on a component call), over what the item says about itself, the caller's winning.
///
/// Refused when the item is a box with `contents`, which takes no part in layout, and `place` changes more than whether it is shown: a loop or a reading `if` or `match` among the items a component places is one, and so is a component whose root is one of them. So is a `place` that declares anything else the item has nothing to apply it to. The first refusal is the answer here; a later one, once what `place` reads has changed, goes to [`report_refused`](layout_reactive::report_refused).
pub fn place_item(
    node: NodeId,
    place: impl Fn(LayoutStyle) -> LayoutStyle + 'static,
) -> Result<(), LayoutError> {
    let place: Rc<dyn Fn(LayoutStyle) -> LayoutStyle> = Rc::new(place);
    let first = Rc::new(Cell::new(Some(Ok(()))));
    let answer = Rc::clone(&first);
    effect(move || {
        let placed = layout_reactive::place_layout(node, Rc::clone(&place));
        match (answer.take(), placed) {
            (Some(_), placed) => answer.set(Some(placed)),
            (None, Err(error)) => layout_reactive::report_refused(node, &error),
            (None, Ok(())) => {}
        }
    });
    first.take().unwrap_or(Ok(()))
}

/// The states a box paints differently in, **in precedence order**: the first one engaged wins.
///
/// A list rather than a chain of `else if`, so a new state is added by putting it at the right place here instead of at the right place inside `view()` — where the order was a comment and nothing held the code to it.
const PAINT_STATES: [PaintState; 3] = [PaintState::Disabled, PaintState::Active, PaintState::Hover];

/// One of the box's paint states. See [`PAINT_STATES`] for the order they resolve in.
#[derive(Clone, Copy)]
enum PaintState {
    /// A control that cannot be used must not also look pressable, so this is ahead of every other state.
    Disabled,
    /// A primary pointer held down inside the box — CSS `:active`.
    Active,
    /// Mouse only, like the hover callback.
    Hover,
}

/// The paint a box swaps in per state, and the state itself.
///
/// One value so "does this box repaint on a pointer transition" is a question with an owner, instead of a term someone has to remember to add to a disjunction spelled out at the top of `on_event`.
struct StateStyle {
    // Mouse only, like the hover callback.
    hover: Option<Box<dyn Fn(Rect) -> RectStyle>>,
    is_hovered: RwSignal<bool>,
    // The pressed / CSS `:active` state, taking precedence over `hover`. Mouse and touch; cleared on release, leave, drag-off, or a long press answering it.
    active: Option<Box<dyn Fn(Rect) -> RectStyle>>,
    is_active: RwSignal<bool>,
    // The press that made the box active, whose pressed look a long press answering it ends before the finger lifts.
    pressed_by: Cell<Pointing>,
    // Ahead of every other state: a control that cannot be used must not also look pressable.
    disabled: Option<Box<dyn Fn(Rect) -> RectStyle>>,
    // Laid *over* whichever state won, not instead of it.
    focus: Option<FocusPaint>,
    keyboard_cursor: Option<Rc<dyn Fn() -> Option<FocusRing>>>,
}

/// What a box draws while it shows focus.
enum FocusPaint {
    Theme,
    Drawn(Box<dyn Fn(Rect) -> RectStyle>),
}

impl Default for StateStyle {
    fn default() -> Self {
        Self {
            hover: None,
            is_hovered: signal(false),
            active: None,
            is_active: signal(false),
            pressed_by: Cell::new(Pointing::Mouse),
            disabled: None,
            focus: None,
            keyboard_cursor: None,
        }
    }
}

impl StateStyle {
    /// Whether a pointer transition changes how the box looks, and so has to be tracked at all.
    fn repaints_on_pointer(&self) -> bool {
        self.hover.is_some() || self.active.is_some()
    }
}

/// What the box wants told about the pointer, beyond press and drag.
#[derive(Default)]
struct PointerHooks {
    hover: Option<KeptHandler<fn(bool)>>,
    // The continuous half of `hover`, which reports only the crossings.
    moved: Option<KeptHandler<fn(f32, f32)>>,
    pressed_within: Option<KeptHandler>,
    scroll: Option<KeptHandler<fn(f32, f32)>>,
    cursor: Option<CursorClaim>,
    engagement: Option<Engagement>,
}

impl PointerHooks {
    /// Whether anything here needs the pointer's moves. `cursor` counts: a box whose only claim is a shape still has to see the crossings that set and clear it.
    fn is_set(&self) -> bool {
        self.hover.is_some()
            || self.moved.is_some()
            || self.pressed_within.is_some()
            || self.scroll.is_some()
            || self.cursor.is_some()
            || self.engagement.is_some()
    }
}

/// Whether someone is at the box now, worked out once for whatever reads it: see [`StyledContainer::track_engaged`].
#[derive(Clone, Copy)]
struct Engagement {
    engaged: RwSignal<bool>,
    // The last touch press that landed in the box, while it still engages it.
    touched: RwSignal<Option<crate::pointer::TouchPress>>,
}

impl Engagement {
    fn new(hovered: RwSignal<bool>, node: NodeId) -> Self {
        let engagement = Self {
            engaged: signal(false),
            touched: signal(None),
        };
        let Self { engaged, touched } = engagement;
        effect(move || {
            let held_by_touch = touched
                .get()
                .filter(|&press| match crate::pointer::pointing() {
                    Pointing::Touch(last) => last == press || focus::holds_focus_within(node),
                    Pointing::Mouse => false,
                });
            if held_by_touch.is_none() && touched.peek().is_some() {
                touched.set(None);
            }
            let now = hovered.get() || held_by_touch.is_some() || focus::shows_focus_within(node);
            if engaged.peek() != now {
                engaged.set(now);
            }
        });
        engagement
    }

    fn pressed(self, source: &PointerSource) {
        if let (PointerSource::Touch { .. }, Pointing::Touch(press)) =
            (source, crate::pointer::pointing_now())
        {
            self.touched.set(Some(press));
        }
    }
}

/// Keeps `target` reading what `read` reads, writing it only when it changes.
fn mirror<T: Clone + PartialEq + 'static>(target: RwSignal<T>, read: impl Fn() -> T + 'static) {
    effect(move || {
        let now = read();
        if target.peek() != now {
            target.set(now);
        }
    });
}

/// What a box whose opacity is zero is to the pointer, the keyboard and a reader.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum WhenFaded {
    /// Out of all three, as a box that is not there.
    #[default]
    Unreachable,
    /// Hit, reached by Tab and read as it is at any other opacity.
    Reachable,
}

/// The box's place in the focus order, when it has one.
#[derive(Default)]
struct Focusable {
    // When set, the box joins the tab order and takes focus on tap.
    id: Option<FocusId>,
    // Whether Enter and Space fire the press the way a tap does. Set by `control`, because a control that answers a mouse and not a keyboard is the failure this path exists to make unspellable.
    activates: bool,
    // Registered when the box is given a `disabled` source; withdrawn on drop.
    scope: Option<focus::ScopeId>,
    // Set by `consumes_keys`; `None` keeps what the role keeps.
    consumes: Option<Rc<dyn Fn() -> Option<ConsumedKeys>>>,
    // Set by `presented`: something else holds the keyboard for this box, so a tap leaves focus where it is.
    presented: bool,
    roving: Option<(Rc<dyn crate::roving::Roving>, crate::MemberId)>,
    // Set by `entered`, whose mark is withdrawn as the box goes.
    entered: bool,
    // What was declared about the control before the box was registered as one, run with its id once it is, so a declaration does not depend on coming after the role.
    pending: Vec<Box<dyn FnOnce(FocusId)>>,
}

/// The painted box every interactive widget is built on: state styles, gestures, focus and transforms.
pub struct StyledContainer {
    node: NodeId,
    rect: ReadSignal<Rect>,
    style: Rc<dyn Fn(Rect) -> RectStyle>,
    state: StateStyle,
    // A closure, so `view()` and the pointer path both re-read it. `None` skips the call on pointer moves.
    disabled_source: Option<Rc<dyn Fn() -> bool>>,
    // A closure, so `view()` re-reads it and a `transition:opacity` resolves per render. `None` is opaque.
    opacity: Option<Rc<dyn Fn() -> f32>>,
    when_faded: WhenFaded,
    // Re-read by `view()` like the opacity. `None` composites normally.
    blend: Option<Box<dyn Fn() -> BlendMode>>,
    // Re-read by `view()` like the opacity. `None` blurs nothing.
    backdrop_blur: Option<Box<dyn Fn() -> f32>>,
    // Takes the laid-out `Rect` so rotate/scale can pivot on the box center; `None` means identity.
    transform: Option<Rc<TransformFn>>,
    // How the box comes and goes as the conditional it is built in shows and takes it out, drawn outside its own transform.
    presence: Option<Mount>,
    // What `on_arrived` runs, waiting for a presence declared after it.
    arrived: Option<KeptHandler>,
    // What `styled_by` keeps the box at, which a presence declared after it still plays through.
    shown: Option<ShownFollower>,
    // What `anchored:` sets it beside, which a presence that emerges from its target reads the side of.
    anchored: Option<Rc<AnchoredFn>>,
    // The one placement its own transform and its presence are hit-tested through, replaced whenever either is set.
    placement: Option<InputHandle>,
    // The transform a stroke was pressed under, so a box whose transform follows its own drag is still measured in the frame the drag started in.
    stroke_frame: Option<Option<Transform>>,
    children: TrackedChildren,
    // Set when the box holds a reactive fragment: static and dynamic children route through the host so they interleave in this node. `children` is empty in that case.
    dyn_host: Option<DynHost>,
    press: PressGesture,
    drag: DragGesture,
    drag_source: Option<crate::drag_drop::DragSource>,
    drop_zone: Option<crate::drag_drop::DropZone>,
    away: Option<AwayGesture>,
    pointer: PointerHooks,
    // A GLOBAL shortcut handler, not focused text input: key events carry no pointer position, so they are broadcast to every widget.
    on_key: Option<KeyTable>,
    // Hears a key the control holding the keyboard inside the box left. Set by `walks`.
    on_key_left: Option<Box<dyn Fn(&Key) -> bool>>,
    focusable: Focusable,
    // A focusable inside this box whose ring this box draws, for a frame around a control that is not one itself.
    frames_focus_of: Option<Box<dyn Fn() -> Option<FocusId>>>,
    ringed_by_frame: Option<Box<dyn Fn() -> bool>>,
    input: InputMode,
    inert: Option<Rc<dyn Fn() -> bool>>,
    registration: InputHandle,
    home: HomeSurface,
    // Whether a stroke that starts here is this box's and goes no further out.
    holds_stroke: bool,
    // What the box is, where it is more than a box. `None` reads it from what the box does.
    role: Option<renderer_core::Role>,
    link: Option<Rc<dyn Fn() -> Option<Destination>>>,
    link_token: Option<u64>,
    prefetch: Option<Prefetches>,
    // Whether the mouse was last seen over the link the box is.
    is_link_pointed: bool,
    commands: Option<crate::commands::BindingId>,
    // The command a press runs, for a control that runs one.
    runs: Option<crate::commands::ControlId>,
    current: Option<Rc<dyn Fn() -> bool>>,
    // Where a box that is no control sits; a control keeps it in the focus order with the rest of its state.
    position: Option<Rc<dyn Fn() -> Option<focus::SetPosition>>>,
    // Which way the rows a column header heads are sorted; a control also hands it to the focus order with the rest of its state.
    sort: Option<Rc<dyn Fn() -> Option<focus::SortDirection>>>,
    // What a box that is no control shows, such as how far a bar has filled; a control keeps it in the focus order.
    value: Option<Rc<dyn Fn() -> Option<Value>>>,
    help: BoxHelp,
    // The axis a box that is no control runs along, such as a rule; a control keeps it in the focus order.
    orientation: Option<Rc<dyn Fn() -> Option<Axis>>>,
    loading: Option<crate::loading::Loading>,
    joined_registrations: Vec<crate::joined::Registration>,
    surface_probe: Option<Rc<crate::joined::SurfaceProbe>>,
}

/// What a box that is no control says after its name, such as a group of controls described by its help and its error, and whether what it holds fails its checks; a control keeps it in the focus order.
#[derive(Default)]
struct BoxHelp {
    description: Option<Rc<dyn Fn() -> Option<String>>>,
    described_by: Option<Rc<dyn Fn() -> Option<NodeId>>>,
    invalid: Option<Rc<dyn Fn() -> bool>>,
}

impl BoxHelp {
    fn said_on(&self, semantics: renderer_core::Semantics) -> renderer_core::Semantics {
        renderer_core::Semantics {
            description: self
                .description
                .as_ref()
                .and_then(|read| read())
                .map(Into::into),
            described_by: self
                .described_by
                .as_ref()
                .and_then(|read| read())
                .map(|node| renderer_core::ElementId(node.into())),
            invalid: self.invalid.as_ref().is_some_and(|read| read()),
            ..semantics
        }
    }
}

impl StyledContainer {
    /// A box that paints `style` of its laid-out rect behind `children`: what a view's `box` builds, and a `col` or `row` that carries paint. One that paints nothing and only lays out is a [`Container`](crate::Container).
    pub fn new(
        layout_style: LayoutStyle,
        style: impl Fn(Rect) -> RectStyle + 'static,
        children: Vec<Box<dyn LayoutItem>>,
    ) -> Result<Self, LayoutError> {
        let (node, rect, children) = register_container(layout_style, children)?;
        Ok(Self::assemble(node, rect, Rc::new(style), children, None))
    }

    /// Everything a fresh box holds before any builder touches it; the two constructors differ only in where their children live.
    fn assemble(
        node: NodeId,
        rect: ReadSignal<Rect>,
        style: Rc<dyn Fn(Rect) -> RectStyle>,
        children: TrackedChildren,
        dyn_host: Option<DynHost>,
    ) -> Self {
        Self {
            node,
            rect,
            style,
            state: StateStyle::default(),
            disabled_source: None,
            opacity: None,
            when_faded: WhenFaded::Unreachable,
            blend: None,
            backdrop_blur: None,
            transform: None,
            presence: None,
            arrived: None,
            shown: None,
            anchored: None,
            placement: None,
            stroke_frame: None,
            children,
            dyn_host,
            press: PressGesture::default(),
            drag: DragGesture::default(),
            drag_source: None,
            drop_zone: None,
            away: None,
            pointer: PointerHooks::default(),
            on_key: None,
            on_key_left: None,
            focusable: Focusable::default(),
            frames_focus_of: None,
            ringed_by_frame: None,
            input: InputMode::Auto,
            inert: None,
            registration: InputHandle::new(),
            home: HomeSurface::here(),
            holds_stroke: false,
            role: None,
            link: None,
            link_token: None,
            prefetch: None,
            is_link_pointed: false,
            commands: None,
            runs: None,
            current: None,
            position: None,
            sort: None,
            value: None,
            help: BoxHelp::default(),
            orientation: None,
            loading: None,
            joined_registrations: Vec::new(),
            surface_probe: None,
        }
    }

    /// A styled box whose children are a mix of static widgets and reactive fragments (`ChildSlot`s), reconciled into this box's own node so they inherit its flex direction/gap — the transparent `box`-with-a-`for` path (see [`Container::from_slots`](crate::Container::from_slots)).
    pub fn from_slots(
        layout_style: LayoutStyle,
        style: impl Fn(Rect) -> RectStyle + 'static,
        slots: Vec<ChildSlot>,
    ) -> Result<Self, LayoutError> {
        let slots = match crate::child_host::fixed(slots) {
            Ok(children) => return Self::new(layout_style, style, children),
            Err(slots) => slots,
        };
        let node = new_container(layout_style, &[])?;
        let rect = layout_signal(node).expect("new_container always registers a signal");
        let dyn_host = DynHost::build(node, slots);
        Ok(Self::assemble(
            node,
            rect,
            Rc::new(style),
            Vec::new(),
            Some(dyn_host),
        ))
    }

    /// This box, for a backend whose output is a document: what it is, and what it asked layout for.
    ///
    /// The role is derived rather than declared — a box a press activates *is* a button whether or not anybody said so, and one that declines pointer events is one the document should let events through.
    fn element(&self, painted: &RectStyle, raised: bool) -> std::sync::Arc<renderer_core::Element> {
        let mut semantics = renderer_core::Semantics::of(crate::element::role_of(
            self.role.as_ref(),
            self.press.activates(),
        ));
        semantics.pointer = self.pointer_reach();
        // Read inside `view()`, so what a reader is told and what is drawn are the same frame.
        match self.focusable.id {
            Some(id) => focus::describe(id, &mut semantics),
            None => {
                semantics.disabled = focus::disabled_at(self.node);
                semantics.orientation = self.orientation.as_ref().and_then(|axis| axis());
                semantics = self.help.said_on(semantics);
            }
        }
        semantics.position = semantics.position.or_else(|| self.position.as_ref()?());
        semantics.sort = semantics
            .sort
            .or_else(|| self.sort.as_ref().and_then(|read| read()));
        semantics.value = semantics
            .value
            .or_else(|| self.value.as_ref().and_then(|read| read()));
        semantics.current = self.is_current();
        if let Some(link) = &self.link {
            let destination = link();
            semantics.disabled |= destination.is_none();
            semantics.role = renderer_core::Role::Link(renderer_core::Link { destination });
        }
        crate::element::painted_box(
            self.node,
            semantics,
            painted.unpainted_frame(self.rect.get()),
            self.press.answers_long_press(),
            self.drag.is_set() || self.drag_source.is_some(),
            raised,
        )
    }

    fn is_current(&self) -> bool {
        self.current.as_ref().is_some_and(|current| current())
    }

    /// Whether the box is currently refusing input: the application asked, or it is a link with nowhere to go right now.
    fn is_disabled(&self) -> bool {
        self.disabled_source.as_ref().is_some_and(|f| f())
            || self.link.as_ref().is_some_and(|link| link().is_none())
    }

    fn stroke_matrix(&mut self, event: &Event) -> Option<Transform> {
        if self.transform.is_none() && self.presence.is_none() {
            return None;
        }
        let current = painting(self.node, || {
            placed(
                self.node,
                self.transform.as_deref(),
                self.presence,
                self.anchored.as_deref(),
                self.rect.get(),
                Reading::Now,
            )
            .0
        });
        match event {
            Event::PointerPressed { .. } => {
                self.stroke_frame = Some(current);
                current
            }
            Event::PointerMoved { .. } => self.stroke_frame.unwrap_or(current),
            Event::PointerReleased { .. } => self.stroke_frame.take().unwrap_or(current),
            Event::FocusChanged { is_focused: false } => {
                self.stroke_frame = None;
                current
            }
            _ => current,
        }
    }

    fn receives_input(&self) -> bool {
        !self.inert.as_ref().is_some_and(|inert| inert())
            && !self
                .loading
                .as_ref()
                .is_some_and(crate::loading::Loading::is_active)
            && (self.when_faded == WhenFaded::Reachable
                || self.opacity.as_ref().is_none_or(|opacity| opacity() > 0.0))
    }

    fn pointer_reach(&self) -> PointerReach {
        let is_taken = || {
            self.input == InputMode::Opaque
                || self.holds_stroke
                || input_region::is_operated(self.node)
        };
        match self.input {
            _ if !self.receives_input() => PointerReach::Closed,
            InputMode::Transparent => PointerReach::Passed,
            _ if is_taken() => PointerReach::Taken,
            _ => PointerReach::Inherited,
        }
    }

    /// What says whether the box is drawn enough to take input, or `None` when its opacity never takes it out.
    fn shown_gate(&self) -> Option<Rc<dyn Fn() -> bool>> {
        let opacity = self
            .opacity
            .clone()
            .filter(|_| self.when_faded == WhenFaded::Unreachable)?;
        Some(Rc::new(move || opacity() > 0.0))
    }

    fn swallows(&self, rect: Rect, x: f64, y: f64) -> bool {
        self.input == InputMode::Opaque
            && rect.contains(x as f32, y as f32)
            && !input_region::pierced(self.node, x as f32, y as f32)
    }

    /// The paint of the state that wins now, or the box's own at rest; a focus ring is worn over it and keeps its corner.
    fn paint(&self) -> &dyn Fn(Rect) -> RectStyle {
        PAINT_STATES
            .iter()
            .find_map(|&state| self.state_style(state))
            .unwrap_or(&*self.style)
    }

    /// The paint `state` swaps in, or `None` when the box has no style for it or is not in it.
    ///
    /// **The engagement test runs only once a style exists.** Each test reads a signal, and reading one subscribes this `view()` to it, so testing a state the box has no paint for would make a plain box re-render on every pointer move. That is why the states are a list of thunks rather than a table of booleans: a table would have to evaluate all four to build itself.
    fn state_style(&self, state: PaintState) -> Option<&dyn Fn(Rect) -> RectStyle> {
        let (style, is_engaged): (_, fn(&Self) -> bool) = match state {
            PaintState::Disabled => (&self.state.disabled, Self::is_disabled),
            PaintState::Active => (&self.state.active, |box_| {
                box_.state.is_active.get()
                    && !crate::press::long_pressed(box_.state.pressed_by.get())
                    && !crate::press::text_took_stroke()
            }),
            PaintState::Hover => (&self.state.hover, |box_| box_.state.is_hovered.get()),
        };
        style.as_deref().filter(|_| is_engaged(self))
    }

    /// A move: the hover state, the cursor, and whatever gesture is already running.
    ///
    /// Broadcast to all children for their hover, and feeding our own scroll-vs-tap tracking. Hover is mouse-only: touch has no "pointer left", so a tap would leave the box stuck in its hover style.
    fn on_pointer_moved(
        &mut self,
        event: &Event,
        rect: Rect,
        hit: Rect,
        x: f64,
        y: f64,
        source: &PointerSource,
    ) -> EventResult {
        self.press.track_move(event);
        if let Some(away) = &mut self.away {
            away.moved((x as f32, y as f32));
        }
        let sourced = self
            .drag_source
            .as_mut()
            .is_some_and(|source| source.moved(event));
        if sourced {
            self.press.cancel();
        }
        let was_dragging = self.drag.has_started();
        let dragged = self.drag.moved(event, rect) == EventResult::Handled || sourced;
        // A stroke past its drag threshold has committed to being a drag, so it is no longer a tap, on this box or on anything it holds, which the drag may carry along under the pointer. Only for a box that set one: without a threshold both have always fired, and a slider taking a press keeps that.
        if self.drag.has_threshold() && self.drag.has_started() && !was_dragging {
            self.cancel_presses_within();
        }
        let child = self.dispatch_children(event);
        // A move is broadcast for gestures already running, but only the topmost box under the pointer is hovered.
        let inside = hit.contains(x as f32, y as f32) && !crate::pointer::pointer_occluded();
        // Pressed clears once the pointer drags off the box, so it never sticks.
        if !inside {
            self.set_active(false);
        }
        if matches!(source, PointerSource::Mouse) {
            self.point_link(inside);
        }
        if inside && let Some(cb) = &self.pointer.moved {
            cb.run(x as f32 - rect.x, y as f32 - rect.y);
        }
        if self.tracks_hover()
            && matches!(source, PointerSource::Mouse)
            && inside != self.state.is_hovered.get()
        {
            self.state.is_hovered.set(inside);
            if let Some(claim) = &self.pointer.cursor {
                claim.hover(cursor::depth(), inside);
            }
            if let Some(cb) = &self.pointer.hover {
                cb.run(inside);
            }
            return EventResult::Handled;
        }
        if dragged { EventResult::Handled } else { child }
    }

    /// A press: who claims the stroke, who takes the tap, and who takes focus.
    fn on_pointer_pressed(
        &mut self,
        event: &Event,
        rect: Rect,
        hit: Rect,
        x: f64,
        y: f64,
        button: &PointerButton,
    ) -> EventResult {
        // Pressed state and focus are primary-only. Other buttons route to the press or drag gesture of a box that asked for them, and fall through untouched otherwise.
        let primary = *button == PointerButton::Primary;
        if !primary
            && !self.press.accepts(button)
            && !self.drag.arms(button)
            && !self.answers_away(button)
        {
            let below = self.dispatch_children(event);
            if self.swallows(hit, x, y) {
                crate::drag::claim();
                return EventResult::Handled;
            }
            return below;
        }
        // A child takes the tap; the innermost drag takes the stroke. Standing this drag down because a child took the press made a strip draggable only where nothing pressable sat in it; arming it regardless moved the band and reordered the tab on one press. So the children are asked who claimed the stroke.
        let ((below, claimed), held_below) = crate::press::long_press_claimed(|| {
            crate::drag::claimed(|| self.dispatch_children(event))
        });
        let swallows = self.swallows(hit, x, y);
        // Said after the children have had the press and before this returns, so it reaches whatever contains this box.
        if swallows || (self.holds_stroke && hit.contains(x as f32, y as f32)) {
            crate::drag::claim();
        }
        // Whoever a child's tap belongs to, a long press is the innermost box's that answers one, unless a child took the whole stroke, as a drag or a box that swallows it does.
        let holds = !claimed && !held_below;
        if below == EventResult::Handled {
            self.press.cancel();
            if holds {
                self.press.hold(event, hit);
            }
            if self.drag.is_set() && !claimed {
                self.drag.press(event, rect, hit);
            }
            if !claimed && let Some(source) = &mut self.drag_source {
                source.press(event, hit);
            }
            return EventResult::Handled;
        }
        if self.focusable.id.is_some_and(focus::acts_on_another) {
            crate::text_selection::keep();
        }
        if primary && !crate::press::text_took_stroke() && hit.contains(x as f32, y as f32) {
            self.set_active(true);
        }
        let focused = match self.focusable.id {
            Some(id)
                if primary && !self.focusable.presented && hit.contains(x as f32, y as f32) =>
            {
                focus::request_from_pointer(id);
                true
            }
            _ => false,
        };
        let tapped =
            self.press.is_set() && self.press.arm(event, rect, hit) == EventResult::Handled;
        if holds {
            self.press.hold(event, hit);
        }
        if tapped
            && self.link.is_some()
            && let Event::PointerPressed {
                source: PointerSource::Touch { .. },
                ..
            } = event
        {
            link_ahead::touched(LinkId::of_box(self.node));
        }
        if tapped {
            let on_down = self
                .focusable
                .id
                .is_some_and(focus::is_pressed_as_it_goes_down);
            self.press
                .complete_at_once(event, on_down, self.drag.arms(button), || {
                    input_region::visible_rect(self.node)
                });
        }
        let dragged = !claimed
            && self.drag.is_set()
            && self.drag.press(event, rect, hit) == EventResult::Handled;
        let sourced = !claimed
            && self
                .drag_source
                .as_mut()
                .is_some_and(|source| source.press(event, hit));
        let away = !claimed
            && hit.contains(x as f32, y as f32)
            && self.away.as_mut().is_some_and(|away| away.pressed(event));
        if away {
            crate::drag::claim();
        }
        if tapped || dragged || sourced || focused || swallows || away {
            EventResult::Handled
        } else {
            EventResult::Ignored
        }
    }

    /// A release: the end of the tap, of the drag, or of neither.
    fn on_pointer_released(
        &mut self,
        event: &Event,
        rect: Rect,
        hit: Rect,
        button: &PointerButton,
    ) -> EventResult {
        let primary = *button == PointerButton::Primary;
        if !primary
            && !self.press.accepts(button)
            && !self.drag.arms(button)
            && !self.answers_away(button)
        {
            return self.dispatch_children(event);
        }
        if primary {
            self.set_active(false);
            if let Some(source) = &mut self.drag_source {
                source.disarm();
            }
        }
        // The long press already answered this finger, so lifting it taps nothing it held; reporting it handled cancels the taps of the boxes around too.
        if self.press.ends_long_press(event) {
            self.drag.end(None);
            self.cancel_presses_within();
            return EventResult::Handled;
        }
        if self.dispatch_children(event) == EventResult::Handled {
            self.press.cancel();
            self.cancel_away();
            self.drag.end(None);
            return EventResult::Handled;
        }
        // The release carries the position the gesture actually finished at; a drag can end past the last move the compositor delivered.
        let released_at = match event {
            Event::PointerReleased { x, y, .. } => Some((*x as f32 - rect.x, *y as f32 - rect.y)),
            _ => None,
        };
        let dragged = self.drag.arms(button) && self.drag.end(released_at);
        let tapped =
            self.press.is_set() && self.press.release(event, rect, hit) == EventResult::Handled;
        let away = self.away.is_some() && self.let_go_away(event, hit, button);
        if tapped || dragged || away {
            EventResult::Handled
        } else {
            EventResult::Ignored
        }
    }

    fn answers_away(&self, button: &PointerButton) -> bool {
        self.away.as_ref().is_some_and(|away| away.arms(button))
    }

    fn cancel_away(&mut self) {
        if let Some(away) = &mut self.away {
            away.cancel();
        }
    }

    /// Ends a press on the box away from what it holds, which was let go away only where the box itself is what a press would find.
    fn let_go_away(&mut self, event: &Event, hit: Rect, button: &PointerButton) -> bool {
        let on_box = event.point().is_some_and(|(x, y)| {
            let at = (x as f32, y as f32);
            hit.contains(at.0, at.1)
                && !crate::pointer::pointer_occluded()
                && !input_region::claimed_inside(self.node, at)
        });
        self.away
            .as_mut()
            .is_some_and(|away| away.released(button, on_box))
    }

    /// Whether the box wants nothing from an event and can route it straight to its children, exactly as a plain container would.
    fn is_passive(&self) -> bool {
        !self.press.is_set()
            && !self.drag.is_set()
            && self.drag_source.is_none()
            && self.drop_zone.is_none()
            && self.away.is_none()
            && !self.state.repaints_on_pointer()
            && !self.pointer.is_set()
            && self.on_key.is_none()
            && self.focusable.id.is_none()
            // Both act on a press the box has no handler for.
            && !self.holds_stroke
            && self.input != InputMode::Opaque
    }

    fn dispatch_children(&mut self, event: &Event) -> EventResult {
        cursor::nested(|| match &self.dyn_host {
            Some(host) => host.dispatch(event),
            None => dispatch_container_event(&mut self.children, event),
        })
    }

    /// Sets the box's opacity, from `0.0` to `1.0`, read each time it is drawn; it applies to the box and everything inside it. At `0.0` the box and everything in it take no pointer, are passed by Tab and are told to no reader, unless it is [`reachable_when_faded`](Self::reachable_when_faded).
    pub fn opacity(mut self, opacity: impl Fn() -> f32 + 'static) -> Self {
        self.opacity = Some(Rc::new(opacity));
        self.publish_gate();
        self
    }

    /// Keeps the box and everything in it hit by the pointer, reached by Tab and told to a reader while its opacity is `0.0`: a control drawn only while the box around it is [`track_revealed`](Self::track_revealed), such as a copy button over a code block, which the keyboard and a reader still have to find.
    pub fn reachable_when_faded(mut self) -> Self {
        self.when_faded = WhenFaded::Reachable;
        self.publish_gate();
        self
    }

    /// Composites the box and everything inside it onto what is beneath through `blend`, as CSS `mix-blend-mode` does, for a texture overlay that multiplies or screens a wallpaper rather than covering it.
    pub fn blend(mut self, blend: impl Fn() -> BlendMode + 'static) -> Self {
        self.blend = Some(Box::new(blend));
        self
    }

    /// Draws the box over a copy of what is beneath its own rect in the same surface, blurred `radius` px across, whatever the box itself paints: a frosted panel over a picture the same window draws. A radius, as a shadow's blur is, so CSS `backdrop-filter: blur(10px)`, which names the deviation, is a radius of 20. What lies beneath the surface itself is the compositor's to blur, not this.
    pub fn backdrop_blur(mut self, radius: impl Fn() -> f32 + 'static) -> Self {
        self.backdrop_blur = Some(Box::new(radius));
        self
    }

    /// Draws the box as a placeholder standing where content is still coming while `loading` reads true: filled with the theme's [`loading_fill`](theme_core::ThemeTokens::loading_fill), moving as its [`loading_motion`](theme_core::ThemeTokens::loading_motion) says at its [`loading_period`](theme_core::ThemeTokens::loading_period), and held still while the person asked for less motion. The fill replaces the box's own in every state and a caller's amendment's, which still shape its corners and frame; a placeholder takes no color of its own.
    ///
    /// What the box holds stays laid out, so the placeholder takes the size its content gives it, but is not drawn, takes no pointer and is passed by Tab, and the box and everything in it are told to no reader: what is loading says so once, as the region it is in, rather than each empty box saying it. Read again as `loading` changes, so the box shows its own paint and what it holds, and is heard, once its content is here.
    pub fn skeleton(self, loading: impl Fn() -> bool + 'static) -> Self {
        let loading = crate::loading::Loading::new(loading);
        let active = loading.active();
        crate::annotation::withdrawn_while(self.node, move || active());
        self.painted_loading(loading)
    }

    /// The paint of [`skeleton`](Self::skeleton) alone, for a placeholder that stays heard because it carries the name of what it stands for, as an image's stand-in carries its words.
    pub(crate) fn painted_loading(mut self, loading: crate::loading::Loading) -> Self {
        self.loading = Some(loading);
        self.publish_gate();
        self
    }

    /// Sets the transform applied to the box and everything inside it, computed from the box's rect and read each time it is placed; `None` leaves it untransformed.
    pub fn transform(mut self, transform: impl Fn(Rect) -> Option<Transform> + 'static) -> Self {
        self.transform = Some(Rc::new(transform));
        self.place_matrix();
        self
    }

    /// How the box arrives and leaves: as the view shows and takes out the `if`, `match` or `for` branch it is built in, and as a `shown:` it declares with [`styled_by`](Self::styled_by) shows and hides it, before or after this. It plays `transition` in as it is shown; taken out or hidden, it stays drawn, taking no pointer, passed by Tab and told to no reader, until it has played `transition` back out. Shown again before that, it turns back from where it had got to. Drawn and hit-tested outside the box's own transform. A box built with the view itself starts settled, and one built outside any such branch that declares no `shown:` never leaves this way.
    pub fn presence(mut self, transition: Transition) -> Self {
        let departure = Departure::current();
        let mount = Mount::new(
            transition,
            departure
                .as_ref()
                .is_some_and(|departure| departure.enters(&transition)),
        );
        if let Some(departure) = departure {
            departure.declare(mount);
        }
        if mount.collapses() {
            let node = self.node;
            effect(move || crate::context::set_height_share(node, mount.height_share()));
        }
        if let Some(shown) = &self.shown {
            shown.play(mount);
        }
        if let Some(arrived) = self.arrived.take() {
            mount.tell_arrival(arrived);
        }
        self.presence = Some(mount);
        self.place_matrix();
        self
    }

    /// [`presence`](Self::presence) for a transition the caller may not have supplied: `None` declares none, so the box arrives and leaves with what holds it.
    pub fn maybe_presence(self, transition: Option<Transition>) -> Self {
        match transition {
            Some(transition) => self.presence(transition),
            None => self,
        }
    }

    /// Runs `arrived` each time the box has finished arriving through its [`presence`](Self::presence), declared before or after this: once its entrance has played, or as it is built where nothing plays, as under reduced motion or for a box drawn with the view itself. A box that leaves before it gets there has not arrived, and one shown again arrives again. A box that declares no presence never runs it.
    #[track_caller]
    pub fn on_arrived(mut self, arrived: impl Into<KeptHandler>) -> Self {
        let arrived = arrived.into();
        match self.presence {
            Some(mount) => mount.tell_arrival(arrived),
            None => self.arrived = Some(arrived),
        }
        self
    }

    /// [`on_arrived`](Self::on_arrived) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_arrived(self, arrived: Option<Handler>) -> Self {
        match arrived {
            Some(arrived) => self.on_arrived(arrived),
            None => self,
        }
    }

    fn place_matrix(&mut self) {
        let (node, rect, transform, presence, anchored) = (
            self.node,
            self.rect,
            self.transform.clone(),
            self.presence,
            self.anchored.clone(),
        );
        let moves = presence.is_some_and(|mount| mount.moves());
        if transform.is_none() && !moves {
            self.placement = None;
            return;
        }
        let mut placement = InputHandle::new();
        placement.place(
            self.node,
            Placement::Transform(Rc::new(move || {
                placed(
                    node,
                    transform.as_deref(),
                    presence,
                    anchored.as_deref(),
                    rect.peek(),
                    Reading::Now,
                )
                .0
            })),
        );
        self.placement = Some(placement);
    }

    /// Sets the box beside what `anchored` reads, an [`Anchored`](crate::Anchored): laid out at the top-left of the overlay it is drawn in, as large as what it holds up to the room it has beside its target or the max size it declares, whichever is smaller, and moved beside it as it is drawn, on the other side where the asked-for one is too small for it, or on another axis the placement names ([`Anchored::or`](crate::Anchored::or)). [`track_side`](Self::track_side) tells which side that is. Re-read as the box is laid out and drawn, so it follows its target, the surface and the theme. A stroke that starts on it is its own, not one away from it.
    ///
    /// Placed by a transform rather than by layout, so it is drawn on the right side in the frame it is first laid out in: which side that is depends on how large it turns out to be, and a layout placed from that would be a frame late.
    ///
    /// Refused on a box with `contents`, which its holder lays out and no target can set beside.
    pub fn anchored(
        mut self,
        anchored: impl Fn() -> crate::Anchored + 'static,
    ) -> Result<Self, LayoutError> {
        let anchored: Rc<AnchoredFn> = Rc::new(anchored);
        self.anchored = Some(Rc::clone(&anchored));
        let sized = Rc::clone(&anchored);
        let node = self.node;
        place_item(node, move |style| {
            let style = style.absolute().inset_top(0.0).inset_start(0.0);
            match sized().anchoring(node) {
                Some(anchoring) => style.max_size_within(anchoring.rooms()),
                None => style,
            }
        })?;
        Ok(self
            .transform(move |laid| {
                let spot = anchored()
                    .anchoring(node)?
                    .place(geometry_core::Size::new(laid.width, laid.height));
                Some(Transform::translate(spot.x - laid.x, spot.y - laid.y))
            })
            .holds_stroke())
    }

    /// Writes into `side` which side of its target the box is on, as [`anchored`](Self::anchored) set it: the side asked for, or the one it flipped or turned to for want of room, so the box can draw an arrow at the edge facing its target, or round the corners away from it. `None` while its target is not laid out. Written only as it changes, following the target, the surface and the box's own size.
    ///
    /// Refused on a box that is not `anchored` yet, which is on no side of anything.
    pub fn track_side(self, side: RwSignal<Option<crate::Side>>) -> Result<Self, LayoutError> {
        let Some(anchored) = self.anchored.clone() else {
            return Err(LayoutError::Engine(
                "`track_side` says which side of its target a box is on: set the box beside one with `anchored` first".into(),
            ));
        };
        let (node, laid) = (self.node, self.rect);
        mirror(side, move || {
            let laid = laid.get();
            let anchoring = anchored().anchoring(node)?;
            Some(anchoring.taken(geometry_core::Size::new(laid.width, laid.height)))
        });
        Ok(self)
    }

    /// Paint the box with `f` while the mouse hovers it (a declarative style swap, like `Button`). Hover is mouse-only; touch never sets it, so a tap leaves no stuck hover state.
    pub fn hover_style(mut self, f: impl Fn(Rect) -> RectStyle + 'static) -> Self {
        self.state.hover = Some(Box::new(f));
        self.mark_interactive(Answering::Watches);
        self
    }

    /// Paint the box with `f` while a primary pointer is held down inside it — the pressed / CSS `:active` state, which takes precedence over `hover_style`. Unlike hover it tracks touch as well as mouse, and it clears on release, on leaving the box, or once the press drags off, so it never sticks.
    pub fn active_style(mut self, f: impl Fn(Rect) -> RectStyle + 'static) -> Self {
        self.state.active = Some(Box::new(f));
        self.mark_interactive(Answering::Watches);
        self
    }

    /// Marks the box unusable while `f` reads true: it stops taking the pointer, stops tracking hover and the pressed state, stops showing its [`cursor`](Self::cursor), lets go of the keyboard if a control in it holds it, and paints its [`disabled_style`](Self::disabled_style) ahead of every other state.
    ///
    /// Closed here rather than left to each widget because the web never asks anyone to write it: `disabled` is platform semantics that a selector and the hit-tester read for free, and a catalog that made every component re-implement it would get a different subset right in each one. The failure it prevents is small and immediate — a control the application has already disabled still lighting up under the pointer and still showing a hand cursor, which says "press me" about something that will do nothing.
    ///
    /// Said more than once, as by a control whose [`command`](Self::command) cannot run now, it is unusable while any of them reads true.
    pub fn disabled(mut self, f: impl Fn() -> bool + 'static) -> Self {
        let f: Rc<dyn Fn() -> bool> = match self.disabled_source.take() {
            Some(before) => Rc::new(move || before() || f()),
            None => Rc::new(f),
        };
        self.disabled_source = Some(Rc::clone(&f));
        if let Some(before) = self.focusable.scope.take() {
            focus::unregister_scope(before);
        }
        // The same mechanism a hidden overlay uses, so a disabled wrapper reads as a `fieldset` to the keyboard too rather than shielding the mouse and leaving Tab a way in.
        self.focusable.scope = Some(focus::register_scope_because(
            self.node,
            move || !f(),
            focus::Walked::InPlace,
            focus::ScopeReason::Disabled,
        ));
        self
    }

    /// The paint for the disabled state, which wins over the pressed and hover ones.
    pub fn disabled_style(mut self, f: impl Fn(Rect) -> RectStyle + 'static) -> Self {
        self.state.disabled = Some(Box::new(f));
        self
    }

    /// The focus ring: drawn over whichever state won, while the box holds focus *and* should show it.
    ///
    /// Composed rather than swapped, unlike the other three, and the difference is the point. Hover, pressed and disabled are answers to "what is this box doing", so one of them replaces the rest. A ring answers a different question — where the keyboard is going — and a hovered box that lost its ring would hide that answer at the exact moment the user reached for the mouse. Which is why CSS gives focus its own property (`outline`) rather than another background.
    ///
    /// Only the properties the ring names are applied; `radius` always comes from the box, since a ring sits on a shape it does not get to reshape. Shown on [`focus::is_focus_visible`](crate::focus), so a tap takes focus without drawing one. Declares this box a control, and is the way to build one.
    ///
    /// One call because the three halves are one fact, and each alone is a control that does not work: a box that takes a tap but never a key, a ring on something Tab cannot reach, a thing announced to a screen reader that cannot say what it is. Splitting them across three optional builders is how nine catalog components shipped answering the mouse and nothing else — every one of them compiled, and looked right.
    ///
    /// It joins the tab order at this node, answers Enter and Space the way it answers a tap, draws the theme's focus ring while the keyboard is what reached it (see [`focus::is_focus_visible`](crate::focus::is_focus_visible)), and reports `role` outwards. A caller that wants a ring of its own still says so with [`focus_style`](Self::focus_style); this only supplies one when nothing else has.
    ///
    /// The keys are offered to the box's own [`on_key`](Self::on_key) first, and press it only when that leaves them: a dropdown trigger takes Enter to confirm its highlighted row, and is pressed by it while its list is shut. Only the ones it keeps press it — those of its role, or of [`consumes_keys`](Self::consumes_keys) — so a slider is not pressed by Space, and a link only by Enter. Assistive technology activating it runs the same press, through [`focus::perform`].
    ///
    /// Deliberately not implied by [`on_press`](Self::on_press): a scrim, a click-away backdrop and a drag surface all take presses and none of them is a place the keyboard should stop.
    ///
    /// A box with a destination stays a link whatever role it is declared after [`to`](Self::to).
    pub fn stop(mut self, role: focus::Role) -> Self {
        let role = self.announced(role);
        crate::text_selection::given_role(self.node, &role);
        self.role = Some(role.clone());
        let id = *self.focusable.id.get_or_insert_with(focus::next_id);
        focus::register_with_role(id, focus::FocusKind::Widget, self.node, role);
        self.registered(id);
        focus::set_activation(id, self.press.activation());
        self.focusable.activates = true;
        self.ring_by_default();
        self.mark_interactive(Answering::Operated);
        self
    }

    /// Makes the box a link to what `destination` reads: a typed route, a [`Location`](platform_core::Location), a [`page_anchor`](platform_core::page_anchor) or an [`external`](platform_core::external) URI — or an `Option` of one, which lets a route or an external URI built from a runtime value fall through to "nowhere yet". Re-read whenever what it read changes.
    ///
    /// A link is a control: it joins the tab order with the `link` role, follows its destination on a tap and on Enter (not Space, which scrolls the page a link sits on), and is announced with where it goes. Ctrl, Cmd or Shift on the press, or a press by the middle button, ask for a view beside this one, which only a browser has. An [`on_press`](Self::on_press) on the same box runs once on every activation, before the link is followed to where it pointed as it was activated, so a handler that moves the destination sends this activation nowhere new.
    ///
    /// A destination that reads `None` right now still makes the box a link — it just makes it a disabled one: no `href`, not followed by a tap, Enter or assistive activation, and nothing for a screen reader or a terminal to point at. It becomes live again as soon as what it reads becomes `Some`. An external URI whose scheme the surface's [`UriSchemes`](platform_core::UriSchemes) refuse reads as `None` (see [`set_surface_uri_schemes`](crate::set_surface_uri_schemes)).
    ///
    /// A tap pressed and released on the box and Enter that reached the app through a document ([`Delivery::Document`](platform_core::Delivery::Document)) are its `<a>`'s, as is a reader's activation there, which the document reports back ([`activate_box`](crate::activate_box)) and is activated then, never twice; a tap in the target grown past the box ([`MIN_TARGET`](crate::MIN_TARGET)), which the element never sees, an activation by the owner that [presents](Self::presented) the box, and every input delivered to the app alone are activated here.
    ///
    /// The link wins over a role the box was declared, and on a box [presented](Self::presented) by an owner it stays that owner's item: no Tab stop of its own, reached with the owner's keys and followed when the owner activates it.
    pub fn to<D: IntoDestination>(mut self, destination: impl Fn() -> D + 'static) -> Self {
        let read: Rc<dyn Fn() -> Option<Destination>> =
            Rc::new(move || crate::link::admitted(destination().into_destination()));
        self.link_token = Some(crate::link::register_link(
            self.node,
            read.clone(),
            Rc::new(self.press.reported()),
            self.prefetch.clone(),
        ));
        self.link = Some(read.clone());
        self.press.set_follow(read);
        let link = renderer_core::Role::Link(renderer_core::Link::default());
        match self.focusable.id.filter(|_| self.focusable.presented) {
            Some(id) => {
                self.role = Some(link.clone());
                focus::announce_as(id, link);
                self.mark_interactive(Answering::Operated);
                self
            }
            None => self.stop(link),
        }
    }

    /// [`to`](Self::to) for a destination the caller may not have, decided when the box is built: `Some` makes the box a link as `to` does, over any role it was given, and `None` leaves it what it was, so a control that is a link only when handed a destination is written once. See [`IntoLinkTarget`].
    pub fn maybe_to(self, target: impl IntoLinkTarget) -> Self {
        match target.into_link_target() {
            Some(LinkTarget {
                destination,
                prefetch,
            }) => {
                let link = self.to(move || destination());
                match prefetch {
                    Some(prefetch) => link.prefetch(move || prefetch()),
                    None => link,
                }
            }
            None => self,
        }
    }

    /// Whether the page the box [links](Self::to) to is prepared as a person comes to it: once the mouse has rested on the link a moment, as it takes the keyboard, and as a finger presses it, what the page will read is asked for, and nothing is opened. What that is, the route stack that [follows the address](platform_core::HistoryFollower::prepare) says, and nothing where it says nothing. A link does unless this reads false, for one whose page costs more than the head start is worth.
    pub fn prefetch(mut self, prefetch: impl Fn() -> bool + 'static) -> Self {
        let prefetch: Prefetches = Rc::new(prefetch);
        if self.link.is_some() {
            crate::link::set_prefetch(self.node, prefetch.clone());
        }
        self.prefetch = Some(prefetch);
        self
    }

    /// `role` as the box is announced: a link's role once the box has a destination, whatever else it is declared.
    fn announced(&self, role: focus::Role) -> focus::Role {
        match self.link {
            Some(_) => renderer_core::Role::Link(renderer_core::Link::default()),
            None => role,
        }
    }

    /// Marks the box as the current one of its set while `current` reads true: for a link, the page being shown or the place on the page the reader is at, as its destination says, and nothing while its destination reads `None`; for any other box, plainly the current one of its set, as the chosen one of buttons that each open the same menu. Re-read whenever what it read changes, so a link can follow [`use_page_anchor_at`](crate::use_page_anchor_at) or the location.
    pub fn current(mut self, current: impl Fn() -> bool + 'static) -> Self {
        self.current = Some(Rc::new(current));
        self
    }

    /// What this box *is*, beyond a box: a region of the screen, a list, an article.
    ///
    /// Description only — it does not join the tab order, because a region is not a place the keyboard stops. [`stop`](Self::stop) is the one that declares a role *and* makes it focusable.
    pub fn role(mut self, role: renderer_core::Role) -> Self {
        crate::text_selection::given_role(self.node, &role);
        self.role = Some(role);
        self
    }

    /// [`role`](Self::role) for a role worked out when the box is built: `None` leaves the box with no role. It only describes, whatever the role; [`stop`](Self::stop) is what makes a box a Tab stop. See [`IntoRole`].
    pub fn maybe_described_role(self, role: impl IntoRole) -> Self {
        match role.into_role() {
            Some(role) => self.role(role),
            None => self,
        }
    }

    /// The role given by [`role`](Self::role), [`stop`](Self::stop) or [`presented`](Self::presented); `None` while the box has none and its role is still derived from what it answers.
    pub fn declared_role(&self) -> Option<&renderer_core::Role> {
        self.role.as_ref()
    }

    /// Announces the box as a control of `role` that something else drives: the rows of a tree, walked with the arrows while the tree holds focus, or the clear button of a text input, a part of it. It is no Tab stop, and a tap on it leaves focus where it is, but it carries [`toggled`](Self::toggled), [`expanded`](Self::expanded), [`checked`](Self::checked) and [`positioned`](Self::positioned) like any control.
    ///
    /// `reach` says what drives it (see [`focus::register_presented`]): a closure, the owner's way to it, which moves the owner's cursor onto this box and is what a reader moving to the box runs; or [`ReachedBy::Control`](focus::ReachedBy::Control), for a part of the control it is built inside. A reader activating the box runs its press, and focus stays where it is.
    ///
    /// A box with a destination is presented as a link, whichever of this and [`to`](Self::to) comes first: reached through its owner, announced as a link, and followed as one when it is activated.
    ///
    /// It never shows focus, but it wears the theme's focus ring, or the one [`focus_style`](Self::focus_style) names, while its owner's cursor shows on it ([`focus::show_cursor_on`]), so the keyboard's place is drawn in the control's own shape.
    pub fn presented(mut self, role: focus::Role, reach: impl Into<focus::ReachedBy>) -> Self {
        let role = self.announced(role);
        crate::text_selection::given_role(self.node, &role);
        self.role = Some(role.clone());
        let id = *self.focusable.id.get_or_insert_with(focus::next_id);
        focus::register_presented(id, self.node, role, reach);
        self.registered(id);
        focus::set_activation(id, self.press.activation());
        self.focusable.presented = true;
        self.ring_by_default();
        self
    }

    /// Makes this control the item `member` of `group`, which claimed it ([`RovingGroup::claim`](crate::RovingGroup::claim)): a Tab stop only while it is the group's, and walked to and from with the arrows of the group's axis, Home and End, which it keeps on top of the keys it declares. The keys reach its own [`on_key`](Self::on_key) first.
    ///
    /// Takes effect once the box is a control, written before or after [`stop`](Self::stop). A box built again for the same member, as a tooltip may build what it wraps, is that member's control once it writes its focus id where the member reads it.
    pub fn roving<T: Clone + 'static>(
        mut self,
        group: &crate::RovingGroup<T>,
        member: crate::MemberId,
    ) -> Self {
        let group: Rc<dyn crate::roving::Roving> = Rc::new(*group);
        self.focusable.roving = Some((Rc::clone(&group), member));
        self.declare_kept();
        self.once_registered(move |id| group.rove(id, member))
    }

    /// [`roving`](Self::roving) for a control that may stand alone: the group and the member it is, or `None` for no group.
    pub fn maybe_roving<T: Clone + 'static>(
        self,
        item: Option<(crate::RovingGroup<T>, crate::MemberId)>,
    ) -> Self {
        match item {
            Some((group, member)) => self.roving(&group, member),
            None => self,
        }
    }

    /// The focus id this box holds focus by, once it is focusable: what the presented parts of a control give focus back to when they are tapped.
    pub fn focus_id(&self) -> Option<FocusId> {
        self.focusable.id
    }

    /// Makes this box lay the controls it holds edge to edge as one shape along `joined`'s axis, as its own layout runs them with no gap between: the corners of each one's principal surface square where it meets a neighbor, the frames there overlapping by the narrower one's width, and the one hovered, holding focus, under a cursor or turned on drawn over the rest. See [`Joined`](crate::Joined).
    pub fn joins(mut self, joined: crate::Joined) -> Self {
        let registration = crate::joined::register_group(self.node, joined);
        self.joined_registrations.push(registration);
        self
    }

    /// Marks this box as the **principal surface** of the control it is part of, the one a caller means when they point at the control and a `style` amendment names: what a box that [`joins`](Self::joins) the control squares and overlaps by. Written before or after the box is made a control alike.
    pub fn principal_surface(mut self) -> Self {
        let probe = Rc::new(crate::joined::SurfaceProbe::default());
        probe.set_id(self.focusable.id);
        probe.set_cursor(self.state.keyboard_cursor.clone());
        let (style, rect) = (Rc::clone(&self.style), self.rect);
        let frame = move || {
            style(rect.peek())
                .border
                .map_or([0.0; 4], |border| border.widths)
        };
        let raised = crate::joined::raised_by(self.node, self.state.is_hovered, Rc::clone(&probe));
        let registration = crate::joined::register_surface(self.node, frame, raised);
        self.joined_registrations.push(registration);
        self.surface_probe = Some(probe);
        self
    }

    /// Declares something about the control: at once when the box is registered as one, otherwise as soon as it is, so a declaration made before its role works as one made after.
    pub(crate) fn once_registered(mut self, declare: impl FnOnce(FocusId) + 'static) -> Self {
        match self.focusable.id {
            Some(id) => declare(id),
            None => self.focusable.pending.push(Box::new(declare)),
        }
        self
    }

    /// Runs what was declared about the control before it was registered as `id`.
    fn registered(&mut self, id: FocusId) {
        if let Some(probe) = &self.surface_probe {
            probe.set_id(Some(id));
        }
        if let Some(read) = self.sort.clone() {
            focus::set_sort(id, move || read());
        }
        if let Some(read) = self.help.described_by.clone() {
            focus::set_described_by(id, move || read());
        }
        for declare in std::mem::take(&mut self.focusable.pending) {
            declare(id);
        }
        self.declare_kept();
    }

    /// Tells the focus order which keys the control keeps in place of its role's: those it declared, and those of the roving group it is an item of on top of them. Nothing until the box is registered as a control, which declares them then.
    fn declare_kept(&self) {
        let Some(id) = self.focusable.id else {
            return;
        };
        let consumes = self.focusable.consumes.clone();
        let roving = self
            .focusable
            .roving
            .as_ref()
            .map(|(group, _)| Rc::clone(group));
        focus::declare_keys(
            id,
            Rc::new(move |role: &focus::Role| {
                let declared = consumes.as_ref().and_then(|keys| keys());
                match &roving {
                    Some(group) => {
                        Some(declared.unwrap_or_else(|| role.consumed_keys()) | group.keys())
                    }
                    None => declared,
                }
            }),
        );
    }

    /// Declares that this control carries an on/off state, and how to read it: checked on a checkbox, radio or switch, pressed on a button (a toggle button), selected on a tab and expanded on a disclosure, as [`Role::toggle_kind`](renderer_core::Role::toggle_kind) says.
    ///
    /// Takes effect once the box is a control, written before or after [`stop`](Self::stop), and only for the roles that have one; any other role ignores it. Without it a reader announces "checkbox" and stops — and a default of "unticked" would be worse, since it would be confidently wrong for half of them.
    pub fn toggled<S: Into<Toggled>>(self, state: impl Fn() -> S + 'static) -> Self {
        self.once_registered(move |id| focus::set_toggled(id, state))
    }

    /// [`toggled`](Self::toggled) for a state the caller may not have, decided when the box is built: `Some` is followed as `toggled` follows it, and `None` leaves the box with no on/off state at all, so a control that toggles only when handed a state is written once. See [`IntoToggled`].
    pub fn maybe_toggled(self, state: impl IntoToggled) -> Self {
        match state.into_toggled() {
            Some(state) => self.toggled(move || state.get()),
            None => self,
        }
    }

    /// [`expanded`](Self::expanded) for a state the caller may not have, as [`maybe_toggled`](Self::maybe_toggled) takes one: `None` is a leaf, with nothing to open.
    pub fn maybe_expanded(self, state: impl IntoToggled) -> Self {
        match state.into_toggled() {
            Some(state) => self.expanded(move || state.get()),
            None => self,
        }
    }

    /// [`checked`](Self::checked) for a state the caller may not have, as [`maybe_toggled`](Self::maybe_toggled) takes one: `None` is a control without a check.
    pub fn maybe_checked(self, state: impl IntoChecked) -> Self {
        match state.into_checked() {
            Some(state) => self.checked(move || state.get()),
            None => self,
        }
    }

    /// Declares the value this box carries, so a reader says where a slider stands, what a field holds or how far a bar has filled, and not only that it is one: a [`NumericValue`](platform_core::NumericValue) or a [`Value`]. The counterpart of [`toggled`](Self::toggled) for a box whose state is a value.
    ///
    /// Any box may carry one, not only a control: a progress bar the keyboard never stops at still says how far along it is. `read` answers `None` while there is nothing a reader could say, such as a reading [`NumericValue::new`](platform_core::NumericValue::new) refused.
    pub fn valued<V: Into<Value>>(mut self, read: impl Fn() -> Option<V> + 'static) -> Self {
        match self.focusable.id {
            Some(id) => focus::set_value(id, read),
            None => self.value = Some(Rc::new(move || read().map(Into::into))),
        }
        self
    }

    /// Declares what a reader says after this box's name, role and state, as help rather than identity, and how to read it: the hint under a field, the message saying why what it holds is wrong. `None` says nothing; `Some` is said as it reads, empty or not.
    ///
    /// Any box may say it, as [`valued`](Self::valued) says a value: a control through the focus order, as its own part ([`focus::DescriptionPart::Own`]) beside what a tooltip around it says, so declare it once the box is a control; a box that is none, such as a group of controls, on the box itself.
    pub fn described(mut self, read: impl Fn() -> Option<String> + 'static) -> Self {
        match self.focusable.id {
            Some(id) => focus::set_description(id, focus::DescriptionPart::Own, read),
            None => self.help.description = Some(Rc::new(read)),
        }
        self
    }

    /// Declares how to read whether what this box holds fails its checks: a field, or a group of controls whose choice does. Said by a control or any other box, as [`described`](Self::described) is. See [`focus::set_invalid`].
    pub fn invalid(mut self, read: impl Fn() -> bool + 'static) -> Self {
        match self.focusable.id {
            Some(id) => focus::set_invalid(id, read),
            None => self.help.invalid = Some(Rc::new(read)),
        }
        self
    }

    /// Declares how to read whether this control must be filled in before what it belongs to can be submitted. Only a control says it, as only a control is filled in: a box that is none, such as a group one of whose controls must be chosen, says so in its description. See [`focus::set_required`].
    pub fn required(self, read: impl Fn() -> bool + 'static) -> Self {
        self.once_registered(move |id| focus::set_required(id, read))
    }

    /// Declares how to read whether this field's value can be read, selected and copied but not changed. See [`focus::set_readonly`].
    pub fn readonly(self, read: impl Fn() -> bool + 'static) -> Self {
        self.once_registered(move |id| focus::set_readonly(id, read))
    }

    /// Declares how to read whether this control is at work on what it was last asked. See [`focus::set_busy`].
    pub fn busy(self, read: impl Fn() -> bool + 'static) -> Self {
        self.once_registered(move |id| focus::set_busy(id, read))
    }

    /// Declares how this value control moves one step up or down when a reader asks it to, reporting whether the value could move: the same code its arrow keys run, so the two cannot disagree on what a step is. See [`focus::set_stepping`].
    pub fn on_step(self, step: impl Fn(focus::Step) -> bool + 'static) -> Self {
        self.once_registered(move |id| focus::set_stepping(id, step))
    }

    /// Declares how this control takes a value a reader hands it whole, reporting whether it took it: the reading a slider is to stand at. See [`focus::set_assignment`].
    pub fn on_assign(self, assign: impl Fn(&Value) -> bool + 'static) -> Self {
        self.once_registered(move |id| focus::set_assignment(id, assign))
    }

    /// Declares the axis this box runs along, re-read as it changes, so a reader hears a splitter's direction or a separator's. Meaningful for [`Role::Splitter`](renderer_core::Role::Splitter), [`Role::Separator`](renderer_core::Role::Separator) and the other roles with an axis. A control keeps it in the focus order, so declare it once the box is a control; a box that is none keeps it itself.
    pub fn oriented(self, orientation: impl IntoReactive<Axis>) -> Self {
        let orientation = orientation.into_source().keep();
        self.runs_along(Rc::new(move || Some(orientation())))
    }

    /// [`oriented`](Self::oriented) where there may be no axis to say: `None` says none.
    pub fn maybe_oriented(self, orientation: impl IntoReactive<Option<Axis>>) -> Self {
        self.runs_along(orientation.into_source().keep())
    }

    fn runs_along(mut self, orientation: Rc<dyn Fn() -> Option<Axis>>) -> Self {
        match self.focusable.id {
            Some(id) => focus::set_orientation(id, orientation),
            None => self.orientation = Some(orientation),
        }
        self
    }

    /// Declares that this control has rows under it, and how to read whether it shows them: a branch of a tree. A leaf leaves it out, which is how a reader knows there is nothing to open.
    pub fn expanded(self, state: impl Fn() -> bool + 'static) -> Self {
        self.once_registered(move |id| focus::set_expanded(id, state))
    }

    /// Declares that this control carries a check apart from its own on/off state, and how to read whether it is ticked, unticked or partly ticked: a tree row that is selected and, at once, checked, as a row with a checkbox drawn in it is. A row without a check leaves it out, and a checkbox says its own with [`toggled`](Self::toggled). See [`focus::set_checked`].
    pub fn checked<S: Into<Toggled>>(self, state: impl Fn() -> S + 'static) -> Self {
        self.once_registered(move |id| focus::set_checked(id, state))
    }

    /// Declares what this control opens, so a reader names it before the control is pressed: a menu for a menu button or a submenu row, a list box for a select's combobox. Whether it is open now is [`expanded`](Self::expanded)'s to say. See [`focus::set_has_popup`].
    pub fn has_popup(self, popup: focus::HasPopup) -> Self {
        self.once_registered(move |id| focus::set_has_popup(id, popup))
    }

    /// Makes the control one that runs `command`, which some box binds ([`commands`](Self::commands)): a press runs it, unless [`on_press`](Self::on_press) says what a press does instead; the control is disabled while the command cannot run, or while nothing binds it where the control reaches, which a build with debug assertions logs; and a reader is told the keys that run it, in the form its platform takes (`aria-keyshortcuts`, an accessibility tree's keyboard shortcut) and under the convention in force. What it is called is the control's to say, as [`AnyCommand::label`](crate::AnyCommand::label) says it.
    ///
    /// The command acts on what held the keyboard before the control took it, and the keyboard goes back there after a press by a pointer: Copy on a toolbar acts on the field being typed into. [`use_command`](crate::use_command) says where it is looked up.
    pub fn command(mut self, command: impl Into<crate::AnyCommand>) -> Self {
        let command = command.into();
        let node = self.node;
        focus::mark_aside(node, focus::Aside::Bar);
        self.runs = Some(crate::commands::note_control(node, command.clone()));
        if !self.press.activates() {
            let command = command.clone();
            self = self.on_press(move |press| crate::run_command(&command, Some(node), press.by));
        }
        let keys = command.clone();
        let cannot_run = reactive_core::memo(move || {
            crate::use_command(&command, Some(node)).is_none_or(|found| !found.use_enabled())
        });
        self.disabled(move || cannot_run.get())
            .once_registered(move |id| {
                focus::set_keyboard_shortcut(id, move || keys.shown_keys()?.chord().cloned())
            })
    }

    /// Declares where this box sits in its hierarchy and among its siblings, for a reader that cannot count them: a row of a virtualized tree, whose neighbors may not be built, or the header row of a table whose rows are not all built. A target says only the numbers the box's role takes ([`Role::positioning`](renderer_core::Role::positioning)).
    pub fn positioned(mut self, position: focus::SetPosition) -> Self {
        match self.focusable.id {
            Some(id) => focus::set_position(id, position),
            None => self.position = Some(Rc::new(move || Some(position))),
        }
        self
    }

    /// [`positioned`](Self::positioned), re-read whenever what `read` reads changes: the header row of a table, whose count of rows is the table's, or a row that stays while others come and go before it. `None` says none of it.
    pub fn positioned_by<P: Into<Option<focus::SetPosition>>>(
        mut self,
        read: impl Fn() -> P + 'static,
    ) -> Self {
        let read = move || read().into();
        match self.focusable.id {
            Some(id) => effect(move || focus::set_position(id, read())),
            None => self.position = Some(Rc::new(read)),
        }
        self
    }

    /// Declares which way the rows of the grid or the table this column header heads are sorted by its column, re-read whenever what it reads changes: `None` while they are sorted by another column, or not at all. A header that is a control, one a grid's cursor rests on, says it as the rest of its state ([`focus::set_sort`]); one of a table a reader walks with its own commands is no control and says it all the same.
    pub fn sorted(mut self, read: impl Fn() -> Option<focus::SortDirection> + 'static) -> Self {
        let read: Rc<dyn Fn() -> Option<focus::SortDirection>> = Rc::new(read);
        if let Some(id) = self.focusable.id {
            let read = read.clone();
            focus::set_sort(id, move || read());
        }
        self.sort = Some(read);
        self
    }

    /// Declares that this control, a list box, a grid or a tree, lets more than one of its items be chosen at once, which each says with [`toggled`](Self::toggled). See [`focus::set_multiselectable`].
    pub fn multiselectable(self) -> Self {
        self.once_registered(focus::set_multiselectable)
    }

    /// Declares that this control keeps focus while a cursor walks the [`presented`](Self::presented) controls inside it, and how to read which one the cursor is on: the row of a tree, the item of a toolbar. A reader announces that one as the arrows reach it; `None` names none.
    pub fn active_descendant(self, read: impl Fn() -> Option<FocusId> + 'static) -> Self {
        self.once_registered(move |id| focus::set_active_descendant(id, read))
    }

    /// Declares the control whose content this one decides, and how to read which one it is now: the list a combobox opens, the menu a button drops. `None` names none. The cursor [`active_descendant`](Self::active_descendant) reads may then rest on a row of that list. See [`focus::set_controls`].
    pub fn controls(self, read: impl Fn() -> Option<FocusId> + 'static) -> Self {
        self.once_registered(move |id| focus::set_controls(id, read))
    }

    /// Declares the box whose words a reader hears after this box's own description, and how to read which box that is now: a note drawn beside a field's label. Any box may name one, as [`described`](Self::described) says: a control through the focus order (see [`focus::set_described_by`]), a box that is none, such as a group of controls, on the box itself.
    pub fn described_by(mut self, read: impl Fn() -> Option<NodeId> + 'static) -> Self {
        let read: Rc<dyn Fn() -> Option<NodeId>> = Rc::new(read);
        if let Some(id) = self.focusable.id {
            let read = Rc::clone(&read);
            focus::set_described_by(id, move || read());
        }
        self.help.described_by = Some(read);
        self
    }

    /// Draws the focus ring while the focusable inside this box that `inner` reads shows focus, for a box that frames a control without being one: a field's border around the line it types into. Read as the box is drawn, so the control may be built after the box names it; `None` frames none.
    ///
    /// The box joins no tab order and takes no keys; the control keeps both. The ring is the theme's unless [`focus_style`](Self::focus_style) names one, which makes this box focusable too.
    pub fn frames_focus_of(mut self, inner: impl Fn() -> Option<FocusId> + 'static) -> Self {
        self.frames_focus_of = Some(Box::new(inner));
        self.ring_by_default();
        self
    }

    /// Draws no focus ring of its own while `by_frame` reads true, for a control set in a frame that draws it with [`frames_focus_of`](Self::frames_focus_of): the choice a select shows inside its frame, a radio inside a card. It still takes focus and shows it through the frame, so there is one ring and not two. Read as the box is drawn.
    pub fn ringed_by_frame(mut self, by_frame: impl Fn() -> bool + 'static) -> Self {
        self.ringed_by_frame = Some(Box::new(by_frame));
        self
    }

    fn is_ringed_by_frame(&self) -> bool {
        self.ringed_by_frame
            .as_ref()
            .is_some_and(|by_frame| by_frame())
    }

    pub(crate) fn on_key_left(mut self, left: impl Fn(&Key) -> bool + 'static) -> Self {
        self.on_key_left = Some(Box::new(left));
        self
    }

    /// Passes a tap on this box that no control inside it handles to the control `target` reads, as a label passes one to the control it names: the control is activated, or focused when activating it does nothing, as a field is. Read on the tap, so the control may be built after the box; `None` passes nothing.
    pub fn presses(mut self, target: impl Fn() -> Option<FocusId> + 'static) -> Self {
        self.press.pass_on(KeptHandler::from(move |press: Press| {
            if let Some(id) = target()
                && !focus::perform_by(id, focus::AccessAction::Activate, press.by)
            {
                focus::focus_for_press(id);
            }
        }));
        self.mark_interactive(Answering::Operated);
        self
    }

    /// Passes a tap on this box that no control inside it handles to the control `target` reads by focusing it, opening nothing, as a caption takes the keyboard to the control it names: a select is focused and stays shut, a file input's button is focused and picks nothing. The control shows its ring, since the tap landed somewhere else. The box is no target of its own: it is found only where it is laid out, and takes no point from the grown area of a control beside it, a slider's thumb under a caption. Read on the tap, so the control may be built after the box; `None` passes nothing.
    pub fn focuses(mut self, target: impl Fn() -> Option<FocusId> + 'static) -> Self {
        self.press.pass_on(KeptHandler::from(move |_: Press| {
            if let Some(id) = target() {
                focus::focus_for_press(id);
            }
        }));
        self.mark_interactive(Answering::Watches);
        self
    }

    /// Draws `ring` round this box while it answers one, for the cursor a list or a tree moves over rows that do not hold focus themselves: the row the arrows reached. A control the cursor rests on draws it itself, as its own focus ring ([`focus::show_cursor_on`]).
    ///
    /// Drawn exactly as a focused control's ring is, so the keyboard's place never looks like two different things. While the box itself shows focus, its focus ring is drawn instead.
    pub fn keyboard_cursor(mut self, ring: impl Fn() -> Option<FocusRing> + 'static) -> Self {
        let ring: Rc<dyn Fn() -> Option<FocusRing>> = Rc::new(ring);
        if let Some(probe) = &self.surface_probe {
            probe.set_cursor(Some(Rc::clone(&ring)));
        }
        self.state.keyboard_cursor = Some(ring);
        self
    }

    /// Supplies the theme's ring, unless the caller already named one.
    fn ring_by_default(&mut self) {
        if self.state.focus.is_none() {
            self.state.focus = Some(FocusPaint::Theme);
        }
    }

    /// Sets the style of the ring drawn around the box while it holds keyboard focus, computed from its rect, and makes the box focusable.
    pub fn focus_style(mut self, f: impl Fn(Rect) -> RectStyle + 'static) -> Self {
        // Declaring a ring declares the box focusable, or it would join no tab order and nothing could satisfy the style.
        let id = *self.focusable.id.get_or_insert_with(focus::next_id);
        focus::register_at(id, focus::FocusKind::Widget, self.node);
        self.registered(id);
        self.state.focus = Some(FocusPaint::Drawn(Box::new(f)));
        self.mark_interactive(Answering::Operated);
        self
    }

    fn set_active(&self, active: bool) {
        if active {
            self.state.pressed_by.set(crate::pointer::pointing_now());
        }
        if self.state.active.is_some() && self.state.is_active.get() != active {
            self.state.is_active.set(active);
        }
    }

    /// Notes whether the mouse is over the link the box is, if it is one.
    fn point_link(&mut self, is_on: bool) {
        if self.link.is_some() && std::mem::replace(&mut self.is_link_pointed, is_on) != is_on {
            link_ahead::pointed(LinkId::of_box(self.node), is_on);
        }
    }

    fn tracks_hover(&self) -> bool {
        self.state.hover.is_some()
            || self.pointer.hover.is_some()
            || self.pointer.cursor.is_some()
            || self.pointer.engagement.is_some()
    }

    /// Ends the press as a tap and as a long press, here and on everything the box holds, whose pressed look goes with it: the stroke has become something else, a drag, or a long press that answered it.
    fn cancel_presses_within(&mut self) {
        self.press.cancel();
        self.dispatch_children(&Event::CursorLeft);
    }

    /// Gives up the stroke to the text inside that it selects ([`crate::press::text_takes_stroke`]): no tap, no long press and no drag of this box comes of it.
    fn leave_stroke_to_text(&mut self) {
        self.press.cancel();
        self.cancel_away();
        self.set_active(false);
        self.drag.abort();
        if let Some(source) = &mut self.drag_source {
            source.disarm();
        }
    }

    /// Drops everything that meant *the pointer is inside this box*: hover, the pressed look, and a tap still waiting for a release within the bounds. Deliberately not the drag — that one is measured from the press and does not care where the pointer has wandered to.
    fn end_containment(&mut self) {
        self.press.cancel();
        self.point_link(false);
        self.cancel_away();
        self.set_active(false);
        if self.tracks_hover() && self.state.is_hovered.get() {
            self.state.is_hovered.set(false);
            if let Some(claim) = &self.pointer.cursor {
                claim.hover(cursor::depth(), false);
            }
            if let Some(cb) = &self.pointer.hover {
                cb.run(false);
            }
        }
    }

    /// Requests `cursor` from the platform while the pointer is over this box, or while a drag that started on it runs; nested boxes resolve innermost first, a dragged box winning over any hovered one, and leaving a box hands the shape back to the one it sits in.
    pub fn cursor(self, cursor: impl IntoReactive<Cursor>) -> Self {
        self.shaped(cursor.into_source(), Some)
    }

    /// [`cursor`](Self::cursor) where the shape may be absent: while it is `None` the box asks for none, and the box it sits in decides.
    pub fn maybe_cursor(self, cursor: impl IntoReactive<Option<Cursor>>) -> Self {
        self.shaped(cursor.into_source(), |cursor| cursor)
    }

    fn shaped<T: Clone + 'static>(
        mut self,
        cursor: ReactiveSource<T>,
        shape: fn(T) -> Option<Cursor>,
    ) -> Self {
        let claim = CursorClaim::new(None);
        let id = claim.id();
        match cursor.settled() {
            ReactiveSource::Reading(cursor) => {
                effect(move || id.set_shape(shape(cursor.get())));
            }
            ReactiveSource::Constant(cursor) => id.set_shape(shape(cursor)),
        }
        self.pointer.cursor = Some(claim);
        self.mark_interactive(Answering::Watches);
        self
    }

    /// Hands the keyboard back with `leave`, which makes the box one entered from the control around it that keeps the keyboard, as a grid's cell holding a field is entered from the grid ([`focus::mark_entered`]): the controls inside are no Tab stops while the keyboard is outside, [`focus::enter`] hands it in, and `leave` hands it back to that control. Escape does, once a field inside has left it (a field hands the keyboard back to the nearest box that takes it, this one) and once whatever layer was opened since the keyboard came in is put away; so does the box going while the keyboard is inside, as a row taken away under the keyboard is.
    #[track_caller]
    pub fn on_leave(mut self, leave: impl Into<KeptHandler>) -> Self {
        focus::keep_entered(self.node, leave);
        self.focusable.entered = true;
        self
    }

    /// [`on_leave`](Self::on_leave) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_leave(self, leave: Option<Handler>) -> Self {
        match leave {
            Some(leave) => self.on_leave(leave),
            None => self,
        }
    }

    /// Declares what this box is, as [`role`](Self::role) does, and lets it hold the keyboard when it is given it without ever being a Tab stop: a dialog holding nothing to start on, which takes the keyboard itself as it opens, so the first Escape closes it rather than a tooltip of the first control inside (see [`focus::pass_to_first_in`]).
    ///
    /// It draws no focus ring, joins nothing in the tab order, and is announced as `role` holding focus while it does, with what it holds read inside it. Tab from it goes on to the next stop in reading order, the first one inside it, and Shift+Tab to the one before it, wrapping inside a modal as Tab always does there. A press on it that nothing inside takes gives it the keyboard, as a press on a control gives that control the keyboard. For a box that is no control: a control is a stop already.
    pub fn takes_focus(mut self, role: renderer_core::Role) -> Self {
        self.role = Some(role.clone());
        let id = *self.focusable.id.get_or_insert_with(focus::next_id);
        focus::register_given(id, self.node, role);
        self.registered(id);
        self.mark_interactive(Answering::Watches);
        self
    }

    /// The wheel still reaches ancestors even though a press does not, so a scroll area of opaque cards still scrolls.
    pub fn input_opaque(self) -> Self {
        self.input_mode(InputMode::Opaque)
    }

    /// A descendant that answers the pointer, or is itself `input_opaque`, still claims its own rect despite this.
    pub fn input_transparent(self) -> Self {
        self.input_mode(InputMode::Transparent)
    }

    /// Grows the area the pointer finds this box in by `outset` past each edge of its laid-out box, without moving anything or drawing anything there: a grab area deliberately larger than the box, such as a splitter's reaching over the panes beside it, or a slider's track as tall as the thumb it carries.
    ///
    /// Not for the minimum target size: a box a person operates with the pointer — a [`stop`](Self::stop), a link, a box with a press or a drag — is already found across at least [`MIN_TARGET`](crate::MIN_TARGET) each way, centered on its laid-out box, and an outset only adds to that, edge by edge.
    ///
    /// **A grown area gives way to every box that takes the point with its own laid-out rect.** A point inside the laid-out rect of a box a person operates, or of an `input_opaque` one, is that box's, in the order boxes are stacked; only a point in no such rect falls to the grown areas that hold it, and the box drawn nearest the point wins, the topmost first where two are as near. A grown area still takes a point inside the boxes this one is drawn in, as it is drawn in front of them, and inside a box that only watches the pointer, as a hover, the wheel or a scroll area does. There a press, a drag, the hover and the cursor are this box's. The wheel is the exception: it hit-tests laid-out boxes alone, so the pane an outset lies over still scrolls under it. A viewport around the box clips the outset as it clips the box, and a box that takes no input grows nothing.
    ///
    /// The grown area is also what a reader and a target-size check are told the box's rect is, and it joins the input region of a surface that carves one, so all three agree on where the box can be pointed at. Re-read on every event and query, so a theme that changes the size of the bar changes the outset with it.
    pub fn hit_outset(mut self, outset: impl IntoReactive<Insets>) -> Self {
        self.registration
            .outset(self.node, outset.into_source().keep());
        self
    }

    /// Takes the box and everything in it out of input while `f` reads true, as a document's `inert` does: no pointer, keys, focus or input region, and nothing of it told to a reader, though it is still drawn. Read on every event and every region query, so a pane goes inert and comes back without being rebuilt.
    pub fn inert(mut self, f: impl Fn() -> bool + 'static) -> Self {
        let f: Rc<dyn Fn() -> bool> = Rc::new(f);
        let gone = Rc::clone(&f);
        crate::annotation::withdrawn_while(self.node, move || gone());
        self.inert = Some(f);
        self.publish_gate();
        self
    }

    fn input_mode(mut self, mode: InputMode) -> Self {
        debug_assert!(
            mode != InputMode::Transparent || !self.answers_pointer(),
            "an input_transparent box cannot answer the pointer: its handlers claim its rect"
        );
        self.input = mode;
        self.registration.declare(self.node, self.rect, mode);
        self
    }

    fn publish_gate(&mut self) {
        let shown = self.shown_gate();
        self.registration.gate(self.node, self.held_back(), shown);
    }

    /// What says whether the box takes no input at all: inert, or standing in for content still loading.
    fn held_back(&self) -> Option<Rc<dyn Fn() -> bool>> {
        let loading = self.loading.as_ref().map(crate::loading::Loading::active);
        match (self.inert.clone(), loading) {
            (Some(inert), Some(loading)) => Some(Rc::new(move || inert() || loading())),
            (inert, loading) => inert.or(loading),
        }
    }

    fn answers_pointer(&self) -> bool {
        self.press.is_set()
            || self.drag.is_set()
            || self.state.repaints_on_pointer()
            || self.pointer.is_set()
            || self.focusable.id.is_some()
    }

    /// A stroke that starts on this box is this box's, and goes no further out.
    ///
    /// **The other half of «the innermost drag owns the stroke».** A band that moves the window is dragged by its empty space, and the controls sitting in it are not empty space — but a button claims nothing, so its press was the band.s and the compositor took the pointer away to move the window before the button could answer. The same shape holds for a menu panel over a dismissing backdrop, and for any control inside anything draggable.
    ///
    /// Not `on_drag` with an empty body: that says «I drag, and do nothing», and what is meant is «this one is mine». It claims for every button, because a stroke is a stroke whichever one started it.
    pub fn holds_stroke(mut self) -> Self {
        self.holds_stroke = true;
        self
    }

    /// Says what the text below this box looks like — see [`Container::declaring`](crate::Container::declaring).
    pub fn declaring(self, declared: impl Fn() -> Declared + 'static) -> Self {
        let node = self.node;
        effect(move || crate::inherit::declare(node, declared()));
        self
    }

    /// Keeps the box's *layout* style in step with the reactive state it was built from — the theme's metric tokens, today. `style` runs now, and again whenever a signal it read changes; the node is restyled in place, so a live theme switch re-spaces the box as well as re-coloring it.
    ///
    /// Paint needs nothing like this: a rect or text style is a closure the renderer re-runs every frame, so a token read inside one is already live. A layout style is a *value*, handed to the layout tree once when the node is made — which is why the reactive read has to be arranged here rather than coming for free.
    ///
    /// Give [`new`](Self::new) the same builder, so the node starts at the style it will settle on: `StyledContainer::new(shell(), paint, kids)?.styled_by(shell)`.
    ///
    /// A box that declares its [`presence`](Self::presence), before or after this, plays it as the style shows and hides it.
    pub fn styled_by(mut self, style: impl Fn() -> LayoutStyle + 'static) -> Self {
        let shown = ShownFollower::new(self.node, style);
        if let Some(mount) = self.presence {
            shown.play(mount);
        }
        self.shown = Some(shown);
        self
    }

    /// Keeps `text` at what this box knows of its text: the size it holds and the ink it sits in, as [`BoxText::of`](crate::BoxText::of) reads them. A layout, a paint or a state style written in the box's text reads the signal, so each follows a declaration as it follows any other state.
    pub fn track_text(self, text: RwSignal<crate::BoxText>) -> Self {
        text_follows(self.node, text);
        self
    }

    /// Make the box itself pressable: `f(press)` fires on a tap (release, not press) inside the box; a child widget that handles the press wins, and a scroll gesture started on the box does not fire it. [`Press`] tells which press of a run it is, and whether it opens the box's link once `f` has run, in place of what is shown or beside it.
    pub fn on_press(self, f: impl Fn(Press) + 'static) -> Self {
        self.pressed(KeptHandler::from(f))
    }

    /// [`on_press`](Self::on_press) for a handler the caller may not have supplied.
    ///
    /// What a wrapper component needs to forward an optional callback. A box whose press handler is a no-op still reports the tap `Handled`, so "no handler" would become "swallows the click" — a display-only chip eating a press instead of letting it through. `None` leaves the box exactly as it was; the `maybe_*` pairs below say the same for every other event whose absence the box can observe.
    #[track_caller]
    pub fn maybe_on_press(self, on_press: Option<Handler<fn(Press)>>) -> Self {
        match on_press {
            Some(on_press) => self.pressed(on_press.keep()),
            None => self,
        }
    }

    fn pressed(mut self, on_press: KeptHandler<fn(Press)>) -> Self {
        self.press.set(on_press);
        self.mark_interactive(Answering::Operated);
        self
    }

    /// Fire `f(button)` on a tap with a **non-primary** button — `Secondary` (right) or `Auxiliary` (middle). Same tap-on-release semantics as [`Self::on_press`]: a child that handles the press wins, and travel past the tap slop cancels it.
    ///
    /// Opt-in per box rather than folded into `on_press`, because a non-primary press otherwise falls through to whatever is behind it — silently swallowing right-clicks on every pressable box would break that. It reports the button; a box that opens a menu about what it holds answers [`on_context_menu`](Self::on_context_menu) instead, which a finger asks for too.
    pub fn on_non_primary_press(self, f: impl Fn(PointerButton) + 'static) -> Self {
        self.pressed_otherwise(KeptHandler::from(f))
    }

    /// [`on_non_primary_press`](Self::on_non_primary_press) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_non_primary_press(self, f: Option<Handler<fn(PointerButton)>>) -> Self {
        match f {
            Some(f) => self.pressed_otherwise(f.keep()),
            None => self,
        }
    }

    fn pressed_otherwise(mut self, f: KeptHandler<fn(PointerButton)>) -> Self {
        self.press.set_alt_press(f);
        self.mark_interactive(Answering::Operated);
        self
    }

    /// Fire `f(x, y)` when the pointer asks for a context menu on the box, with where it asked in the surface's coordinates, which a menu anchored at the point opens at: the secondary button of a mouse going down, or let go in place on a box that drags with it or answers [`on_non_primary_press`](Self::on_non_primary_press), or a [long press](Self::on_long_press) by a finger or a pen. The keyboard's request, the context-menu key or Shift+F10, is the focused control's to answer, as a key is.
    ///
    /// Like `on_non_primary_press`, it takes no primary press from the box around: a box answering only this is no button, and a tap on it still reaches whatever holds it.
    pub fn on_context_menu(self, f: impl Fn(f32, f32) + 'static) -> Self {
        self.asked_for_menu(KeptHandler::from(f))
    }

    /// [`on_context_menu`](Self::on_context_menu) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_context_menu(self, f: Option<Handler<fn(f32, f32)>>) -> Self {
        match f {
            Some(f) => self.asked_for_menu(f.keep()),
            None => self,
        }
    }

    fn asked_for_menu(mut self, f: KeptHandler<fn(f32, f32)>) -> Self {
        self.press.set_context_menu(f);
        crate::text_selection::answers_long_press(self.node);
        self.mark_interactive(Answering::Operated);
        self
    }

    /// Fire `on_double_press` on a primary tap that completes a double press of the box, after [`on_press`](Self::on_press): the second press of a run, the fourth and every other one after, where each press of the run landed on the box, as the window counted them ([`Event::PointerPressed`]'s `count`). The keyboard never fires it, since a key activates the box once a press. For a second press that does something in place of what the first did, rather than after it, read [`Press::count`] in `on_press`.
    #[track_caller]
    pub fn on_double_press(mut self, on_double_press: impl Into<KeptHandler>) -> Self {
        let on_double_press = on_double_press.into();
        self.press.set_double_press(on_double_press);
        self.mark_interactive(Answering::Operated);
        self
    }

    /// [`on_double_press`](Self::on_double_press) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_double_press(self, on_double_press: Option<Handler>) -> Self {
        match on_double_press {
            Some(on_double_press) => self.on_double_press(on_double_press),
            None => self,
        }
    }

    /// Fires once a finger or a pen pressed inside the box rests there for the theme's [`motion_long_press`](theme_core::ThemeTokens::motion_long_press), timed on the clock, without traveling past the tap slop; lifting it then completes no tap, on this box or on anything it holds or sits in. Moving past the slop, lifting it sooner, a drag or a scroll taking the stroke, or the pointer being canceled ends it unfired. A mouse held still is a press like any other: a mouse asks for more with its other buttons.
    ///
    /// The innermost box that answers a long press takes it, whichever takes the tap, unless something inside took the whole stroke as a drag. It fires alongside [`on_context_menu`](Self::on_context_menu) on a box that answers both.
    #[track_caller]
    pub fn on_long_press(mut self, on_long_press: impl Into<KeptHandler>) -> Self {
        let on_long_press = on_long_press.into();
        self.press.set_long_press(on_long_press);
        crate::text_selection::answers_long_press(self.node);
        self.mark_interactive(Answering::Operated);
        self
    }

    /// [`on_long_press`](Self::on_long_press) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_long_press(self, on_long_press: Option<Handler>) -> Self {
        match on_long_press {
            Some(on_long_press) => self.on_long_press(on_long_press),
            None => self,
        }
    }

    /// `on_drag` never says the pointer let go, so a threshold gesture decides here; a release the drag never saw (pointer left the window, a child consumed it) reports the last position, and a canceled drag ends in `on_drag_cancel` instead.
    pub fn on_drag_end(self, f: impl Fn(f32, f32) + 'static) -> Self {
        self.drag_ended(KeptHandler::from(f))
    }

    /// [`on_drag_end`](Self::on_drag_end) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_drag_end(self, f: Option<Handler<fn(f32, f32)>>) -> Self {
        match f {
            Some(f) => self.drag_ended(f.keep()),
            None => self,
        }
    }

    fn drag_ended(mut self, f: KeptHandler<fn(f32, f32)>) -> Self {
        self.drag.set_end(f);
        self.mark_interactive(Answering::Operated);
        self
    }

    /// Reports the pointer position, local to the box, on a press inside it and on every move until release.
    pub fn on_drag(self, f: impl Fn(f32, f32) + 'static) -> Self {
        self.dragged(KeptHandler::from(f))
    }

    /// [`on_drag`](Self::on_drag) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_drag(self, f: Option<Handler<fn(f32, f32)>>) -> Self {
        match f {
            Some(f) => self.dragged(f.keep()),
            None => self,
        }
    }

    fn dragged(mut self, f: KeptHandler<fn(f32, f32)>) -> Self {
        self.drag.set(f);
        self.mark_interactive(Answering::Operated);
        self
    }

    /// Runs `f` for a press on this box that nothing it holds takes, by the primary button or the secondary one, when `press_away` says: what a backdrop puts away what stands on it with. A press let go over something drawn in front of the box, or over what it holds, is let go off it.
    pub fn on_press_away(mut self, press_away: PressAway, f: impl Into<KeptHandler>) -> Self {
        if press_away != PressAway::Holds {
            self.away = Some(AwayGesture::new(press_away, f.into()));
            self.mark_interactive(Answering::Operated);
        }
        self
    }

    /// [`on_press_away`](Self::on_press_away) for a handler the caller may not have supplied.
    pub fn maybe_on_press_away(self, press_away: PressAway, f: Option<Handler>) -> Self {
        match f {
            Some(f) => self.on_press_away(press_away, f),
            None => self,
        }
    }

    /// Runs `f` as a stroke of the primary button or the secondary one begins on this box, once, as the button goes down.
    #[track_caller]
    pub fn on_press_start(self, f: impl Into<KeptHandler>) -> Self {
        let f = f.into();
        let begun = Rc::new(Cell::new(false));
        let over = Rc::clone(&begun);
        self.on_drag(move |_x, _y| {
            if !begun.replace(true) {
                f.run();
            }
        })
        .on_drag_end(move |_x, _y| over.set(false))
        .drag_button(platform_core::PointerButton::Secondary)
    }

    /// [`on_press_start`](Self::on_press_start) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_press_start(self, f: Option<Handler>) -> Self {
        match f {
            Some(f) => self.on_press_start(f),
            None => self,
        }
    }

    /// Let `button` start the drag too, on top of the primary one that always does.
    ///
    /// A slider or a splitter wants exactly one button and gets it by default. A surface with more than one thing to drag needs the others: a modeler orbits with the primary button and pans with the secondary, which is what the OS and every 3D application call those gestures. The handler is the same one — read [`crate::pointer_buttons`] inside it to tell which button is doing the dragging.
    pub fn drag_button(mut self, button: platform_core::PointerButton) -> Self {
        self.drag.arm_with(&button);
        self
    }

    /// How far the pointer must travel before this box counts as being dragged, read as each stroke goes.
    ///
    /// Without it a press *is* a drag from its first instant, which is right for a slider — pressing the track is how you set the value — and wrong for anything where a click and a drag mean different things on the same button. A viewport is the case: a click picks what is under it, a drag orbits, and telling them apart is the difference between selecting something and nudging the camera by a pixel.
    ///
    /// Set it and the two stop overlapping: a stroke that never travels this far fires only [`on_press`](Self::on_press), one that does fires only the drag handlers, and neither fires both.
    pub fn drag_threshold(mut self, px: impl IntoReactive<f32>) -> Self {
        self.drag.set_threshold(px.into_source().keep());
        self
    }

    /// [`drag_threshold`](Self::drag_threshold) where there may be none: while it is `None` a press is a drag from its first instant.
    pub fn maybe_drag_threshold(mut self, px: impl IntoReactive<Option<f32>>) -> Self {
        let px = px.into_source().keep();
        self.drag
            .set_threshold(Rc::new(move || px().unwrap_or(0.0)));
        self
    }

    /// Makes this box, when `moves` is true, the band the window is moved by, as a title bar is: a stroke from it that travels a few pixels asks the platform to move the window, and a shorter one is a press, so a double press can still maximize it ([`on_double_press`](Self::on_double_press)). A control inside keeps its press, and a stroke started on one that [holds it](Self::holds_stroke). Inert on a surface with no window to move.
    pub fn moves_window(self, moves: bool) -> Self {
        if !moves {
            return self;
        }
        self.drag_threshold(crate::input_region::DRAG_THRESHOLD)
            .on_drag(|_, _| platform_core::push_window_command(WindowCommand::Drag))
    }

    /// Holds the drag to one axis, read on each report: the other coordinate is reported as it stood when the press landed.
    ///
    /// What a gesture with one meaning owes its reader. A strip reordered along its own axis, a slider, a splitter — each takes one number and throws the other away, and the ones that forget let what they are dragging wander off the line it lives on.
    pub fn drag_axis(mut self, axis: impl IntoReactive<crate::drag::DragAxis>) -> Self {
        self.drag.lock_to(axis.into_source().keep());
        self
    }

    /// [`drag_axis`](Self::drag_axis) where there may be no axis to hold to: while it is `None` the drag is free, as one that names no axis.
    pub fn maybe_drag_axis(
        mut self,
        axis: impl IntoReactive<Option<crate::drag::DragAxis>>,
    ) -> Self {
        let axis = axis.into_source().keep();
        self.drag.lock_to(Rc::new(move || {
            axis().unwrap_or(crate::drag::DragAxis::Free)
        }));
        self
    }

    /// Keeps the reported point inside `bounds`, in this box's own coordinates.
    ///
    /// A drag goes on receiving moves after the pointer has left the widget — that is what keeps a slider tracking when the hand overshoots — and the same broadcast is what lets a pointer dragged out of the window report a place no layout could produce. This is where a caller says how far out the answer may go: once, rather than at every use. Read on each report, so a box that resizes takes its bounds with it.
    pub fn drag_within<R: Into<Option<Rect>>>(mut self, bounds: impl Fn() -> R + 'static) -> Self {
        self.drag.keep_within(move || bounds().into());
        self
    }

    /// Runs each drag as a [gesture](reactive_core::Transaction::gesture) on `transaction`: it begins as the drag starts, [`on_drag`](Self::on_drag) previews into it, and the release commits after [`on_drag_end`](Self::on_drag_end); Escape, another button mid-stroke, the window losing focus or the box going away reverts it instead, the first three firing [`on_drag_cancel`](Self::on_drag_cancel). In a transaction already open elsewhere, a canceled drag puts back only what it changed, and a release leaves the transaction to whoever opened it.
    pub fn drag_transaction<T: Clone + PartialEq + 'static>(
        mut self,
        transaction: reactive_core::Transaction<T>,
    ) -> Self {
        self.drag
            .transact(Rc::new(move || transaction.gesture().ok()));
        self
    }

    /// Fires in place of [`on_drag_end`](Self::on_drag_end) when Escape, another button or the window losing focus cancels a drag, once its [`drag_transaction`](Self::drag_transaction), if it has one, has put back what it changed. Setting it is what lets a drag with no transaction be canceled: put back here what the drag moved.
    #[track_caller]
    pub fn on_drag_cancel(mut self, on_cancel: impl Into<KeptHandler>) -> Self {
        let on_cancel = on_cancel.into();
        self.drag.set_cancel(on_cancel);
        self
    }

    /// [`on_drag_cancel`](Self::on_drag_cancel) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_drag_cancel(self, on_cancel: Option<Handler>) -> Self {
        match on_cancel {
            Some(on_cancel) => self.on_drag_cancel(on_cancel),
            None => self,
        }
    }

    /// Makes this box an item `session` carries, as [`DragSession::item`](crate::DragSession::item) does, where the caller hands one: what markup's `drag_item:` hands it.
    pub fn maybe_drag_item(self, carried: impl crate::IntoCarriedItem) -> Self {
        match carried.into_carried_item() {
            Some(carried) => carried.make(self),
            None => self,
        }
    }

    /// Starts an OS drag carrying what `payload` answers once a press here travels past a tap's slop, and tells `on_ended` how it ended; a `None` payload lets the stroke go undragged.
    pub fn drag_source(
        mut self,
        payload: impl Fn() -> Option<OutgoingDrag> + 'static,
        on_ended: impl Fn(DragOutcome) + 'static,
    ) -> Self {
        self.drag_source = Some(crate::drag_drop::DragSource::new(payload, on_ended));
        self.mark_interactive(Answering::Operated);
        self
    }

    /// Takes drops of the types `target` accepts. `on_hover` hears where a drag it would take hovers, in this box's coordinates, and `None` once none does; `on_drop` gets what arrived and where. The innermost target under the pointer that accepts an offered type is the one that takes it.
    pub fn drop_target(
        mut self,
        target: crate::DropTarget,
        on_hover: impl Fn(Option<(f32, f32)>) + 'static,
        on_drop: impl Fn(&DroppedData, f32, f32) + 'static,
    ) -> Self {
        self.drop_zone = Some(crate::drag_drop::DropZone::new(target, on_hover, on_drop));
        self
    }

    fn mark_interactive(&mut self, answering: Answering) {
        debug_assert_ne!(
            self.input,
            InputMode::Transparent,
            "an input_transparent box cannot answer the pointer: its handlers claim its rect"
        );
        self.registration.answer(self.node, self.rect, answering);
    }

    /// Fire `f(true)` when the mouse enters the box and `f(false)` when it leaves (mouse only). Independent of `hover_style`: a box can observe hover without swapping its paint.
    ///
    /// Registers the box as a pointer target, like [`on_scroll`](Self::on_scroll) does for the same reason: a surface that carves its input region from its content (a click-through overlay) never receives a move event over a box it left out of that region, so a hover it did not register is a hover it can't observe.
    pub fn on_hover(self, f: impl Fn(bool) + 'static) -> Self {
        self.hovered(KeptHandler::from(f))
    }

    /// [`on_hover`](Self::on_hover) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_hover(self, f: Option<Handler<fn(bool)>>) -> Self {
        match f {
            Some(f) => self.hovered(f.keep()),
            None => self,
        }
    }

    fn hovered(mut self, f: KeptHandler<fn(bool)>) -> Self {
        self.pointer.hover = Some(f);
        self.mark_interactive(Answering::Watches);
        self
    }

    /// Writes into `engaged` whether someone is at the box: the mouse is over it, focus is shown inside it, or a finger pressed in it, which holds until a mouse moves or both a later press and focus are elsewhere. What holds a notice's clock while it is being read.
    pub fn track_engaged(mut self, engaged: RwSignal<bool>) -> Self {
        let engagement = self.engagement();
        mirror(engaged, move || engagement.engaged.get());
        self
    }

    /// Writes into `revealed` whether the box is revealed: it is [`track_engaged`](Self::track_engaged), or the pointer cannot hover at all, so a control drawn only while wanted, faded and [`reachable_when_faded`](Self::reachable_when_faded) otherwise, is drawn wherever hovering cannot bring it into view.
    pub fn track_revealed(mut self, revealed: RwSignal<bool>) -> Self {
        let engagement = self.engagement();
        mirror(revealed, move || {
            engagement.engaged.get()
                || crate::pointer::use_pointer_hover() == PointerHover::Unavailable
        });
        self
    }

    fn engagement(&mut self) -> Engagement {
        if let Some(engagement) = self.pointer.engagement {
            return engagement;
        }
        let engagement = Engagement::new(self.state.is_hovered, self.node);
        self.pointer.engagement = Some(engagement);
        self.mark_interactive(Answering::Watches);
        engagement
    }

    /// Fire `f(x, y)` with the pointer position — local to the box, as [`on_drag`](Self::on_drag) reports it — on every move over it.
    ///
    /// The continuous half of [`on_hover`](Self::on_hover), which reports only the crossings. It is what a surface that answers to *where* the pointer is needs: highlighting the face under the cursor, previewing a snap, stretching a dimension line. Fires for touch as well as mouse, since a drag on a touchscreen asks the same question.
    pub fn on_pointer_move(self, f: impl Fn(f32, f32) + 'static) -> Self {
        self.pointer_moved(KeptHandler::from(f))
    }

    /// [`on_pointer_move`](Self::on_pointer_move) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_pointer_move(self, f: Option<Handler<fn(f32, f32)>>) -> Self {
        match f {
            Some(f) => self.pointer_moved(f.keep()),
            None => self,
        }
    }

    fn pointer_moved(mut self, f: KeptHandler<fn(f32, f32)>) -> Self {
        self.pointer.moved = Some(f);
        self.mark_interactive(Answering::Watches);
        self
    }

    /// Runs as any button, finger or pen goes down in the box, ahead of whatever in it answers the press, and takes nothing from it: what has to know its content was pressed without being what is pressed, as a hint that goes once its control is used.
    pub fn on_press_within(mut self, f: impl Into<KeptHandler>) -> Self {
        self.pointer.pressed_within = Some(f.into());
        self.mark_interactive(Answering::Watches);
        self
    }

    /// [`on_press_within`](Self::on_press_within) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_press_within(self, f: Option<Handler>) -> Self {
        match f {
            Some(f) => self.on_press_within(f),
            None => self,
        }
    }

    /// Fire `f(dx, dy)` with the wheel delta while the pointer is over the box — scroll-to-adjust on a control (a volume or brightness chip, a number), or zoom on a viewport. Deltas are normalized to pixels, matching [`LayoutScrollArea`](crate::LayoutScrollArea): a line counts as 20px, and a notch of a mouse wheel as about [`ScrollDelta::NOTCH_PIXELS`](platform_core::ScrollDelta::NOTCH_PIXELS), which a trackpad adds up to by many smaller deltas.
    ///
    /// Targeted by hit-testing the wheel's own position, so it answers a wheel that arrives before the pointer has moved at all. A scrollable child (a scroll area inside the box) gets first refusal and keeps it.
    pub fn on_scroll(self, f: impl Fn(f32, f32) + 'static) -> Self {
        self.scrolled(KeptHandler::from(f))
    }

    /// [`on_scroll`](Self::on_scroll) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_scroll(self, f: Option<Handler<fn(f32, f32)>>) -> Self {
        match f {
            Some(f) => self.scrolled(f.keep()),
            None => self,
        }
    }

    fn scrolled(mut self, f: KeptHandler<fn(f32, f32)>) -> Self {
        self.pointer.scroll = Some(f);
        self.mark_interactive(Answering::Watches);
        self
    }

    /// Binds `tables` to the box, in place of those it had: each command of theirs runs as one of its keys is pressed, where the table's [`CommandScope`](crate::CommandScope) says. Made with [`commands`](crate::commands) or [`commands_from`](crate::commands_from); several go in an array, as `[CommandTable::from(files), CommandTable::from(edits)]`.
    ///
    /// A key goes to the focused control first, so a slider stepping finer on Alt+← keeps that chord from a command that goes back on it. What it leaves runs the first live command bound to it: of the boxes on the way up from the focus the innermost first, an overlay being inside the box it is owned by, then of the others in document order. A surface drawn behind a focus stop — a [`SurfaceFrame`](crate::SurfaceFrame)'s canvas, a foreign or guest surface — answers with its own commands before the ones around it.
    ///
    /// A table is live while Tab could reach its box: not while the box is hidden, disabled or inert, nor while a modal it is not in is up. No command runs on what a focused text entry takes as text ([`focus::text_entry_takes_key`]), so a shortcut on `3` does not run when the user types `3` into a field, while `⌘S` does.
    ///
    /// The keys of the live commands, those of one that cannot run now among them, are kept from the host the surface shares the keyboard with, with nothing more to declare. Two commands live in the same place on the same keys are a mistake: the first runs, and a build with debug assertions logs both.
    pub fn commands(mut self, tables: impl Into<crate::CommandTables>) -> Self {
        if let Some(bound) = self.commands.take() {
            crate::commands::release(bound);
        }
        self.commands = Some(crate::commands::bind(self.node, tables.into()));
        self
    }

    /// Fire `f(&key)` on the keys pressed while this box holds focus, for a control: `f` hears keys only while this box holds focus, so two sliders on one screen do not both answer the arrows, and before any of the [`commands`](Self::commands) bound on the surface. It is offered only the keys and chords the box keeps, those of its role or what [`consumes_keys`](Self::consumes_keys) declares, so a handler never acts on a key a host sharing the keyboard acts on as well; a key no set can name, a character beyond ASCII among them, is offered as it is. The box must be focusable — see [`stop`](Self::stop); one that is not never hears a key through this.
    pub fn on_key<A: KeyAnswer>(self, f: impl Fn(&Key) -> A + 'static) -> Self {
        self.maybe_on_key(Some(f))
    }

    /// [`on_key`](Self::on_key) for a handler the caller may not have supplied.
    pub fn maybe_on_key<A: KeyAnswer>(mut self, f: Option<impl Fn(&Key) -> A + 'static>) -> Self {
        let Some(f) = f else { return self };
        self.on_key = Some(Rc::new(move |key| f(key).took()));
        self
    }

    /// Declares which keys, and which chords of them, this box keeps while it holds focus, in place of what its [`stop`](Self::stop) role keeps, or `None` to keep what the role keeps. Re-read every render, so the answer may follow state: a dropdown walks rows with the arrows only while it is open.
    ///
    /// A target that shares the keyboard with its host lets the host act on every key the focused box does not keep — Tab moves focus, the arrows scroll, Alt with an arrow goes through the history — so the box's [`on_key`](Self::on_key) is offered only these, and the activation keys press it only as kept. [`ConsumedKeys`] says which modifiers a key is kept with.
    pub fn consumes_keys<K: Into<Option<ConsumedKeys>>>(
        mut self,
        keys: impl Fn() -> K + 'static,
    ) -> Self {
        self.focusable.consumes = Some(Rc::new(move || keys().into()));
        self.declare_kept();
        self
    }

    /// Make the box focusable and fire `f(true)`/`f(false)` when it gains/loses keyboard focus. It joins the tab order (Tab/Shift-Tab reach it) and takes focus on tap. Use it to drive a focus ring or to build a custom focusable widget on top of a `box`.
    pub fn on_focus(self, f: impl Fn(bool) + 'static) -> Self {
        self.focus_changed(KeptHandler::from(f))
    }

    /// [`on_focus`](Self::on_focus) for a handler the caller may not have supplied.
    #[track_caller]
    pub fn maybe_on_focus(self, f: Option<Handler<fn(bool)>>) -> Self {
        match f {
            Some(f) => self.focus_changed(f.keep()),
            None => self,
        }
    }

    fn focus_changed(mut self, f: KeptHandler<fn(bool)>) -> Self {
        let id = *self.focusable.id.get_or_insert_with(focus::next_id);
        focus::register_at(id, focus::FocusKind::Widget, self.node);
        self.registered(id);
        // The first run seeds `last` and does not fire, so the callback sees only real transitions.
        let last = std::rc::Rc::new(std::cell::Cell::new(focus::is_focused(id)));
        effect(move || {
            let now = focus::is_focused(id);
            if now != last.get() {
                last.set(now);
                f.run(now);
            }
        });
        self.mark_interactive(Answering::Operated);
        self
    }
}

impl LayoutItem for StyledContainer {
    fn layout_node(&self) -> NodeId {
        self.node
    }

    fn occludes(&self) -> bool {
        self.input != InputMode::Transparent && self.receives_input()
    }

    fn painted_radius(&self) -> BorderRadius {
        painting(self.node, || {
            crate::joined::joins_of(self.node)
                .shape(self.paint()(self.rect.get()))
                .radius
        })
    }
}

impl Component for StyledContainer {
    fn view(&self) -> RenderNode {
        painting(self.node, || self.drawn())
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let answer = focus::deliver(event, || self.route(event));
        if let Some(claim) = &self.pointer.cursor {
            claim.drag(cursor::depth(), self.drag.has_started());
        }
        answer
    }

    fn debug_name(&self) -> &'static str {
        "StyledContainer"
    }
}

impl StyledContainer {
    fn drawn(&self) -> RenderNode {
        debug_assert!(
            self.focusable.pending.is_empty(),
            "a box was told what a control says of itself (toggled, expanded, busy, a cursor or a shortcut) and was never made one: give it a role a person operates, or let it say nothing"
        );
        let r = self.rect.get();
        let style = self.paint();
        let rows = crate::context::frames_rows(self.node);
        let drawn = move |border: Border| where_it_has_room(border, rows);
        let framed = self.frames_focus_of.as_ref().and_then(|inner| inner());
        let focused = [self.focusable.id, framed]
            .into_iter()
            .flatten()
            .find(|id| focus::is_focus_visible(*id) || focus::shows_cursor(*id));
        let joins = crate::joined::joins_of(self.node);
        let base = joins.shape(match &self.loading {
            Some(loading) => loading.box_style(style(r), r, self.node),
            None => style(r),
        });
        let base = RectStyle {
            border: base.border.map(drawn),
            ..base
        };
        let (painted, inside) = match (&self.state.focus, focused) {
            (Some(FocusPaint::Theme), Some(control)) if !self.is_ringed_by_frame() => {
                wear_ring(r, base, ring_of(control), drawn)
            }
            (Some(FocusPaint::Drawn(ring)), Some(_)) => wear_drawn_ring(r, base, ring(r), drawn),
            _ => match self.state.keyboard_cursor.as_ref().and_then(|ring| ring()) {
                Some(ring) => wear_ring(r, base, ring, drawn),
                None => (base, Vec::new()),
            },
        };
        let raised = joins.any() && crate::joined::is_raised(self.node);
        let element = self.target_element(&painted, raised);
        let background = std::iter::once(RenderNode::rect(r, painted)).chain(inside);
        let standing_in = self
            .loading
            .as_ref()
            .is_some_and(crate::loading::Loading::is_active);
        let over = crate::joined::raised_children(self.node).unwrap_or_default();
        let held: Vec<RenderNode> = match &self.dyn_host {
            _ if standing_in => Vec::new(),
            Some(host) => host.child_boundaries(&over),
            None => crate::layout_item::paint_order(self.children.iter().collect(), &over)
                .into_iter()
                .map(|c| c.segment.boundary())
                .collect(),
        };
        let content = RenderNode::group(background.chain(held));
        let content = match self.presence.and_then(|mount| mount.height_share()) {
            Some(_) => RenderNode::clip(r, BorderRadius::default(), [content]),
            None => content,
        };
        let (matrix, shown) = placed(
            self.node,
            self.transform.as_deref(),
            self.presence,
            self.anchored.as_deref(),
            r,
            Reading::Tracked,
        );
        let opacity = self.opacity.as_ref().map_or(1.0, |o| o()) * shown;
        let blend = self.blend.as_ref().map_or(BlendMode::Normal, |b| b());
        let blur = self
            .backdrop_blur
            .as_ref()
            .map(|radius| radius())
            .filter(|radius| *radius > 0.0)
            .map(|radius| BackdropBlur { radius, area: r });
        let composed = if opacity < 1.0 || blend != BlendMode::Normal || blur.is_some() {
            RenderNode::composite(opacity, blur, blend, [content])
        } else {
            content
        };
        let placed = match matrix {
            Some(matrix) => RenderNode::transform_with(matrix, [composed]),
            None => composed,
        };
        // The element wraps everything, so a document backend folds the transform and the layer into the box's own style rather than inventing a wrapper for each.
        crate::element::holding(element, [placed])
    }

    /// A terminal marks a link's cells with where it goes, so a link box says so even where nothing reads the rest of what it is. A disabled link (nowhere to go right now) carries no destination here, so it gets no OSC 8 and no accessibility URL.
    fn target_element(
        &self,
        painted: &RectStyle,
        raised: bool,
    ) -> std::sync::Arc<renderer_core::Element> {
        match &self.link {
            Some(link) if !crate::conventions::reads_elements() => match link() {
                Some(destination) => {
                    crate::element::identity_linking(self.node, destination, self.is_current())
                }
                None => crate::element::identity(self.node),
            },
            _ => crate::element::for_stated_target(
                self.node,
                crate::element::role_of(self.role.as_ref(), self.press.activates()),
                |semantics| {
                    self.help.said_on(renderer_core::Semantics {
                        position: self.position.as_ref().and_then(|read| read()),
                        sort: self.sort.as_ref().and_then(|read| read()),
                        value: self.value.as_ref().and_then(|read| read()),
                        orientation: self.orientation.as_ref().and_then(|axis| axis()),
                        current: self.is_current(),
                        ..semantics
                    })
                },
                || self.element(painted, raised),
            ),
        }
    }

    /// Whether the control's own key handler ([`on_key`](Self::on_key)) took `press`, which it is offered only while the control holds the keyboard and only as a key or a chord the control keeps ([`focus::offers`]).
    fn answers_focused_key(&self, id: FocusId, press: &KeyPress) -> bool {
        focus::is_key_target(id)
            && focus::offers(id, press)
            && self
                .on_key
                .as_ref()
                .is_some_and(|answer| answer(&press.key))
    }

    /// Whether `press` fires the press of a focused control: an activation key it keeps, held as it keeps it, so a key or a chord it hands back to its host is never also taken here. A link keeps neither, since a document follows it by itself, and is followed on Enter alone everywhere else, with whatever modifiers ask for a view beside this one: Space scrolls the page it sits on.
    fn activated_by(&self, id: FocusId, press: &KeyPress) -> bool {
        match press.key {
            Key::Named(NamedKey::Enter) if self.link.is_some() => true,
            Key::Named(NamedKey::Enter | NamedKey::Space) => platform_core::consumes(
                focus::consumed_keys(id),
                press,
                platform_core::keyboard_convention(),
            ),
            _ => false,
        }
    }

    fn route(&mut self, event: &Event) -> EventResult {
        let transformed = self
            .stroke_matrix(event)
            .and_then(|matrix| transform_pointer(event, matrix));
        let event = transformed.as_ref().unwrap_or(event);
        if self.drag.settle() {
            self.press.cancel();
            self.set_active(false);
        }
        if !self.receives_input() {
            self.end_containment();
            self.drag.abort();
            return input_region::withhold(event, |event| self.dispatch_children(event));
        }
        // Ahead of the pure-routing bail below, which a wrapper with no handlers would otherwise take. The state it was showing goes with it, or a box disabled mid-hover keeps a highlight it can no longer honor.
        if self.is_disabled() {
            return match event {
                Event::PointerMoved { .. }
                | Event::PointerReleased { .. }
                | Event::Scrolled { .. } => {
                    self.end_containment();
                    self.drag.abort();
                    EventResult::Ignored
                }
                // Consumed rather than declined, because a disabled box keeps its claim: on a surface whose input region is carved from those claims the press has already been taken from whatever sits behind the surface, so letting it through as unhandled is a click that happens nowhere at all.
                Event::PointerPressed { x, y, .. } => {
                    self.end_containment();
                    self.drag.abort();
                    if input_region::target_for(self.node, self.rect.get(), event)
                        .contains(*x as f32, *y as f32)
                    {
                        EventResult::Handled
                    } else {
                        EventResult::Ignored
                    }
                }
                _ => self.dispatch_children(event),
            };
        }
        if self.is_passive() {
            return self.dispatch_children(event);
        }
        if matches!(
            event,
            Event::PointerMoved { .. } | Event::PointerReleased { .. }
        ) && crate::press::text_took_stroke()
        {
            self.leave_stroke_to_text();
        }
        let rect = self.rect.get();
        let hit = input_region::target_for(self.node, rect, event);
        match event {
            Event::PointerMoved { x, y, source } => {
                self.on_pointer_moved(event, rect, hit, *x, *y, source)
            }
            Event::PointerPressed {
                x,
                y,
                button,
                source,
                ..
            } => {
                if hit.contains(*x as f32, *y as f32) {
                    if let Some(engagement) = self.pointer.engagement {
                        engagement.pressed(source);
                    }
                    if let Some(pressed_within) = &self.pointer.pressed_within {
                        pressed_within.run();
                    }
                }
                self.on_pointer_pressed(event, rect, hit, *x, *y, button)
            }
            Event::PointerReleased { button, .. } => {
                self.on_pointer_released(event, rect, hit, button)
            }
            Event::DragOver { x, y, offer } => {
                let child = self.dispatch_children(event);
                let Some(zone) = &mut self.drop_zone else {
                    return child;
                };
                let inside = child != EventResult::Handled
                    && hit.contains(*x as f32, *y as f32)
                    && !crate::pointer::pointer_occluded();
                let local = inside.then_some((*x as f32 - rect.x, *y as f32 - rect.y));
                if zone.over(offer, local) {
                    EventResult::Handled
                } else {
                    child
                }
            }
            Event::Dropped { x, y, data } => {
                let child = self.dispatch_children(event);
                let Some(zone) = &mut self.drop_zone else {
                    return child;
                };
                let inside = child != EventResult::Handled && hit.contains(*x as f32, *y as f32);
                let local = inside.then_some((*x as f32 - rect.x, *y as f32 - rect.y));
                if zone.dropped(data, local) {
                    EventResult::Handled
                } else {
                    child
                }
            }
            Event::DragLeft => {
                if let Some(zone) = &mut self.drop_zone {
                    zone.left();
                }
                self.dispatch_children(event)
            }
            Event::DragEnded { outcome } => {
                if let Some(source) = &mut self.drag_source {
                    source.ended(*outcome);
                }
                self.dispatch_children(event)
            }
            // A drag is measured from the press, so ending it at the window border would cut an orbit short. What leaving does invalidate is containment.
            Event::CursorLeft => {
                self.end_containment();
                self.dispatch_children(event)
            }
            // Where a live gesture really must end: a window losing focus never sends the release for what was held.
            Event::FocusChanged { is_focused: false } => {
                self.end_containment();
                self.drag.abort();
                if let Some(source) = &mut self.drag_source {
                    source.disarm();
                }
                self.dispatch_children(event)
            }
            // Children get first refusal; only then does an `on_scroll` box under the wheel consume it.
            Event::Scrolled { delta, x, y, .. } => {
                let (child, scrolled) =
                    crate::press::scrolled_within(|| self.dispatch_children(event));
                if scrolled {
                    self.press.cancel();
                    self.set_active(false);
                }
                if child == EventResult::Handled {
                    return EventResult::Handled;
                }
                let Some(cb) = &self.pointer.scroll else {
                    return EventResult::Ignored;
                };
                if !rect.contains(*x as f32, *y as f32) {
                    return EventResult::Ignored;
                }
                let (dx, dy) = delta.pixels();
                cb.run(dx, dy);
                EventResult::Handled
            }
            Event::KeyPressed(press) => {
                let KeyPress {
                    key,
                    modifiers,
                    delivery,
                    ..
                } = press;
                if let Some(id) = self.focusable.id
                    && self.answers_focused_key(id, press)
                {
                    return EventResult::Handled;
                }
                if let Some((group, member)) = &self.focusable.roving
                    && self.focusable.id.is_some_and(focus::is_key_target)
                    && input_region::receives_input(self.node)
                    && group.key(*member, key, *modifiers)
                {
                    return EventResult::Handled;
                }
                // Consumed only when there was something to fire, so Space on a box with no press handler still reaches whatever else wanted it.
                if self.focusable.activates
                    && let Some(id) = self.focusable.id
                    && focus::is_key_target(id)
                    && self.activated_by(id, press)
                    && (self.press.element_answered(*delivery)
                        || focus::perform_by(id, focus::AccessAction::Activate, PressedBy::Key))
                {
                    return EventResult::Handled;
                }
                let taken = self.dispatch_children(event);
                match &self.on_key_left {
                    Some(left) if taken == EventResult::Ignored && left(key) => {
                        EventResult::Handled
                    }
                    _ => taken,
                }
            }
            _ => self.dispatch_children(event),
        }
    }
}

impl Drop for StyledContainer {
    fn drop(&mut self) {
        if let Some(token) = self.link_token {
            crate::link::unregister_link(self.home, self.node, token);
        }
        self.home.with_entered(|| {
            if self.is_link_pointed {
                link_ahead::pointed(LinkId::of_box(self.node), false);
            }
            if let Some(bound) = self.commands {
                crate::commands::release(bound);
            }
            if let Some(control) = self.runs {
                crate::commands::release_control(control);
                focus::unmark_aside(self.node);
            }
            if let Some(id) = self.focusable.id {
                focus::unregister(id);
            }
            if let Some(scope) = self.focusable.scope {
                focus::unregister_scope(scope);
            }
            if std::mem::take(&mut self.focusable.entered) {
                focus::unmark_entered(self.node);
            }
            for registration in self.joined_registrations.drain(..) {
                registration.withdraw();
            }
        });
    }
}

/// `border` without the top and the bottom that layout kept no row for, which would strike through the lines the box holds. A rule on a box with no sides stays, as the line under its text.
fn where_it_has_room(border: Border, (above, below): (bool, bool)) -> Border {
    let [top, right, bottom, left] = border.widths;
    if right <= 0.0 && left <= 0.0 {
        return border;
    }
    let kept = |width: f32, room: bool| if room { width } else { 0.0 };
    Border {
        widths: [kept(top, above), right, kept(bottom, below), left],
        ..border
    }
}

/// The box's paint with `ring` worn over it, each band as `drawn` makes it, and the bands of the ring that stand inside the box's edge.
fn wear_ring(
    rect: Rect,
    base: RectStyle,
    ring: FocusRing,
    drawn: impl Fn(Border) -> Border,
) -> (RectStyle, Vec<RenderNode>) {
    let offset = use_theme_tokens().focus_ring_offset();
    let within = crate::element::painted_within(rect);
    let (edge, inside) = ring.place(within, base.radius, offset, base.fill.as_ref(), drawn);
    let painted = RectStyle {
        fill: base.fill.or_else(|| ring.cell_tint()),
        border: edge.or(base.border),
        ..base
    };
    (painted, inside)
}

/// The box's paint with a ring the caller drew composed over it: only what the ring names is applied, its frame as `drawn` makes it, and that frame stands inside the box's edge when the theme's offset says so.
fn wear_drawn_ring(
    rect: Rect,
    base: RectStyle,
    ring: RectStyle,
    drawn: impl Fn(Border) -> Border,
) -> (RectStyle, Vec<RenderNode>) {
    let ring = RectStyle {
        border: ring.border.map(Border::as_focus_ring).map(drawn),
        ..ring
    };
    let offset = use_theme_tokens().focus_ring_offset();
    let inside: Vec<RenderNode> = ring
        .border
        .filter(|_| offset > 0.0)
        .and_then(|border| {
            let within = crate::element::painted_within(rect);
            band_inside(within, base.radius, border, offset)
        })
        .into_iter()
        .collect();
    let painted = RectStyle {
        fill: ring.fill.or(base.fill),
        border: match inside.is_empty() {
            false => base.border,
            true => ring.border.or(base.border),
        },
        shadow: ring.shadow.or(base.shadow),
        // The ring sits on the box's shape rather than choosing one of its own.
        radius: base.radius,
    };
    (painted, inside)
}

/// Whether a box's presence is read for a frame it draws, subscribing to it, or peeked at for a pointer it hit-tests.
#[derive(Clone, Copy)]
enum Reading {
    Tracked,
    Now,
}

/// The matrix and opacity `node`, a box laid out at `laid`, is drawn with: its `own` transform, with what its `presence` does as it comes and goes applied after it, the matrix `None` when neither moves the box. A presence that emerges from what the box is `anchored` beside travels out of the side of the box that faces it.
fn placed(
    node: NodeId,
    own: Option<&TransformFn>,
    presence: Option<Mount>,
    anchored: Option<&AnchoredFn>,
    laid: Rect,
    reading: Reading,
) -> (Option<Transform>, f32) {
    let own = own.and_then(|transform| transform(laid));
    let Some(mount) = presence else {
        return (own, 1.0);
    };
    let center = Point::new(laid.x + laid.width / 2.0, laid.y + laid.height / 2.0);
    let moved = own.map_or(center, |own| own.apply(center));
    let rect = Rect::new(
        moved.x - laid.width / 2.0,
        moved.y - laid.height / 2.0,
        laid.width,
        laid.height,
    );
    let facing = anchored.filter(|_| mount.emerges()).and_then(|anchored| {
        let anchoring = anchored().anchoring(node)?;
        let side = anchoring.taken(geometry_core::Size::new(laid.width, laid.height));
        Some(side.opposite().edge(anchoring.direction))
    });
    let stance = Stance {
        rect,
        facing,
        direction: crate::inherit::use_direction_at(node),
    };
    let (around, opacity) = match reading {
        Reading::Tracked => mount.frame(stance),
        Reading::Now => mount.frame_now(stance),
    };
    let matrix = match (
        own,
        Some(around).filter(|around| *around != Transform::IDENTITY),
    ) {
        (Some(own), Some(around)) => Some(own.then(around)),
        (own, around) => own.or(around),
    };
    (matrix, opacity)
}

/// Builds the affine matrix for a box's declarative `rotate`/`scale`/`translate` attributes, pivoting rotation and scale on the box center. Returns `None` when every component is identity, so an untransformed box skips the extra transform node entirely. See [`box_transform_about`] for another pivot.
pub fn box_transform(
    rect: Rect,
    rotate_deg: f32,
    scale_x: f32,
    scale_y: f32,
    translate_x: f32,
    translate_y: f32,
) -> Option<Transform> {
    box_transform_about(
        rect,
        TransformOrigin::CENTER,
        rotate_deg,
        scale_x,
        scale_y,
        translate_x,
        translate_y,
    )
}

#[cfg(test)]
#[path = "styled_container.test.rs"]
mod tests;

#[cfg(test)]
#[path = "styled_container.paint_state.test.rs"]
mod paint_state_tests;

#[cfg(test)]
#[path = "styled_container.transaction.test.rs"]
mod transaction_tests;

#[cfg(test)]
#[path = "styled_container.hit_outset.test.rs"]
mod hit_outset_tests;

#[cfg(test)]
#[path = "styled_container.moves_window.test.rs"]
mod moves_window_tests;

#[cfg(test)]
#[path = "styled_container.long_press.test.rs"]
mod long_press_tests;

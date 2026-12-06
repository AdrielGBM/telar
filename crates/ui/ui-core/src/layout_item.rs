//! [`LayoutItem`]: a component that also owns a layout node, and the clipping and boxing helpers around one.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;

use geometry_core::{BorderRadius, Rect, Transform};
use layout_core::{LayoutError, LayoutStyle, NodeId};
use layout_reactive::NodeRecording;
use motion_core::Curve;
use platform_core::Event;
use reactive_core::{OwnerId, RwSignal, current_owner, dispose_owner, owner_scope};
use ui_tree::{Component, EventResult, RenderNode, Segment};

use crate::context::{new_container, record_nodes, track_layout};
use crate::disposal::retire;
use crate::input_region::{InputHandle, Placement, gate_admits, withhold};
use crate::layout_leaf::LayoutLeaf;
use crate::layout_transition::{Flip, translated};
use crate::presence::{Mount, Transition};
use crate::surface::apply_enter;

/// A container child. The boxed widget is shared (`Rc<RefCell<…>>`) between event dispatch (which borrows it mutably) and its render `segment` (which borrows it immutably to flatten its `view()`) — they never overlap because dispatch is batched. `rect` is the child's layout signal for hit-testing. `Clone` is a cheap handle copy (all fields are `Rc`/signal): a reactive list clones a `Child` to move a reused item to its new position without rebuilding it.
#[derive(Clone)]
pub(crate) struct Child {
    pub(crate) item: Rc<RefCell<Box<dyn LayoutItem>>>,
    pub(crate) rect: Option<RwSignal<Rect>>,
    pub(crate) segment: Rc<Segment>,
    /// Copied at construction rather than read back through `item`. A widget's layout node never changes, and asking the widget for it would borrow a `RefCell` that is already held mutably whenever a reconcile runs from inside one of these children's own event handlers — a row deleting itself, a strip committing a reorder.
    node: layout_core::NodeId,
    /// The owner everything this child's build created belongs to, for the children whose lifetime is their own. `None` for a child handed in already built, whose lifetime is somebody else's.
    owner: Option<OwnerId>,
    /// The owner that was active while this child was built — which is not the same question as [`owner`], and conflating them was a bug.
    ///
    /// [`owner`] answers *what do I dispose*, and only a child with a lifetime of its own has one. This answers *what do I run under*, and every child has one: a static child built inside a component belongs to that component's scope even though it disposes nothing. A handler needs the second, or a static child resolves its ambient reads against the surface root instead of the component it is part of. For a reactive row the two are the same owner, which is why one field looked like enough.
    ///
    /// [`owner`]: Self::owner
    built_under: Option<OwnerId>,
    /// Set on a child that is kept mounted through its exit, by a [`Presence`](crate::Presence) or a transitioned list.
    presented: Option<Rc<Presented>>,
    /// Set on a child that slides to wherever the layout moves it.
    flip: Option<Rc<Flip>>,
}

struct Presented {
    mount: Mount,
    _input: InputHandle,
}

impl Child {
    pub(crate) fn node(&self) -> layout_core::NodeId {
        self.node
    }

    /// Runs `f` under the scope this child was built in, for a handler firing long after that build.
    pub(crate) fn owning<R>(&self, f: impl FnOnce() -> R) -> R {
        reactive_core::with_owner(self.built_under, f)
    }

    /// What the child paints its corner at, resolved under the scope it was built in so a theme provided to it is the one it reads.
    pub(crate) fn painted_radius(&self) -> BorderRadius {
        self.owning(|| {
            self.item
                .try_borrow()
                .map_or_else(|_| BorderRadius::zero(), |item| item.painted_radius())
        })
    }

    pub(crate) fn owner(&self) -> Option<OwnerId> {
        self.owner
    }

    pub(crate) fn owned_by(mut self, owner: OwnerId) -> Self {
        self.owner = Some(owner);
        self
    }

    pub(crate) fn mount(&self) -> Option<Mount> {
        self.presented.as_ref().map(|presented| presented.mount)
    }

    /// Gives the child an arrival and departure, under its own owner so they are freed with it. A child that already has one keeps it.
    pub(crate) fn present(&mut self, transition: Transition, entering: bool) -> Mount {
        if let Some(mount) = self.mount() {
            return mount;
        }
        let mount = reactive_core::with_owner(self.owner.or(self.built_under), || {
            Mount::new(transition, entering)
        });
        let mut input = InputHandle::new();
        input.gate(self.node, Some(Rc::new(move || mount.is_leaving())), None);
        input.place(
            self.node,
            Placement::Transform(Rc::new(move || {
                Some(mount.frame_now().0).filter(|matrix| *matrix != Transform::IDENTITY)
            })),
        );
        self.presented = Some(Rc::new(Presented {
            mount,
            _input: input,
        }));
        mount
    }

    /// Makes the child slide to wherever the layout moves it, under its own owner so the animation is freed with it. A child that already slides keeps its curve.
    pub(crate) fn animate_layout(&mut self, curve: Curve) {
        if self.flip.is_some() {
            return;
        }
        let node = self.node;
        let flip =
            reactive_core::with_owner(self.owner.or(self.built_under), || Flip::new(node, curve));
        self.flip = Some(Rc::new(flip));
    }

    /// Takes the child out of its parent's layout flow while it stays drawn where it was, or puts it back. Only a sliding child is ever taken out.
    pub(crate) fn set_out_of_flow(&self, out: bool) {
        if let Some(flip) = &self.flip {
            flip.set_out_of_flow(out);
        }
    }

    /// The child's render boundary, drawn where its transitions have it.
    pub(crate) fn boundary(&self) -> RenderNode {
        let boundary = self.segment.boundary();
        let (matrix, opacity) = self
            .mount()
            .map_or((Transform::IDENTITY, 1.0), |mount| mount.frame());
        let matrix = match &self.flip {
            Some(flip) => translated(matrix, flip.offset()),
            None => matrix,
        };
        apply_enter(boundary, matrix, opacity)
    }

    /// The matrix the child is drawn with right now, without subscribing to it.
    pub(crate) fn matrix_now(&self) -> Transform {
        let matrix = self
            .mount()
            .map_or(Transform::IDENTITY, |mount| mount.frame_now().0);
        match &self.flip {
            Some(flip) => translated(matrix, flip.offset_now()),
            None => matrix,
        }
    }

    /// Hands `event` to the child under its own scope. A child whose node is gated shut — inert, invisible, or leaving — is withheld from it, whoever set the gate, and one arriving or sliding gets the pointer where it is drawn.
    pub(crate) fn deliver(&self, event: &Event) -> EventResult {
        let send = |event: &Event| self.owning(|| self.item.borrow_mut().on_event(event));
        if !gate_admits(self.node) {
            return withhold(event, send);
        }
        let matrix = self.matrix_now();
        match (matrix != Transform::IDENTITY)
            .then(|| crate::pointer::transform_pointer(event, matrix))
            .flatten()
        {
            Some(moved) => send(&moved),
            None => send(event),
        }
    }

    pub(crate) fn is_leaving(&self) -> bool {
        self.mount().is_some_and(|mount| mount.is_leaving_now())
    }
}

/// Registers an already-built widget as a container child: tracks its layout rect and mounts its render segment. Used by reactive lists to fold a freshly-built item into the child set (the per-item half of [`register_container`]).
pub(crate) fn make_child(widget: Box<dyn LayoutItem>) -> Child {
    let node = widget.layout_node();
    let rect = track_layout(node);
    let item = Rc::new(RefCell::new(widget));
    let segment = mount_item_segment(Rc::clone(&item));
    Child {
        item,
        rect,
        segment,
        node,
        owner: None,
        built_under: current_owner(),
        presented: None,
        flip: None,
    }
}

/// Builds a child that owns its own lifetime — a reactive list's row, an `if` branch — under a fresh owner, so [`dispose_child`] frees everything the build made rather than waiting for the last handle to drop.
///
/// The scope covers `make_child` as well as the build: the rect signal and the render segment's effect are per-item too, and an item that leaves has no more use for either.
pub(crate) fn build_child(
    build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
) -> Result<Child, LayoutError> {
    let (child, owner) = build_owned(|| build().map(make_child))?;
    Ok(child.owned_by(owner))
}

/// Runs `build` under a fresh owner and disposes it on error or panic, so a failed build does not leak one owner's worth of signals and effects per attempt; the nodes it created are freed separately by the [`NodeRecording`] around the build.
pub(crate) fn build_owned<T>(
    build: impl FnOnce() -> Result<T, LayoutError>,
) -> Result<(T, OwnerId), LayoutError> {
    let scope = owner_scope();
    let owner = scope.id();
    let outcome = catch_unwind(AssertUnwindSafe(build));
    drop(scope);
    match outcome {
        Ok(Ok(built)) => Ok((built, owner)),
        Ok(Err(err)) => {
            dispose_owner(owner);
            Err(err)
        }
        Err(payload) => {
            dispose_owner_contained(owner);
            resume_unwind(payload)
        }
    }
}

/// The build's panic is the one worth reporting, so a teardown panicking on the way out is dropped rather than replacing it.
fn dispose_owner_contained(owner: OwnerId) {
    let _ = catch_unwind(AssertUnwindSafe(|| dispose_owner(owner)));
}

/// One pass of building children, released as a whole unless [kept](Self::keep), so a row panicking partway through a pass does not leave the rows built earlier in that pass owned by the host.
#[must_use = "dropping the pass frees what it built"]
pub(crate) struct BuildPass {
    nodes: Option<NodeRecording>,
    owners: Vec<OwnerId>,
}

impl BuildPass {
    pub(crate) fn start() -> Self {
        Self {
            nodes: Some(record_nodes()),
            owners: Vec::new(),
        }
    }

    pub(crate) fn build_child(
        &mut self,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Child, LayoutError> {
        let child = build_child(build)?;
        self.owners.extend(child.owner);
        Ok(child)
    }

    /// [`Self::build_child`] for a build that makes several siblings at once, a branch of a view: all of them under one owner, held by the first, since they are kept and let go together. An empty build owns nothing worth keeping, so its owner goes at once.
    pub(crate) fn build_group(
        &mut self,
        build: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
    ) -> Result<Vec<Child>, LayoutError> {
        let (children, owner) =
            build_owned(|| build().map(|items| items.into_iter().map(make_child).collect()))?;
        let mut children: Vec<Child> = children;
        match children.first_mut() {
            Some(first) => {
                first.owner = Some(owner);
                self.owners.push(owner);
            }
            None => dispose_owner(owner),
        }
        Ok(children)
    }

    pub(crate) fn keep(mut self) {
        self.owners.clear();
        if let Some(nodes) = self.nodes.take() {
            nodes.keep();
        }
    }
}

impl Drop for BuildPass {
    fn drop(&mut self) {
        for owner in std::mem::take(&mut self.owners) {
            dispose_owner_contained(owner);
        }
        drop(self.nodes.take());
    }
}

/// Retires a child: what it created, and the layout node it created it on. See [`crate::disposal`] for when.
pub(crate) fn dispose_child(child: &Child) {
    // Retiring frees the node itself, so its owner must not free it again as an orphan.
    child.set_out_of_flow(false);
    retire(child.owner, child.node());
}

pub(crate) type TrackedChildren = Vec<Child>;

/// The order `children` stack in, bottom first, as indices into what was given: the order given, but with every child that sticks above the in-flow siblings beside it, as a document stacks a `position: sticky` box over the content scrolling under it. `None` while none of them sticks, which leaves them as given.
pub(crate) fn stacking_order<C: std::borrow::Borrow<Child>>(children: &[C]) -> Option<Vec<usize>> {
    let sticky = |i: usize| layout_reactive::is_sticky(children[i].borrow().node());
    if !(0..children.len()).any(sticky) {
        return None;
    }
    let (flow, stuck): (Vec<usize>, Vec<usize>) = (0..children.len()).partition(|&i| !sticky(i));
    Some(flow.into_iter().chain(stuck).collect())
}

/// `children` in the order a target that draws them paints them: their [`stacking_order`]. A document is handed them as given, which is the order it reads them in, and stacks a sticky box over its siblings by itself.
pub(crate) fn paint_order(children: Vec<&Child>) -> Vec<&Child> {
    if ui_tree::element_capture() {
        return children;
    }
    match stacking_order(&children) {
        Some(order) => order.into_iter().map(|i| children[i]).collect(),
        None => children,
    }
}

/// Mounts a reactive segment that renders a shared boxed item via its `view()`. Uses `try_borrow` so a re-entrant render while the item is mid event-dispatch (mutably borrowed) keeps the previous frame instead of panicking; a later flush re-runs it.
pub(crate) fn mount_item_segment(item: Rc<RefCell<Box<dyn LayoutItem>>>) -> Rc<Segment> {
    let name = item
        .try_borrow()
        .map(|i| i.debug_name())
        .unwrap_or("Component");
    Segment::mount_fn_named(name, move || item.try_borrow().ok().map(|i| i.view()))
}

pub(crate) trait LeafWidget {
    fn layout_leaf(&self) -> &LayoutLeaf;
}

/// A component that also owns a layout node, which is what lets it be placed among siblings.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no item a layout holds",
    label = "not an item",
    note = "a call is built where it stands only if its component returns an item; a component that declares itself to the content holding it, which builds it, is written inside that content"
)]
pub trait LayoutItem: Component {
    /// The layout node the item is placed as.
    fn layout_node(&self) -> NodeId;

    /// Whether the item takes the pointer itself rather than letting it through to what is beneath; `true` unless it overrides.
    fn occludes(&self) -> bool {
        true
    }

    /// The corner radius the item paints its own rect at this frame, which is what a [`Clip`] following [`ClipRadius::Painted`] cuts along: square for an item that paints no box of its own.
    fn painted_radius(&self) -> BorderRadius {
        BorderRadius::zero()
    }
}

/// Wraps a child so its rendered output is clipped to the child's own layout rect. When the child collapses to a zero rect (e.g. a section hidden via `display:none`), the clip is empty, so nothing inside draws — even a widget left with a stale rect or one that paints at fixed coordinates. Layout is unchanged: `layout_node` passes through to the wrapped child.
///
/// The pointer stops at the same edge. A press, a move or the wheel landing outside the clip never reaches the subtree, so a widget cut off by the clip cannot take the click that visually belongs to whatever is drawn over it — clipped away is *gone*, not merely invisible. Everything else passes through: a release or a `CursorLeft` is how a widget that was pressed or hovered inside the clip settles again, and swallowing those would leave it stuck in a state the pointer has already left.
///
/// The clip may follow state ([`following`](Self::following)): read on every render, so it can change shape or stop cutting without the subtree being rebuilt.
pub struct ClippedItem {
    inner: Box<dyn LayoutItem>,
    rect: RwSignal<Rect>,
    clip: Rc<dyn Fn() -> Option<Clip>>,
    _input: InputHandle,
}

/// What a clip that follows state may be read as: a shape, a shape or none, or whether to cut at the node's rect at all.
pub trait IntoClip {
    /// The clip this value stands for, or `None` for no clip at all.
    fn into_clip(self) -> Option<Clip>;
}

impl IntoClip for Clip {
    fn into_clip(self) -> Option<Clip> {
        Some(self)
    }
}

impl IntoClip for Option<Clip> {
    fn into_clip(self) -> Option<Clip> {
        self
    }
}

impl IntoClip for bool {
    fn into_clip(self) -> Option<Clip> {
        self.then(Clip::both)
    }
}

/// The shape a [`ClippedItem`] cuts to: which edges do the cutting, how round the corners are, and how far in from the edge the cut sits.
///
/// One value rather than three arguments, and a *shape* rather than an axis, because the renderer's clip node takes a radius: a clip on a rounded box cuts along its corners rather than square.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Clip {
    /// Which axes the clip cuts.
    pub axis: ClipAxis,
    /// How round the cut's corners are.
    pub radius: ClipRadius,
    /// Pulled in from every cutting edge. What a stroked box wants: cut inside the border rather than under it, so the border stays whole and the content stops at its inner edge.
    pub inset: f32,
    /// Whether the cut stops the pointer as well as the paint.
    pub pointer: ClipPointer,
}

/// Whether a cut edge stops the pointer as well as the paint.
///
/// [`Stop`](ClipPointer::Stop) is what a viewport wants and the default: clipped away is *gone*, so a widget cut off cannot take the click that visually belongs to whatever is drawn over it. [`Through`](ClipPointer::Through) is for a clip that is only about paint — a rounded frame over a canvas, where a node dragged out past the edge has to keep following the hand, and a clip that swallowed the moves would drop it at the border.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ClipPointer {
    #[default]
    /// The pointer is stopped at the cut edge.
    Stop,
    /// The pointer passes through the cut edge; only paint is cut.
    Through,
}

/// How round a [`Clip`]'s corners are.
///
/// [`Painted`](ClipRadius::Painted) is the default because a clip on a rounded box is nearly always meant to keep what it holds inside the box's corners: a track cutting its fill, a card cutting a picture. Read on every render, so a theme, the box's own `radius:` or a caller's amendment of its paint reshapes the cut with the corner.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ClipRadius {
    /// The corner the clipped item paints, pulled in by the clip's inset so the cut stays concentric with it; square where the item paints no box.
    #[default]
    Painted,
    /// Corners of a radius the clip states.
    Fixed(BorderRadius),
}

impl Clip {
    /// The node's rect, both ways, cut along the corner the node paints.
    pub fn both() -> Self {
        Self::default()
    }

    /// Its left and right edges; whatever sits above or below is left alone.
    pub fn x() -> Self {
        Self {
            axis: ClipAxis::Horizontal,
            ..Self::default()
        }
    }

    /// Its top and bottom edges; whatever sits left or right of it is left alone.
    pub fn y() -> Self {
        Self {
            axis: ClipAxis::Vertical,
            ..Self::default()
        }
    }

    /// Cuts at `radius` whatever corner the node paints; `rounded(0.0)` cuts square.
    pub fn rounded(self, radius: impl Into<BorderRadius>) -> Self {
        Self {
            radius: ClipRadius::Fixed(radius.into()),
            ..self
        }
    }

    /// The clip with every cutting edge pulled in by `inset`, in logical pixels.
    pub fn inset(self, inset: f32) -> Self {
        Self { inset, ..self }
    }

    /// Cuts what is drawn and nothing else.
    pub fn paint_only(self) -> Self {
        Self {
            pointer: ClipPointer::Through,
            ..self
        }
    }
}

/// Which of a [`Clip`]'s own edges do the cutting.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ClipAxis {
    /// The node's rect, both ways — a viewport.
    #[default]
    Both,
    /// Its left and right edges; whatever sits above or below is left alone.
    Horizontal,
    /// Its top and bottom edges; whatever sits left or right of it is left alone.
    Vertical,
}

/// Cuts `view` to `rect`, inside the box's own element when it has one: a document clips the element the cut is opened in, and a cut opened before the box's element clipped whatever box held it. A raster target reads the element as structure only, so it draws the same either way.
fn cut_inside(view: RenderNode, rect: Rect, radius: BorderRadius) -> RenderNode {
    match view {
        RenderNode::Element { element, children } => {
            crate::element::holding(element, [RenderNode::clip(rect, radius, children)])
        }
        view => RenderNode::clip(rect, radius, [view]),
    }
}

/// Half the extent of the free axis of a one-way clip: past any window a platform hands out, and small enough to stay exact in an `f32`, so the axis bounds nothing without being an infinity the renderer has to special-case.
const UNBOUNDED: f32 = 1.0e6;

impl ClippedItem {
    /// A clip cutting to `clip`.
    ///
    /// A one-way clip is what a strip of items wants when it has to stop at its ends but not across its thickness: a tab bar or a toolbar cut where the room runs out, whose items still carry a focus ring, a badge or a shadow past the strip's own edge. CSS cannot express this — one axis set to `hidden` forces the other out of `visible` — so a row that only wanted its ends cut has to clip the overflow it meant to keep.
    pub fn new(inner: Box<dyn LayoutItem>, clip: Clip) -> Self {
        Self::following(inner, move || clip)
    }

    /// A clip that follows what `clip` reads: a [`Clip`], an `Option<Clip>` where `None` cuts nothing, or a `bool` for [`Clip::both`] or nothing.
    pub fn following<T: IntoClip>(
        inner: Box<dyn LayoutItem>,
        clip: impl Fn() -> T + 'static,
    ) -> Self {
        let node = inner.layout_node();
        let rect = track_layout(node).expect("clipped item's node not registered");
        let clip: Rc<dyn Fn() -> Option<Clip>> = Rc::new(move || clip().into_clip());
        let mut input = InputHandle::new();
        let stopping = Rc::clone(&clip);
        input.place(
            node,
            Placement::Clip(Rc::new(move || {
                Self::stopping(stopping()).map(|clip| Self::cut(rect.peek(), clip))
            })),
        );
        Self {
            inner,
            rect,
            clip,
            _input: input,
        }
    }

    fn stopping(clip: Option<Clip>) -> Option<Clip> {
        clip.filter(|clip| clip.pointer == ClipPointer::Stop)
    }

    fn corner(&self, clip: Clip) -> BorderRadius {
        match clip.radius {
            ClipRadius::Fixed(radius) => radius,
            ClipRadius::Painted => {
                let painted = self.inner.painted_radius();
                let inner = |corner: f32| (corner - clip.inset).max(0.0);
                BorderRadius {
                    top_left: inner(painted.top_left),
                    top_right: inner(painted.top_right),
                    bottom_right: inner(painted.bottom_right),
                    bottom_left: inner(painted.bottom_left),
                }
            }
        }
    }

    fn cut(rect: Rect, clip: Clip) -> Rect {
        let inset = clip.inset;
        match clip.axis {
            ClipAxis::Both => Rect::new(
                rect.x + inset,
                rect.y + inset,
                (rect.width - inset * 2.0).max(0.0),
                (rect.height - inset * 2.0).max(0.0),
            ),
            ClipAxis::Horizontal => Rect::new(
                rect.x + inset,
                -UNBOUNDED,
                (rect.width - inset * 2.0).max(0.0),
                UNBOUNDED * 2.0,
            ),
            ClipAxis::Vertical => Rect::new(
                -UNBOUNDED,
                rect.y + inset,
                UNBOUNDED * 2.0,
                (rect.height - inset * 2.0).max(0.0),
            ),
        }
    }
}

impl LayoutItem for ClippedItem {
    fn layout_node(&self) -> NodeId {
        self.inner.layout_node()
    }

    fn occludes(&self) -> bool {
        self.inner.occludes()
    }

    fn painted_radius(&self) -> BorderRadius {
        self.inner.painted_radius()
    }
}

impl Component for ClippedItem {
    fn view(&self) -> RenderNode {
        match (self.clip)() {
            Some(clip) => cut_inside(
                self.inner.view(),
                Self::cut(self.rect.get(), clip),
                self.corner(clip),
            ),
            None => self.inner.view(),
        }
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let Some(clip) = Self::stopping((self.clip)()) else {
            return self.inner.on_event(event);
        };
        let outside =
            |x: f64, y: f64| !Self::cut(self.rect.get(), clip).contains(x as f32, y as f32);
        match event {
            Event::PointerPressed { x, y, .. }
            | Event::PointerMoved { x, y, .. }
            | Event::Scrolled { x, y, .. }
                if outside(*x, *y) =>
            {
                EventResult::Ignored
            }
            _ => self.inner.on_event(event),
        }
    }

    fn debug_name(&self) -> &'static str {
        "Clipped"
    }
}

// Not recommended, so a type that is no item is told it is no `LayoutItem` rather than no `LeafWidget`, a trait it cannot see.
#[diagnostic::do_not_recommend]
impl<T: LeafWidget + Component> LayoutItem for T {
    fn layout_node(&self) -> NodeId {
        self.layout_leaf().node
    }
}

// Lets an already-boxed child pass back through `box_item`/`children!` without a second wrap, so a transpiled component composes as a `[view]` child.
impl Component for Box<dyn LayoutItem> {
    fn view(&self) -> RenderNode {
        (**self).view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        (**self).on_event(event)
    }

    fn debug_name(&self) -> &'static str {
        (**self).debug_name()
    }
}

impl LayoutItem for Box<dyn LayoutItem> {
    fn layout_node(&self) -> NodeId {
        (**self).layout_node()
    }

    fn occludes(&self) -> bool {
        (**self).occludes()
    }

    fn painted_radius(&self) -> BorderRadius {
        (**self).painted_radius()
    }
}

// `pub` so the `children!` macro can call it from any crate without naming the module.
/// Boxes a widget as a `dyn LayoutItem`, so a heterogeneous child list can hold it.
pub fn box_item(item: impl LayoutItem + 'static) -> Box<dyn LayoutItem> {
    Box::new(item)
}

pub(crate) fn register_container(
    layout_style: LayoutStyle,
    children: Vec<Box<dyn LayoutItem>>,
) -> Result<(NodeId, RwSignal<Rect>, TrackedChildren), LayoutError> {
    let child_nodes = children.iter().map(|c| c.layout_node()).collect::<Vec<_>>();
    let node = new_container(layout_style, &child_nodes)?;
    let rect = track_layout(node).expect("new_container always registers a signal");
    let children = children.into_iter().map(make_child).collect();
    Ok((node, rect, children))
}

/// Implements `LeafWidget` for a struct that has a `leaf: LayoutLeaf` field.
#[macro_export]
macro_rules! impl_leaf_widget {
    ($struct:ident) => {
        impl $crate::layout_item::LeafWidget for $struct {
            fn layout_leaf(&self) -> &$crate::layout_leaf::LayoutLeaf {
                &self.leaf
            }
        }
    };
}

#[cfg(test)]
#[path = "layout_item.test.rs"]
mod tests;

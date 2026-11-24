use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use geometry_core::{Insets, Point, Rect, Transform};
use layout_core::NodeId;
use platform_core::Event;
use reactive_core::{OwnerId, ReadSignal, RwSignal, signal};
use ui_tree::EventResult;

use crate::surface_context::HomeSurface;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum InputMode {
    #[default]
    Auto,
    Opaque,
    Transparent,
}

#[derive(Clone)]
pub(crate) enum Placement {
    Offset(Rc<dyn Fn() -> (f32, f32)>),
    Transform(Rc<dyn Fn() -> Option<Transform>>),
    Clip(Rc<dyn Fn() -> Option<Rect>>),
}

struct Answer {
    token: u64,
    rect: ReadSignal<Rect>,
}

struct Declared {
    node: NodeId,
    token: u64,
    rect: ReadSignal<Rect>,
    mode: InputMode,
}

#[derive(Clone)]
struct Gate {
    token: u64,
    inert: Option<Rc<dyn Fn() -> bool>>,
    shown: Option<Rc<dyn Fn() -> bool>>,
}

/// A hoisted subtree is drawn in surface space, so its geometry stops there.
#[derive(Clone, Copy)]
struct Link {
    token: u64,
    owner: NodeId,
    hoisted: bool,
    /// Where it falls among the links registered on this registry, which is how several contents linked to one owner are ordered.
    order: u64,
}

struct Outset {
    token: u64,
    by: Rc<dyn Fn() -> Insets>,
}

#[derive(Default)]
struct Registry {
    answers: HashMap<NodeId, Answer>,
    declared: Vec<Declared>,
    modes: HashMap<NodeId, InputMode>,
    transparent: usize,
    /// Several per node, because more than one owner can gate the same node: a box's own `inert`, and a list holding that box mounted while it leaves.
    gates: HashMap<NodeId, Vec<Gate>>,
    placements: HashMap<NodeId, Vec<(u64, Placement)>>,
    links: HashMap<NodeId, Link>,
    links_made: u64,
    /// A generation per box a tracked climb passed, bumped when the box is linked or its link withdrawn, with the owner it lives in. See [`track_link_of`].
    link_reads: HashMap<NodeId, (OwnerId, RwSignal<u64>)>,
    /// How many boxes `link_reads` may hold before the ones freed since are dropped from it.
    link_reads_sweep_at: usize,
    outsets: HashMap<NodeId, Outset>,
}

reactive_core::surface_local! {
    /// The runner activates each surface's [`InputRegionContext`] around its build/event/frame.
    slot INPUT: Registry = Registry::default();
    access with_input, with_input_ref;
    context InputRegionContext;
}

reactive_core::dropless_thread_local! {
    static NEXT_TOKEN: Cell<u64> = const { Cell::new(1) };
}

/// Node ids can be recycled by the layout runtime, so stale registrations under a reused id must be cleared first.
pub(crate) fn reset() {
    let reads = with_input(|r| std::mem::take(r).link_reads);
    for (owner, _) in reads.into_values() {
        reactive_core::dispose_owner(owner);
    }
}

/// Entries carry the handle's token, so a widget outliving a reset cannot withdraw what a newer widget registered under a recycled node id.
pub(crate) struct InputHandle {
    token: u64,
    nodes: Vec<NodeId>,
    home: HomeSurface,
}

impl InputHandle {
    pub(crate) fn new() -> Self {
        Self {
            token: NEXT_TOKEN.with(|next| next.replace(next.get() + 1)),
            nodes: Vec::new(),
            home: HomeSurface::here(),
        }
    }

    fn touch(&mut self, node: NodeId) {
        if !self.nodes.contains(&node) {
            self.nodes.push(node);
        }
    }

    pub(crate) fn answer(&mut self, node: NodeId, rect: ReadSignal<Rect>) {
        self.touch(node);
        let token = self.token;
        with_input(|r| {
            r.answers.insert(node, Answer { token, rect });
        });
    }

    pub(crate) fn declare(&mut self, node: NodeId, rect: ReadSignal<Rect>, mode: InputMode) {
        self.touch(node);
        let token = self.token;
        with_input(|r| {
            remove_declared(r, node, token);
            if mode != InputMode::Auto {
                r.transparent += usize::from(mode == InputMode::Transparent);
                r.modes.insert(node, mode);
                r.declared.push(Declared {
                    node,
                    token,
                    rect,
                    mode,
                });
            }
        });
    }

    pub(crate) fn gate(
        &mut self,
        node: NodeId,
        inert: Option<Rc<dyn Fn() -> bool>>,
        shown: Option<Rc<dyn Fn() -> bool>>,
    ) {
        self.touch(node);
        let token = self.token;
        with_input(|r| {
            let gates = r.gates.entry(node).or_default();
            gates.retain(|gate| gate.token != token);
            gates.push(Gate {
                token,
                inert,
                shown,
            });
        });
        crate::focus::reach_changed();
    }

    pub(crate) fn place(&mut self, node: NodeId, placement: Placement) {
        self.touch(node);
        let token = self.token;
        with_input(|r| {
            r.placements
                .entry(node)
                .or_default()
                .push((token, placement));
        });
    }

    pub(crate) fn outset(&mut self, node: NodeId, by: Rc<dyn Fn() -> Insets>) {
        self.touch(node);
        let token = self.token;
        with_input(|r| {
            r.outsets.insert(node, Outset { token, by });
        });
    }

    pub(crate) fn link(&mut self, node: NodeId, owner: NodeId, hoisted: bool) {
        self.touch(node);
        let token = self.token;
        with_input(|r| {
            r.links_made += 1;
            let order = r.links_made;
            r.links.insert(
                node,
                Link {
                    token,
                    owner,
                    hoisted,
                    order,
                },
            );
        });
        relinked([node]);
        crate::focus::reach_changed();
    }
}

/// What a dropping [`InputHandle`] withdrew that owns closures.
#[derive(Default)]
struct Released {
    gates: Vec<Gate>,
    placements: Vec<(u64, Placement)>,
    outsets: Vec<Outset>,
    unlinked: Vec<NodeId>,
}

impl Drop for InputHandle {
    fn drop(&mut self) {
        if self.nodes.is_empty() {
            return;
        }
        self.home.with_entered(|| {
            let token = self.token;
            let nodes = std::mem::take(&mut self.nodes);
            // Dropped once the registry is released: a placement's closure can hold the last handle on content whose own handles withdraw from this registry as they drop.
            let mut released = with_input(|r| {
                let mut released = Released::default();
                for node in nodes {
                    if r.answers.get(&node).is_some_and(|a| a.token == token) {
                        r.answers.remove(&node);
                    }
                    remove_declared(r, node, token);
                    if let Some(gates) = r.gates.get_mut(&node) {
                        released
                            .gates
                            .extend(gates.extract_if(.., |gate| gate.token == token));
                        if gates.is_empty() {
                            r.gates.remove(&node);
                        }
                    }
                    if let Some(placements) = r.placements.get_mut(&node) {
                        released
                            .placements
                            .extend(placements.extract_if(.., |(owner, _)| *owner == token));
                        if placements.is_empty() {
                            r.placements.remove(&node);
                        }
                    }
                    if r.links.get(&node).is_some_and(|l| l.token == token) {
                        r.links.remove(&node);
                        released.unlinked.push(node);
                    }
                    if r.outsets.get(&node).is_some_and(|o| o.token == token) {
                        released.outsets.extend(r.outsets.remove(&node));
                    }
                }
                released
            });
            relinked(std::mem::take(&mut released.unlinked));
            drop(released);
        });
    }
}

#[cfg(test)]
pub(crate) fn mentions(node: NodeId) -> bool {
    with_input_ref(|r| {
        r.answers.contains_key(&node)
            || r.declared.iter().any(|d| d.node == node)
            || r.gates.contains_key(&node)
            || r.placements.contains_key(&node)
            || r.links.contains_key(&node)
            || r.outsets.contains_key(&node)
    })
}

fn remove_declared(r: &mut Registry, node: NodeId, token: u64) {
    if let Some(at) = r
        .declared
        .iter()
        .position(|d| d.node == node && d.token == token)
    {
        let removed = r.declared.swap_remove(at);
        r.transparent -= usize::from(removed.mode == InputMode::Transparent);
        r.modes.remove(&node);
    }
}

fn link_of(node: NodeId) -> Option<Link> {
    with_input_ref(|r| r.links.get(&node).copied())
}

/// [`link_of`], read reactively: the caller runs again when `node` is linked or its link is withdrawn.
fn track_link_of(node: NodeId) -> Option<Link> {
    let _ = link_read(node).get();
    link_of(node)
}

/// How many boxes [`track_link_of`] keeps a generation for before it looks for freed ones to drop.
const LINK_READS_SWEEP_FLOOR: usize = 64;

/// The generation [`track_link_of`] follows for `node`, made the first time a climb tracks the box and kept until the box is freed.
fn link_read(node: NodeId) -> RwSignal<u64> {
    if let Some((_, read)) = with_input_ref(|r| r.link_reads.get(&node).copied()) {
        return read;
    }
    sweep_link_reads();
    // Owned apart from whoever asks first, which may be a view re-run and disposed long before the box is freed.
    let scope = reactive_core::root_scope();
    let read = signal(0u64);
    let owner = scope.id();
    drop(scope);
    with_input(|r| r.link_reads.insert(node, (owner, read)));
    read
}

/// Drops the generations of freed boxes once there are twice as many as the last sweep left, so tracking a box costs the same however many have come and gone.
fn sweep_link_reads() {
    if with_input_ref(|r| r.link_reads.len() < r.link_reads_sweep_at) {
        return;
    }
    let tracked: Vec<NodeId> = with_input_ref(|r| r.link_reads.keys().copied().collect());
    let freed: Vec<NodeId> = tracked
        .into_iter()
        .filter(|&node| layout_reactive::track_layout(node).is_none())
        .collect();
    let owners: Vec<OwnerId> = with_input(|r| {
        let owners = freed
            .iter()
            .filter_map(|node| r.link_reads.remove(node).map(|(owner, _)| owner))
            .collect();
        r.link_reads_sweep_at = (r.link_reads.len() * 2).max(LINK_READS_SWEEP_FLOOR);
        owners
    });
    for owner in owners {
        reactive_core::dispose_owner(owner);
    }
}

/// Tells every climb that tracked one of `nodes` that the box was linked or its link withdrawn.
fn relinked(nodes: impl IntoIterator<Item = NodeId>) {
    let reads: Vec<RwSignal<u64>> = with_input_ref(|r| {
        nodes
            .into_iter()
            .filter_map(|node| r.link_reads.get(&node).map(|(_, read)| *read))
            .collect()
    });
    for read in reads.into_iter().filter(|read| read.is_alive()) {
        read.update(|generation| *generation = generation.wrapping_add(1));
    }
}

/// Whether a climb reads the boxes above a box as they are now, or tracks them, running its caller again when one it passed is linked, hung from another parent or has its child list changed.
#[derive(Clone, Copy)]
enum Reading {
    Now,
    Tracked,
}

impl Reading {
    fn link(self, node: NodeId) -> Option<Link> {
        match self {
            Reading::Now => link_of(node),
            Reading::Tracked => track_link_of(node),
        }
    }

    fn layout_parent(self, node: NodeId) -> Option<NodeId> {
        match self {
            Reading::Now => layout_reactive::parent(node),
            Reading::Tracked => layout_reactive::track_parent(node),
        }
    }

    fn children(self, node: NodeId) -> Vec<NodeId> {
        match self {
            Reading::Now => layout_reactive::children(node),
            Reading::Tracked => layout_reactive::track_children(node),
        }
    }
}

/// The box a box was declared inside: the one a link the layout tree lacks names, a scroll's or a hoisted subtree's, or else its layout parent.
#[derive(Clone, Copy)]
enum Above {
    Linked(Link),
    Hung(NodeId),
}

impl Above {
    fn node(self) -> NodeId {
        match self {
            Above::Linked(link) => link.owner,
            Above::Hung(parent) => parent,
        }
    }
}

fn above(node: NodeId, reading: Reading) -> Option<Above> {
    match reading.link(node) {
        Some(link) => Some(Above::Linked(link)),
        None => reading.layout_parent(node).map(Above::Hung),
    }
}

fn logical_parent(node: NodeId) -> Option<NodeId> {
    above(node, Reading::Now).map(Above::node)
}

fn geometric_parent(node: NodeId) -> Option<NodeId> {
    match above(node, Reading::Now)? {
        Above::Linked(link) => (!link.hoisted).then_some(link.owner),
        Above::Hung(parent) => Some(parent),
    }
}

fn lineage_by(node: NodeId, reading: Reading) -> impl Iterator<Item = NodeId> {
    std::iter::successors(Some(node), move |&at| above(at, reading).map(Above::node))
}

/// `node` and every box it was declared inside, innermost first.
pub(crate) fn lineage(node: NodeId) -> impl Iterator<Item = NodeId> {
    lineage_by(node, Reading::Now)
}

/// [`lineage`], read reactively: the caller runs again when a box on the way up is hung from another parent, taken down, linked, or has its link withdrawn.
fn tracked_lineage(node: NodeId) -> impl Iterator<Item = NodeId> {
    lineage_by(node, Reading::Tracked)
}

fn mode_of(node: NodeId) -> InputMode {
    with_input_ref(|r| r.modes.get(&node).copied().unwrap_or_default())
}

/// Whether every gate on `node` itself lets input in. Its ancestors are [`receives_input`]'s question.
pub(crate) fn gate_admits(node: NodeId) -> bool {
    let Some(gates) = with_input_ref(|r| r.gates.get(&node).cloned()) else {
        return true;
    };
    gates.iter().all(|gate| {
        !gate.inert.as_ref().is_some_and(|inert| inert())
            && gate.shown.as_ref().is_none_or(|shown| shown())
    })
}

pub(crate) fn receives_input(node: NodeId) -> bool {
    lineage(node).all(|at| !layout_reactive::is_display_none(at) && gate_admits(at))
}

/// [`is_hidden`], read reactively: whether `node` or any box it was declared inside is out of layout flow, and the caller runs again when one of them is hidden or shown, or when a box on the way up is hung from another parent, linked, or has its link withdrawn. Climbs the links the layout tree lacks, into the scroll areas and hoisted subtrees a box sits in, as the question of whether a box takes input does.
pub fn track_hidden(node: NodeId) -> bool {
    tracked_lineage(node).any(layout_reactive::track_display_none)
}

/// Whether `node` or any box it was declared inside is out of layout flow, read now rather than tracked as [`track_hidden`] does. The only way to tell a box that is hidden from one that collapsed: a `display:none` subtree still renders, every rect in it at 0x0, so its draw commands look exactly like a layout that gave a box nothing.
pub fn is_hidden(node: NodeId) -> bool {
    lineage(node).any(layout_reactive::is_display_none)
}

pub(crate) fn is_inside(node: NodeId, ancestor: NodeId) -> bool {
    lineage(node).any(|at| at == ancestor)
}

/// Whether `node` is `ancestor` or a box declared inside it, climbing the links the layout tree lacks as [`track_document_order`] does, read reactively: the caller runs again when a box on the way up is hung from another parent, taken down, linked, or has its link withdrawn.
pub fn track_inside(node: NodeId, ancestor: NodeId) -> bool {
    tracked_lineage(node).any(|at| at == ancestor)
}

/// Where a box falls among what the box it was declared inside holds. Content linked to that box — a scroll's, an overlay's — comes before the box's own children, several linked to one box in the order their links were made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rank {
    Linked(u64),
    Child(usize),
}

/// Where `node` falls in document order: the root it hangs from, and its rank at each level below that root. A plain read, for an order taken at the moment it is asked for, as Tab's is.
pub(crate) fn document_position(node: NodeId) -> (NodeId, Vec<Rank>) {
    document_position_by(node, Reading::Now)
}

fn document_position_by(node: NodeId, reading: Reading) -> (NodeId, Vec<Rank>) {
    let mut path = Vec::new();
    let mut at = node;
    while let Some(up) = above(at, reading) {
        path.push(match up {
            Above::Linked(link) => Rank::Linked(link.order),
            Above::Hung(parent) => Rank::Child(
                reading
                    .children(parent)
                    .iter()
                    .position(|&child| child == at)
                    .expect("the layout runtime lists a child under the parent it links it to"),
            ),
        });
        at = up.node();
    }
    path.reverse();
    (at, path)
}

/// Which of `a` and `b` a reader meets first: where each is placed, which is the order Tab walks, rather than when each was built, so a branch rebuilt in the middle of a row is still in the middle. A node comes before what it holds, and content linked to a box — a scroll's, an overlay's — comes after the box and before the box's own children. `Some(Equal)` only when `a` and `b` are the same node; `None` for two nodes under different roots, which have no order between them.
///
/// Read reactively: the caller runs again when a box above either node is hung from another parent, linked, or has its link withdrawn, or the child list of one is changed, a reorder that moves no rect included.
pub fn track_document_order(a: NodeId, b: NodeId) -> Option<std::cmp::Ordering> {
    let (root_a, path_a) = document_position_by(a, Reading::Tracked);
    let (root_b, path_b) = document_position_by(b, Reading::Tracked);
    (root_a == root_b).then(|| path_a.cmp(&path_b))
}

fn placement_at(node: NodeId, index: usize) -> Option<Placement> {
    with_input_ref(|r| {
        r.placements
            .get(&node)
            .and_then(|placements| placements.get(index))
            .map(|(_, placement)| placement.clone())
    })
}

/// What a claim is shaped like once the placements above it have been applied.
///
/// Two shapes, because a claim that stayed a rectangle answers for free: an offset, a clip and a translating or scaling transform all keep a box a box, so the pointer path pays nothing for the overwhelming majority that never turned. Rotation and skew are what needs the corners — and an affine transform of a convex shape is convex, as is a clip of one, so the corners stay a convex ring however long the chain above them gets. That is what lets one point test and one decomposition answer for every claim there is.
#[derive(Clone)]
enum Shape {
    Box(Rect),
    Turned(Vec<Point>),
}

impl Shape {
    fn bounds(&self) -> Rect {
        match self {
            Shape::Box(rect) => *rect,
            Shape::Turned(corners) => hull(corners),
        }
    }

    /// Whether the shape has any area to be pointed at. A line is not drawn, however long it is.
    fn is_drawn(&self) -> bool {
        match self {
            Shape::Box(rect) => rect.width > 0.0 && rect.height > 0.0,
            Shape::Turned(corners) => sweep(corners) != 0.0,
        }
    }

    fn contains(&self, x: f32, y: f32) -> bool {
        match self {
            Shape::Box(rect) => rect.contains(x, y),
            Shape::Turned(corners) => encircles(corners, x, y),
        }
    }

    fn offset(self, dx: f32, dy: f32) -> Shape {
        match self {
            Shape::Box(rect) => {
                Shape::Box(Rect::new(rect.x + dx, rect.y + dy, rect.width, rect.height))
            }
            Shape::Turned(corners) => Shape::Turned(
                corners
                    .into_iter()
                    .map(|corner| Point::new(corner.x + dx, corner.y + dy))
                    .collect(),
            ),
        }
    }

    /// An axis-aligned matrix keeps a box a box; one that turns it hands back the corners it draws, since the bounds around those would claim four corners the box is not in.
    fn transformed(self, transform: Transform) -> Shape {
        let apply = |corner| transform.apply(corner);
        match self {
            Shape::Box(rect) if transform.b == 0.0 && transform.c == 0.0 => {
                let start = apply(Point::new(rect.x, rect.y));
                let end = apply(Point::new(rect.x + rect.width, rect.y + rect.height));
                Shape::Box(Rect::new(
                    start.x.min(end.x),
                    start.y.min(end.y),
                    (end.x - start.x).abs(),
                    (end.y - start.y).abs(),
                ))
            }
            Shape::Box(rect) => Shape::Turned(corners_of(rect).map(apply).to_vec()),
            Shape::Turned(corners) => Shape::Turned(corners.into_iter().map(apply).collect()),
        }
    }

    fn clipped(self, clip: Rect) -> Option<Shape> {
        match self {
            Shape::Box(rect) => rect.intersect(clip).map(Shape::Box),
            Shape::Turned(corners) => cut(corners, clip).map(Shape::Turned),
        }
    }

    /// The axis-aligned rects the claim is stated as, which is the only shape a region comes in.
    fn rects(self) -> Vec<Rect> {
        match self {
            Shape::Box(rect) => vec![rect],
            Shape::Turned(corners) => rows(&corners),
        }
    }
}

/// A rect's corners as a ring, clockwise from its top-left.
fn corners_of(rect: Rect) -> [Point; 4] {
    [
        Point::new(rect.x, rect.y),
        Point::new(rect.x + rect.width, rect.y),
        Point::new(rect.x + rect.width, rect.y + rect.height),
        Point::new(rect.x, rect.y + rect.height),
    ]
}

fn edges(corners: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(&from, &to)| (from, to))
}

fn hull(corners: &[Point]) -> Rect {
    let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for corner in corners {
        left = left.min(corner.x);
        top = top.min(corner.y);
        right = right.max(corner.x);
        bottom = bottom.max(corner.y);
    }
    Rect::new(left, top, right - left, bottom - top)
}

/// Twice the ring's signed area, whose sign is the winding it was built in.
fn sweep(corners: &[Point]) -> f32 {
    edges(corners)
        .map(|(from, to)| from.x * to.y - to.x * from.y)
        .sum()
}

/// Whether `(x, y)` is inside a convex ring, its boundary included.
///
/// Either winding answers: a transform with a negative determinant — a mirrored box — hands the same corners back in the opposite order.
fn encircles(corners: &[Point], x: f32, y: f32) -> bool {
    let (mut inside, mut outside) = (false, false);
    for (from, to) in edges(corners) {
        let side = (to.x - from.x) * (y - from.y) - (to.y - from.y) * (x - from.x);
        inside |= side > 0.0;
        outside |= side < 0.0;
    }
    !(inside && outside)
}

/// A convex ring cut down to the part of it inside `clip`, or `None` when no part is.
///
/// One pass per side of the clip, keeping the corners on the inside of that side and adding one wherever an edge crosses it. The ring is convex, so each side leaves it convex and the four together leave exactly the intersection.
fn cut(corners: Vec<Point>, clip: Rect) -> Option<Vec<Point>> {
    let sides = [
        (1.0, 0.0, -clip.x),
        (-1.0, 0.0, clip.x + clip.width),
        (0.0, 1.0, -clip.y),
        (0.0, -1.0, clip.y + clip.height),
    ];
    let mut ring = corners;
    for (a, b, c) in sides {
        let depth = |corner: Point| a * corner.x + b * corner.y + c;
        let mut kept = Vec::with_capacity(ring.len() + 1);
        for (from, to) in edges(&ring) {
            let (here, there) = (depth(from), depth(to));
            if here >= 0.0 {
                kept.push(from);
            }
            if (here < 0.0) != (there < 0.0) {
                let crossing = here / (here - there);
                kept.push(Point::new(
                    from.x + (to.x - from.x) * crossing,
                    from.y + (to.y - from.y) * crossing,
                ));
            }
        }
        if kept.len() < 3 {
            return None;
        }
        ring = kept;
    }
    Some(ring)
}

/// The pixel rows a turned claim is stated as.
///
/// A shape with diagonal edges has no exact decomposition into axis-aligned rects, and a row is the unit a compositor rasterizes a region in anyway. Each row spans the widest the shape is anywhere inside it, so the claim covers what is drawn rather than sitting inside it: a claim that stopped short of the drawn edge is a click falling through to whatever the surface is over.
fn rows(corners: &[Point]) -> Vec<Rect> {
    let hull = hull(corners);
    let base = hull.y + hull.height;
    let mut rows = Vec::new();
    let mut top = hull.y;
    while top < base {
        let bottom = (top.floor() + 1.0).min(base);
        // Past 2^24 an f32 cannot hold `top + 1`, and a row that does not advance would never end.
        if bottom <= top {
            break;
        }
        if let Some((left, right)) = span(corners, top, bottom) {
            rows.push(Rect::new(left, top, right - left, bottom - top));
        }
        top = bottom;
    }
    rows
}

/// How far left and right the shape reaches anywhere in the band between `top` and `bottom`.
///
/// Its edges are straight, so the extremes sit at a corner inside the band or where an edge crosses one of its two sides; nothing in between reaches further.
fn span(corners: &[Point], top: f32, bottom: f32) -> Option<(f32, f32)> {
    let (mut left, mut right) = (f32::MAX, f32::MIN);
    for (from, to) in edges(corners) {
        if (top..=bottom).contains(&from.y) {
            left = left.min(from.x);
            right = right.max(from.x);
        }
        for side in [top, bottom] {
            if (from.y < side) != (to.y < side) {
                let crossing = (side - from.y) / (to.y - from.y);
                let x = from.x + (to.x - from.x) * crossing;
                left = left.min(x);
                right = right.max(x);
            }
        }
    }
    (right > left).then_some((left, right))
}

fn place(node: NodeId, shape: Shape, clipped: bool) -> Option<Shape> {
    let mut shape = shape;
    for index in 0.. {
        let Some(placement) = placement_at(node, index) else {
            break;
        };
        shape = match placement {
            Placement::Offset(offset) => {
                let (dx, dy) = offset();
                shape.offset(dx, dy)
            }
            Placement::Transform(matrix) => match matrix() {
                Some(matrix) => shape.transformed(matrix),
                None => shape,
            },
            Placement::Clip(clip) if clipped => match clip() {
                Some(clip) => shape.clipped(clip)?,
                None => shape,
            },
            Placement::Clip(_) => shape,
        };
    }
    Some(shape)
}

fn unplace(node: NodeId, x: f32, y: f32) -> Option<(f32, f32)> {
    unplace_through(node, x, y, true)
}

fn unplace_through(node: NodeId, x: f32, y: f32, clipped: bool) -> Option<(f32, f32)> {
    let count = with_input_ref(|r| r.placements.get(&node).map_or(0, Vec::len));
    let mut point = (x, y);
    for index in (0..count).rev() {
        let Some(placement) = placement_at(node, index) else {
            continue;
        };
        point = match placement {
            Placement::Offset(offset) => {
                let (dx, dy) = offset();
                (point.0 - dx, point.1 - dy)
            }
            // A matrix that will not invert flattened the box onto a line, and no point is inside that.
            Placement::Transform(matrix) => match matrix() {
                Some(matrix) => {
                    let inverse = matrix.invert()?;
                    let local = inverse.apply(Point::new(point.0, point.1));
                    (local.x, local.y)
                }
                None => point,
            },
            Placement::Clip(clip) => match clip() {
                Some(clip) if clipped && !clip.contains(point.0, point.1) => return None,
                _ => point,
            },
        };
    }
    Some(point)
}

fn lift(node: NodeId, rect: Rect, clipped: bool) -> Option<Shape> {
    let mut shape = Shape::Box(rect);
    let mut at = Some(node);
    while let Some(current) = at {
        shape = place(current, shape, clipped)?;
        at = geometric_parent(current);
    }
    Some(shape)
}

fn drawn(node: NodeId, rect: Rect) -> Option<Shape> {
    lift(node, rect, true).filter(Shape::is_drawn)
}

pub fn visible_rect(node: NodeId) -> Option<Rect> {
    lift(node, layout_reactive::track_layout(node)?.peek(), false).map(|shape| shape.bounds())
}

/// `local`, a rect in `node`'s own coordinates, where the surface draws it: moved to where layout put the node, then through every scroll and transform above it.
pub(crate) fn surface_rect(node: NodeId, local: Rect) -> Option<Rect> {
    let laid = layout_reactive::track_layout(node)?.peek();
    let rect = Rect::new(
        laid.x + local.x,
        laid.y + local.y,
        local.width,
        local.height,
    );
    lift(node, rect, false).map(|shape| shape.bounds())
}

/// `point`, in the space `node`'s own children are laid out in, where the surface draws it: through `node`'s placements and every scroll and transform above it, unclipped.
pub(crate) fn to_surface(node: NodeId, point: (f32, f32)) -> (f32, f32) {
    let mut point = Point::new(point.0, point.1);
    let mut at = Some(node);
    while let Some(current) = at {
        for index in 0.. {
            let Some(placement) = placement_at(current, index) else {
                break;
            };
            point = match placement {
                Placement::Offset(offset) => {
                    let (dx, dy) = offset();
                    Point::new(point.x + dx, point.y + dy)
                }
                Placement::Transform(matrix) => match matrix() {
                    Some(matrix) => matrix.apply(point),
                    None => point,
                },
                Placement::Clip(_) => point,
            };
        }
        at = geometric_parent(current);
    }
    (point.x, point.y)
}

/// The inverse of [`to_surface`]: a point on the surface in the space `node`'s children are laid out in. With `clipped`, `None` where a clip above `node` hides that point; without it, `None` only where a transform flattened the space.
pub(crate) fn from_surface(node: NodeId, point: (f32, f32), clipped: bool) -> Option<(f32, f32)> {
    let chain: Vec<NodeId> =
        std::iter::successors(Some(node), |at| geometric_parent(*at)).collect();
    chain.into_iter().rev().try_fold(point, |point, at| {
        unplace_through(at, point.0, point.1, clipped)
    })
}

/// The node `node` is drawn in: where [`to_surface`] climbs to from it.
pub(crate) fn placed_in(node: NodeId) -> Option<NodeId> {
    geometric_parent(node)
}

/// How many nodes deep `node` is drawn, out to the surface: a node drawn inside another is deeper than it.
pub(crate) fn placement_depth(node: NodeId) -> usize {
    std::iter::successors(Some(node), |at| geometric_parent(*at)).count()
}

/// [`visible_rect`] grown by the node's hit outset: where the pointer finds the box, and so the target a reader and a target-size check are told about.
pub(crate) fn hit_rect(node: NodeId) -> Option<Rect> {
    let laid = layout_reactive::track_layout(node)?.peek();
    lift(node, hit_area(node, laid), false).map(|shape| shape.bounds())
}

/// The outset `node` declared with `StyledContainer::hit_outset`, read now.
pub(crate) fn outset_of(node: NodeId) -> Option<Insets> {
    let by = with_input_ref(|r| r.outsets.get(&node).map(|o| Rc::clone(&o.by)))?;
    Some(by())
}

pub(crate) fn grown(rect: Rect, by: Insets) -> Rect {
    Rect::new(
        rect.x - by.left,
        rect.y - by.top,
        (rect.width + by.left + by.right).max(0.0),
        (rect.height + by.top + by.bottom).max(0.0),
    )
}

fn hit_area(node: NodeId, laid: Rect) -> Rect {
    outset_of(node).map_or(laid, |by| grown(laid, by))
}

/// Whether `(x, y)` falls in the hit area of a `node` that declared an outset, which its parent tests before its siblings. `false` for every node that declared none.
pub(crate) fn reaches(node: NodeId, layout: Rect, x: f32, y: f32) -> bool {
    let Some(by) = outset_of(node) else {
        return false;
    };
    gate_admits(node)
        && place(node, Shape::Box(grown(layout, by)), true).is_some_and(|hit| hit.contains(x, y))
}

/// Whether `(x, y)` lands on `node` where it is drawn, or in the outset it is pointed at by, rather than merely inside the bounds around it.
pub(crate) fn pointable(node: NodeId, x: f32, y: f32) -> bool {
    layout_reactive::track_layout(node)
        .and_then(|rect| drawn(node, hit_area(node, rect.peek())))
        .is_some_and(|shape| shape.contains(x, y))
}

pub fn interactive_rects() -> Vec<Rect> {
    let answers: Vec<(NodeId, ReadSignal<Rect>)> =
        with_input_ref(|r| r.answers.iter().map(|(n, a)| (*n, a.rect)).collect());
    let declared: Vec<(NodeId, ReadSignal<Rect>, InputMode)> = with_input_ref(|r| {
        r.declared
            .iter()
            .map(|d| (d.node, d.rect, d.mode))
            .collect()
    });
    let mut region: Vec<Rect> = answers
        .into_iter()
        .filter(|(node, _)| receives_input(*node))
        .filter_map(|(node, rect)| drawn(node, hit_area(node, rect.peek())))
        .flat_map(Shape::rects)
        .collect();
    for &(node, rect, mode) in &declared {
        if mode != InputMode::Opaque || !receives_input(node) {
            continue;
        }
        let Some(outer) = drawn(node, rect.peek()) else {
            continue;
        };
        let holes = declared
            .iter()
            .filter(|(hole, _, hole_mode)| {
                *hole_mode == InputMode::Transparent
                    && pierces(*hole, node)
                    && receives_input(*hole)
            })
            .filter_map(|(hole, rect, _)| drawn(*hole, rect.peek()))
            .flat_map(Shape::rects);
        region.extend(holes.fold(outer.rects(), |pieces, hole| {
            pieces
                .into_iter()
                .flat_map(|piece| subtract(piece, hole))
                .collect()
        }));
    }
    merge(region)
}

fn pierces(hole: NodeId, ancestor: NodeId) -> bool {
    lineage(hole)
        .skip(1)
        .find(|&at| at == ancestor || mode_of(at) == InputMode::Auto)
        == Some(ancestor)
}

fn decision_below(parent: NodeId, x: f32, y: f32) -> Option<InputMode> {
    let mut decision = None;
    for index in 0.. {
        let Some((node, rect, mode)) =
            with_input_ref(|r| r.declared.get(index).map(|d| (d.node, d.rect, d.mode)))
        else {
            break;
        };
        if logical_parent(node) != Some(parent) || !gate_admits(node) {
            continue;
        }
        if !place(node, Shape::Box(rect.peek()), true).is_some_and(|drawn| drawn.contains(x, y)) {
            continue;
        }
        let Some((inner_x, inner_y)) = unplace(node, x, y) else {
            continue;
        };
        match decision_below(node, inner_x, inner_y).unwrap_or(mode) {
            InputMode::Opaque => return Some(InputMode::Opaque),
            _ => decision = Some(InputMode::Transparent),
        }
    }
    decision
}

pub(crate) fn pierced(node: NodeId, x: f32, y: f32) -> bool {
    with_input_ref(|r| r.transparent > 0)
        && decision_below(node, x, y) == Some(InputMode::Transparent)
}

pub(crate) fn covers(
    node: NodeId,
    layout: Rect,
    occludes: impl FnOnce() -> bool,
    x: f32,
    y: f32,
) -> bool {
    if !place(node, Shape::Box(layout), true).is_some_and(|drawn| drawn.contains(x, y)) {
        return false;
    }
    if !gate_admits(node) {
        return false;
    }
    let mode = mode_of(node);
    if mode == InputMode::Auto {
        return occludes();
    }
    if with_input_ref(|r| r.transparent == 0) {
        return mode == InputMode::Opaque;
    }
    let Some((inner_x, inner_y)) = unplace(node, x, y) else {
        return false;
    };
    decision_below(node, inner_x, inner_y).unwrap_or(mode) == InputMode::Opaque
}

fn subtract(from: Rect, hole: Rect) -> Vec<Rect> {
    let Some(cut) = from.intersect(hole) else {
        return vec![from];
    };
    let right = from.x + from.width;
    let bottom = from.y + from.height;
    let cut_right = cut.x + cut.width;
    let cut_bottom = cut.y + cut.height;
    [
        Rect::new(from.x, from.y, from.width, cut.y - from.y),
        Rect::new(from.x, cut_bottom, from.width, bottom - cut_bottom),
        Rect::new(from.x, cut.y, cut.x - from.x, cut.height),
        Rect::new(cut_right, cut.y, right - cut_right, cut.height),
    ]
    .into_iter()
    .filter(|piece| piece.width > 0.0 && piece.height > 0.0)
    .collect()
}

fn encloses(outer: Rect, inner: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

fn joined(a: Rect, b: Rect) -> Option<Rect> {
    if encloses(a, b) {
        return Some(a);
    }
    let stacked =
        a.x == b.x && a.width == b.width && (a.y + a.height == b.y || b.y + b.height == a.y);
    let abreast =
        a.y == b.y && a.height == b.height && (a.x + a.width == b.x || b.x + b.width == a.x);
    (stacked || abreast).then(|| a.union(b))
}

fn merge(mut rects: Vec<Rect>) -> Vec<Rect> {
    'again: loop {
        for i in 0..rects.len() {
            for j in 0..rects.len() {
                if i != j
                    && let Some(joined) = joined(rects[i], rects[j])
                {
                    rects[i] = joined;
                    rects.swap_remove(j);
                    continue 'again;
                }
            }
        }
        return rects;
    }
}

/// A move is routed as the pointer leaving, so a hover held inside the withheld subtree settles.
pub(crate) fn withhold(event: &Event, route: impl FnOnce(&Event) -> EventResult) -> EventResult {
    match event {
        Event::PointerPressed { .. }
        | Event::Scrolled { .. }
        | Event::Dropped { .. }
        | Event::KeyPressed { .. }
        | Event::KeyReleased { .. } => EventResult::Ignored,
        Event::PointerMoved { .. } => route(&Event::CursorLeft),
        Event::DragOver { .. } => route(&Event::DragLeft),
        _ => route(event),
    }
}

#[cfg(test)]
#[path = "input_region.test.rs"]
mod tests;

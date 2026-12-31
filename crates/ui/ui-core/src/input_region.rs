use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use geometry_core::{Insets, Point, Rect, Transform};
use layout_core::NodeId;
use platform_core::Event;
use reactive_core::{OwnerGuard, OwnerId, ReadSignal, RwSignal, owner_scope, signal};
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

/// The smallest a box a person operates with the pointer is found across on each axis, however small it is laid out: 24 px, the minimum target size of WCAG 2.5.8 at level AA.
pub const MIN_TARGET: f32 = 24.0;

/// How far the pointer travels from a press before the press is a drag rather than a click, for every drag a person starts with the pointer: one that resizes, reorders or moves the window. A hand never presses and lets go at quite the same point, so less than this is a click that wobbled.
pub const DRAG_THRESHOLD: f32 = 4.0;

/// The height every single-line control of `size` is drawn at — a button, a field, a select or menu trigger, a tab, a number input — so any of them stand in one row edge to edge: the theme's icon with a spacing unit either side, in whole pixels so every control snaps to the same edge, and never below [`MIN_TARGET`].
pub fn control_height(size: theme_core::ControlSize) -> f32 {
    let tokens = theme_core::use_theme_tokens();
    ((tokens.icon_size() + tokens.spacing() * 2.0) * size.scale())
        .max(MIN_TARGET)
        .round()
}

/// What a box that answers the pointer is to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Answering {
    /// It watches the pointer or holds a stretch of the surface: a hover, a cursor, the wheel, a scroll area, the content of a layer. It is found within its laid rect and any outset it declares.
    Watches,
    /// A person operates it with the pointer: a press, a stroke, a control or a link. It is also found across at least [`MIN_TARGET`] each way, centered on its laid rect.
    Operated,
}

struct Answer {
    token: u64,
    rect: ReadSignal<Rect>,
    answering: Answering,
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
    /// A generation per box a tracked climb passed, bumped when the box is linked or its link withdrawn, with the owner it lives in. See [`use_link_of`].
    link_reads: HashMap<NodeId, (OwnerId, RwSignal<u64>)>,
    /// How many boxes `link_reads` may hold before the ones freed since are dropped from it.
    link_reads_sweep_at: usize,
    outsets: HashMap<NodeId, Outset>,
    /// How many pointer dispatches into this surface are running, one inside another.
    dispatching: usize,
    /// What each point the running dispatch asks about finds by grown targets alone, in each layer it is asked in, worked out the first time a box asks and dropped when the outermost dispatch returns.
    grown: Vec<Asked>,
}

/// What a running dispatch found at one point in one layer.
struct Asked {
    layer: Option<NodeId>,
    point: (f32, f32),
    grown: Rc<Grown>,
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

    /// Registers `node` as answering the pointer within `rect`. Asked again for the same node, the box keeps the most it was said to be, so one that is operated stays operated when it also watches.
    pub(crate) fn answer(&mut self, node: NodeId, rect: ReadSignal<Rect>, answering: Answering) {
        self.touch(node);
        let token = self.token;
        with_input(|r| {
            let answering = r
                .answers
                .get(&node)
                .filter(|answer| answer.token == token)
                .map_or(answering, |answer| answer.answering.max(answering));
            r.answers.insert(
                node,
                Answer {
                    token,
                    rect,
                    answering,
                },
            );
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
fn use_link_of(node: NodeId) -> Option<Link> {
    let _ = link_read(node).get();
    link_of(node)
}

/// How many boxes [`use_link_of`] keeps a generation for before it looks for freed ones to drop.
const LINK_READS_SWEEP_FLOOR: usize = 64;

/// The generation [`use_link_of`] follows for `node`, made the first time a climb tracks the box and kept until the box is freed.
fn link_read(node: NodeId) -> RwSignal<u64> {
    if let Some((_, read)) = with_input_ref(|r| r.link_reads.get(&node).copied())
        && read.is_alive()
    {
        return read;
    }
    sweep_link_reads();
    let made_in = |scope: OwnerGuard| (scope.id(), signal(0u64));
    // Under what built the box, or apart from everything: whoever asks first may be a view re-run and disposed long before the box is freed.
    let builder = layout_reactive::node_builder(node);
    let made = match builder.filter(|&builder| reactive_core::owner_is_alive(builder)) {
        Some(builder) => reactive_core::with_owner(Some(builder), || made_in(owner_scope())),
        None => made_in(reactive_core::root_scope()),
    };
    with_input(|r| r.link_reads.insert(node, made));
    made.1
}

/// Drops the generations of freed boxes once there are twice as many as the last sweep left, so tracking a box costs the same however many have come and gone.
fn sweep_link_reads() {
    if with_input_ref(|r| r.link_reads.len() < r.link_reads_sweep_at) {
        return;
    }
    let tracked: Vec<NodeId> = with_input_ref(|r| r.link_reads.keys().copied().collect());
    let freed: Vec<NodeId> = tracked
        .into_iter()
        .filter(|&node| layout_reactive::layout_signal(node).is_none())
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
            Reading::Tracked => use_link_of(node),
        }
    }

    fn layout_parent(self, node: NodeId) -> Option<NodeId> {
        match self {
            Reading::Now => layout_reactive::parent(node),
            Reading::Tracked => layout_reactive::use_parent(node),
        }
    }

    fn children(self, node: NodeId) -> Vec<NodeId> {
        match self {
            Reading::Now => layout_reactive::children(node),
            Reading::Tracked => layout_reactive::use_children(node),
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

/// The box `node` was declared inside, read now.
pub(crate) fn logical_parent(node: NodeId) -> Option<NodeId> {
    above(node, Reading::Now).map(Above::node)
}

/// [`logical_parent`], read reactively: the caller runs again when `node` is hung from another parent, taken down, linked, or has its link withdrawn.
pub(crate) fn use_logical_parent(node: NodeId) -> Option<NodeId> {
    above(node, Reading::Tracked).map(Above::node)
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

/// `node` and every box it is drawn inside, innermost first: its [`lineage`] as far as the panel or the layer it is hoisted in, which is drawn over whatever holds it.
pub(crate) fn drawn_within(node: NodeId) -> impl Iterator<Item = NodeId> {
    std::iter::successors(Some(node), |&at| geometric_parent(at))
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
    lineage(node).all(|at| !layout_reactive::peek_display_none(at) && gate_admits(at))
}

/// [`peek_hidden`], read reactively: whether `node` or any box it was declared inside is out of layout flow, and the caller runs again when one of them is hidden or shown, or when a box on the way up is hung from another parent, linked, or has its link withdrawn. Climbs the links the layout tree lacks, into the scroll areas and hoisted subtrees a box sits in, as the question of whether a box takes input does.
pub fn use_hidden(node: NodeId) -> bool {
    tracked_lineage(node).any(layout_reactive::use_display_none)
}

/// Whether `node` or any box it was declared inside is out of layout flow, read now rather than tracked as [`use_hidden`] does.
pub fn peek_hidden(node: NodeId) -> bool {
    lineage(node).any(layout_reactive::peek_display_none)
}

pub(crate) fn is_inside(node: NodeId, ancestor: NodeId) -> bool {
    lineage(node).any(|at| at == ancestor)
}

/// Whether `node` is `ancestor` or a box declared inside it, climbing the links the layout tree lacks, into the scroll areas and hoisted subtrees a box sits in, read reactively: the caller runs again when a box on the way up is hung from another parent, taken down, linked, or has its link withdrawn.
pub fn use_inside(node: NodeId, ancestor: NodeId) -> bool {
    tracked_lineage(node).any(|at| at == ancestor)
}

/// Where a box falls among what the box it was declared inside holds. Content linked to that box — a scroll's, an overlay's — comes before the box's own children, several linked to one box in the order their links were made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rank {
    Linked(u64),
    Child(usize),
}

/// Where a node falls in document order: the root it hangs from, and its rank at each level below that root.
///
/// Ordered as a reader meets nodes: where each is placed, which is the order Tab walks, rather than when each was built, so a branch rebuilt in the middle of a row is still in the middle. A node comes before what it holds, and content linked to a box — a scroll's, an overlay's — comes after the box and before the box's own children. Two positions are equal only for the same node, and two under different roots have no order between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DocumentPosition {
    pub(crate) root: NodeId,
    pub(crate) path: Vec<Rank>,
}

impl PartialOrd for DocumentPosition {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        (self.root == other.root).then(|| self.path.cmp(&other.path))
    }
}

/// Where `node` falls in document order, a plain read, for an order taken at the moment it is asked for, as Tab's is.
pub(crate) fn document_position(node: NodeId) -> DocumentPosition {
    document_position_by(node, Reading::Now)
}

/// [`document_position`], read reactively: the caller runs again when a box above `node` is hung from another parent, linked, or has its link withdrawn, or the child list of one is changed, a reorder that moves no rect included. One read places `node` against every other node under its root, so a list sorted by it reads once per node rather than twice per comparison.
pub(crate) fn use_document_position(node: NodeId) -> DocumentPosition {
    document_position_by(node, Reading::Tracked)
}

fn document_position_by(node: NodeId, reading: Reading) -> DocumentPosition {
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
    DocumentPosition { root: at, path }
}

/// Visits `root` and every box declared inside it, in the order [`document_position`] gives them, going into a box only where `visit` answers that it should. A walk down a subtree costs its boxes once, where asking each its position costs the siblings of every box above it.
pub(crate) fn visit_inside(root: NodeId, mut visit: impl FnMut(NodeId) -> bool) {
    let mut linked: HashMap<NodeId, Vec<(u64, NodeId)>> = HashMap::new();
    with_input_ref(|r| {
        for (&node, link) in &r.links {
            linked
                .entry(link.owner)
                .or_default()
                .push((link.order, node));
        }
    });
    let mut next = vec![root];
    while let Some(at) = next.pop() {
        if !visit(at) {
            continue;
        }
        let children = layout_reactive::children(at);
        next.extend(
            children
                .into_iter()
                .rev()
                .filter(|&child| link_of(child).is_none()),
        );
        if let Some(mut contents) = linked.remove(&at) {
            contents.sort_unstable_by_key(|&(order, _)| std::cmp::Reverse(order));
            next.extend(contents.into_iter().map(|(_, node)| node));
        }
    }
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

    /// How far `(x, y)` lies from the shape: none inside it.
    fn distance(&self, x: f32, y: f32) -> f32 {
        match self {
            Shape::Box(rect) => {
                let across = (rect.x - x).max(x - (rect.x + rect.width)).max(0.0);
                let down = (rect.y - y).max(y - (rect.y + rect.height)).max(0.0);
                across.hypot(down)
            }
            Shape::Turned(corners) if encircles(corners, x, y) => 0.0,
            Shape::Turned(corners) => edges(corners)
                .map(|(from, to)| distance_to_segment(from, to, x, y))
                .fold(f32::INFINITY, f32::min),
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

fn distance_to_segment(from: Point, to: Point, x: f32, y: f32) -> f32 {
    let (along_x, along_y) = (to.x - from.x, to.y - from.y);
    let length = along_x * along_x + along_y * along_y;
    let t = if length == 0.0 {
        0.0
    } else {
        (((x - from.x) * along_x + (y - from.y) * along_y) / length).clamp(0.0, 1.0)
    };
    (x - (from.x + along_x * t)).hypot(y - (from.y + along_y * t))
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
    place_after(node, 0, shape, clipped)
}

/// [`place`] through the placements of `node` from the one at `first` on.
fn place_after(node: NodeId, first: usize, shape: Shape, clipped: bool) -> Option<Shape> {
    let mut shape = shape;
    for index in first.. {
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
    lift_after(node, 0, Shape::Box(rect), clipped)
}

/// [`lift`] for a shape the placements of `node` before the one at `first` already moved.
fn lift_after(node: NodeId, first: usize, shape: Shape, clipped: bool) -> Option<Shape> {
    let mut shape = place_after(node, first, shape, clipped)?;
    let mut at = geometric_parent(node);
    while let Some(current) = at {
        shape = place(current, shape, clipped)?;
        at = geometric_parent(current);
    }
    Some(shape)
}

fn drawn(node: NodeId, rect: Rect) -> Option<Shape> {
    lift(node, rect, true).filter(Shape::is_drawn)
}

/// [`drawn`] for an area `node` is grown to, cut to the surface it is drawn on: a point past the surface's edge never reaches its boxes, as a window hears none and a frame around a nested surface clips it and passes in only what falls inside.
fn reachable(node: NodeId, area: Rect) -> Option<Shape> {
    let surface = layout_reactive::peek_surface_size();
    drawn(node, area)?
        .clipped(Rect::new(0.0, 0.0, surface.width, surface.height))
        .filter(Shape::is_drawn)
}

/// What the surface and every clip around `node`, its own included, leave showing of `rect`, given where the surface draws it; the surface's alone for `None`.
pub(crate) fn uncut(node: Option<NodeId>, rect: Rect) -> Option<Rect> {
    let surface = layout_reactive::peek_surface_size();
    let left = rect.intersect(Rect::new(0.0, 0.0, surface.width, surface.height))?;
    cut_by(node.into_iter().flat_map(drawn_within), left)
}

/// What the clips around `node` that are not around `beside` leave showing of `rect`, given where the surface draws it: what hides the two alike says nothing of one against the other.
pub(crate) fn uncut_beside(
    node: Option<NodeId>,
    beside: Option<NodeId>,
    rect: Rect,
) -> Option<Rect> {
    let shared = |at: &NodeId| beside.into_iter().flat_map(drawn_within).any(|b| b == *at);
    let apart = node
        .into_iter()
        .flat_map(drawn_within)
        .take_while(|at| !shared(at));
    cut_by(apart, rect)
}

/// What the clips of `boxes` leave showing of `rect`, given where the surface draws it.
fn cut_by(boxes: impl Iterator<Item = NodeId>, rect: Rect) -> Option<Rect> {
    let mut left = rect;
    for at in boxes {
        for index in 0.. {
            let Some(placement) = placement_at(at, index) else {
                break;
            };
            if let Placement::Clip(clip) = placement
                && let Some(clip) = clip()
            {
                let cut = lift_after(at, index + 1, Shape::Box(clip), false)?;
                left = left.intersect(cut.bounds())?;
            }
        }
    }
    Some(left)
}

/// The bounds of `node` in surface coordinates, once every scroll and transform above it is applied, or `None` for one never laid out. No clip cuts them, so a box scrolled out of view has the bounds it would show at.
pub fn visible_rect(node: NodeId) -> Option<Rect> {
    lift(node, layout_reactive::layout_signal(node)?.peek(), false).map(|shape| shape.bounds())
}

/// `local`, a rect in `node`'s own coordinates, where the surface draws it: moved to where layout put the node, then through every scroll and transform above it.
pub(crate) fn surface_rect(node: NodeId, local: Rect) -> Option<Rect> {
    let laid = layout_reactive::layout_signal(node)?.peek();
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

/// Where the pointer finds boxes, as a reader and a target-size check are told it, each worked out against the boxes it competes with, which are read once however many boxes are asked about.
#[derive(Default)]
pub(crate) struct Targets {
    contests: RefCell<HashMap<Option<NodeId>, Rc<Contest>>>,
}

impl Targets {
    /// Where the pointer finds `node`: its [`visible_rect`], and around that as much of its grown area as it wins under the rule a press is dispatched by (see [`Grown`]), so a control crowded by its neighbors is told no larger than the pointer reaches it, and one whose growth a clip cuts off no larger than the clip leaves.
    ///
    /// What it wins need not be a rectangle. The rect told spans, on each axis, as far as the pointer keeps reaching the box along the line through the center of where it is laid out, out to the edge of its grown area, so a neighbor that takes only a corner of the area leaves the box told its full size. Only the boxes of its own layer compete with it: content an overlay or a fixed layer draws over it covers it rather than crowding it, since that content takes the pointer before the layer beneath is asked.
    pub(crate) fn hit_rect(&self, node: NodeId) -> Option<Rect> {
        let laid = layout_reactive::layout_signal(node)?.peek();
        let visible = lift(node, laid, false)?.bounds();
        let by = reach(node, laid);
        let Some(area) = (grown(laid, by) != laid)
            .then(|| reachable(node, grown(laid, by)))
            .flatten()
        else {
            return Some(visible);
        };
        let contest = self.contest(layer_of(node)).around(area.bounds());
        let won = |x: f32, y: f32| contest.winners(to_surface(node, (x, y))).contains(&node);
        let (center_x, center_y) = (laid.x + laid.width / 2.0, laid.y + laid.height / 2.0);
        let (right, bottom) = (laid.x + laid.width, laid.y + laid.height);
        let won_by = Insets::new(
            won_run(by.top, |t| won(center_x, laid.y - t)),
            won_run(by.right, |t| won(right + t, center_y)),
            won_run(by.bottom, |t| won(center_x, bottom + t)),
            won_run(by.left, |t| won(laid.x - t, center_y)),
        );
        Some(
            reachable(node, grown(laid, won_by))
                .map_or(visible, |told| visible.union(told.bounds())),
        )
    }

    fn contest(&self, layer: Option<NodeId>) -> Rc<Contest> {
        Rc::clone(
            self.contests
                .borrow_mut()
                .entry(layer)
                .or_insert_with(|| Rc::new(Contest::of(layer))),
        )
    }
}

/// How far apart [`won_run`] probes a run.
const PROBE: f32 = 0.5;
/// How finely [`won_run`] places the end of a run it finds broken.
const PRECISION: f32 = 1.0 / 256.0;

/// How far out from a box's edge, up to `limit`, the points `won` says the box wins run without a break, `won` taking how far past the edge a point lies.
fn won_run(limit: f32, won: impl Fn(f32) -> bool) -> f32 {
    // A hair inside each length, since a rect holds its near edge and not its far one: a run reaching the far edge of the grown area is still its whole length.
    let probe = |t: f32| won((t - PRECISION / 2.0).max(t / 2.0));
    let mut reached = 0.0;
    while reached < limit {
        let next = (reached + PROBE).min(limit);
        if !probe(next) {
            let mut lost = next;
            while lost - reached > PRECISION {
                let middle = (reached + lost) / 2.0;
                if probe(middle) {
                    reached = middle;
                } else {
                    lost = middle;
                }
            }
            return reached;
        }
        reached = next;
    }
    limit
}

/// The outset `node` declared with `StyledContainer::hit_outset`, read now.
fn outset_of(node: NodeId) -> Option<Insets> {
    let by = with_input_ref(|r| r.outsets.get(&node).map(|o| Rc::clone(&o.by)))?;
    Some(crate::painting::painting(node, || by()))
}

/// Whether a person operates the box `node` with the pointer.
pub(crate) fn is_operated(node: NodeId) -> bool {
    with_input_ref(|r| {
        r.answers
            .get(&node)
            .is_some_and(|answer| answer.answering == Answering::Operated)
    })
}

/// How far past each edge of `laid` the pointer finds `node`: the outset it declared, and on each axis an operated box is laid out shorter than [`MIN_TARGET`], at least half the difference on either side. A box laid out with no area is drawn nowhere, so there is nothing to grow.
fn reach(node: NodeId, laid: Rect) -> Insets {
    let declared = outset_of(node).unwrap_or_default();
    if laid.width <= 0.0 || laid.height <= 0.0 || !is_operated(node) {
        return declared;
    }
    let across = ((MIN_TARGET - laid.width) / 2.0).max(0.0);
    let down = ((MIN_TARGET - laid.height) / 2.0).max(0.0);
    Insets::new(
        declared.top.max(down),
        declared.right.max(across),
        declared.bottom.max(down),
        declared.left.max(across),
    )
}

/// `laid` grown by [`reach`]: the area the pointer finds `node` in wherever no other box takes the point first.
fn target_area(node: NodeId, laid: Rect) -> Rect {
    grown(laid, reach(node, laid))
}

/// `laid` grown by the outset `node` declared alone: a box shorter than [`MIN_TARGET`] is found across it inside the surface, and takes nothing for it from whatever is beneath the surface.
fn claimed_area(node: NodeId, laid: Rect) -> Rect {
    grown(laid, outset_of(node).unwrap_or_default())
}

fn grown(rect: Rect, by: Insets) -> Rect {
    Rect::new(
        rect.x - by.left,
        rect.y - by.top,
        (rect.width + by.left + by.right).max(0.0),
        (rect.height + by.top + by.bottom).max(0.0),
    )
}

/// The rect the point of `event` finds `node` in, `laid` being where the box is laid out in the space that point is in: the box's grown area where the point lies in it and the box wins it there (see [`Grown`]), and `laid` everywhere else. What a press, a release, a move or a drop is tested against.
pub(crate) fn target_for(node: NodeId, laid: Rect, event: &Event) -> Rect {
    let Some((x, y)) = event.point().map(|(x, y)| (x as f32, y as f32)) else {
        return laid;
    };
    if laid.contains(x, y) {
        return laid;
    }
    let area = target_area(node, laid);
    if area == laid
        || !area.contains(x, y)
        || !grown_at(layer_of(node), || to_surface(node, (x, y))).wins(node)
    {
        return laid;
    }
    area
}

/// Whether `(x, y)`, on the surface, finds `node`: on the box where it is drawn, or in the area it is grown to where it wins the point.
pub(crate) fn pointable(node: NodeId, x: f32, y: f32) -> bool {
    let Some(laid) = layout_reactive::layout_signal(node).map(|rect| rect.peek()) else {
        return false;
    };
    drawn(node, laid).is_some_and(|shape| shape.contains(x, y))
        || (target_area(node, laid) != laid && grown_at(layer_of(node), || (x, y)).wins(node))
}

/// Whether `(x, y)`, on the surface, is on `rect`, in the space `node` is laid out in, where it is drawn.
pub(crate) fn is_drawn_at(node: NodeId, rect: Rect, x: f32, y: f32) -> bool {
    drawn(node, rect).is_some_and(|shape| shape.contains(x, y))
}

/// How much nearer one grown target has to be than another to win a point over it rather than tie.
const SAME_DISTANCE: f32 = 1e-3;

/// The layer `node` is drawn in: the innermost hoisted content it was declared inside, an overlay's or a layer fixed over the page, or `None` for the surface's own tree. A layer takes the pointer before the ones beneath it are asked, so grown targets compete only within one.
fn layer_of(node: NodeId) -> Option<NodeId> {
    lineage(node).find(|&at| link_of(at).is_some_and(|link| link.hoisted))
}

/// What a point finds by grown targets alone, among the boxes of one layer.
///
/// A point inside the laid rect of a box that takes it — one a person operates, or an `input_opaque` one — is that box's, in the order boxes are stacked, and no grown area takes it; a box that only watches the pointer, as a hover, the wheel or a scroll area does, takes nothing from one. Only a point in no such rect falls to the grown areas that hold it, and the box drawn nearest to it wins; boxes drawn equally near tie, and the topmost of them is offered it first. A box's grown area still takes a point inside the boxes it is itself drawn in, since it is drawn in front of them: a disclosure mark is pressed inside the row it toggles. A grown area is clipped wherever the box is, and a box that takes no input, or is drawn nowhere, grows nothing. Boxes in another layer neither take a point from a grown area nor win one: an overlay above has the pointer first, and one that lets it through leaves the layer beneath to answer as though it were not there.
pub(crate) struct Grown {
    winners: Vec<NodeId>,
    /// The winners and every box one is drawn in: what a container hands the point to first.
    holders: HashSet<NodeId>,
}

impl Grown {
    pub(crate) fn wins(&self, node: NodeId) -> bool {
        self.winners.contains(&node)
    }

    pub(crate) fn holds(&self, node: NodeId) -> bool {
        self.holders.contains(&node)
    }
}

/// Marks a pointer dispatch into the surface entered now as running until it drops, so what a point finds by grown targets is worked out once for every box the dispatch asks about that point. It ends on the surface it started on, whichever is entered when it drops, or that surface would keep its answers past the dispatch.
pub(crate) struct Dispatching {
    home: HomeSurface,
}

pub(crate) fn dispatching() -> Dispatching {
    with_input(|r| r.dispatching += 1);
    Dispatching {
        home: HomeSurface::here(),
    }
}

impl Drop for Dispatching {
    fn drop(&mut self) {
        let done = self.home.with_entered(|| {
            with_input(|r| {
                r.dispatching = r.dispatching.saturating_sub(1);
                if r.dispatching == 0 {
                    std::mem::take(&mut r.grown)
                } else {
                    Vec::new()
                }
            })
        });
        drop(done);
    }
}

/// [`Grown`] for the point the pointer is at, `point` being where it is in the space `child` is laid out in.
pub(crate) fn grown_around(child: NodeId, point: (f32, f32)) -> Rc<Grown> {
    grown_at(layer_of(child), || match geometric_parent(child) {
        Some(parent) => to_surface(parent, point),
        None => point,
    })
}

/// [`Grown`] in `layer` for the point `surface` reads, in the surface's own coordinates: kept by a running dispatch for that layer and that point, which every box it asks about the point then shares, and worked out afresh for any other point or outside a dispatch.
fn grown_at(layer: Option<NodeId>, surface: impl FnOnce() -> (f32, f32)) -> Rc<Grown> {
    let point = surface();
    let known = with_input_ref(|r| {
        r.grown
            .iter()
            .find(|asked| asked.layer == layer && asked.point == point)
            .map(|asked| Rc::clone(&asked.grown))
    });
    if let Some(grown) = known {
        return grown;
    }
    let (x, y) = point;
    let winners = Contest::of(layer).winners((x, y));
    let holders = winners
        .iter()
        .flat_map(|&winner| std::iter::successors(Some(winner), |&at| geometric_parent(at)))
        .collect();
    let grown = Rc::new(Grown { winners, holders });
    with_input(|r| {
        if r.dispatching > 0 {
            r.grown.push(Asked {
                layer,
                point,
                grown: Rc::clone(&grown),
            });
        }
    });
    grown
}

/// The boxes of one layer that compete for a point by their grown targets, read once and asked about any number of points: what [`Grown`] is worked out from.
struct Contest {
    layer: Option<NodeId>,
    growers: Vec<Grower>,
    /// Read the first time a point falls in a grown area, which most points a dispatch asks about do not.
    claimants: OnceCell<Vec<Claimant>>,
}

/// A box whose grown area reaches past where it is laid out.
#[derive(Clone)]
struct Grower {
    node: NodeId,
    real: Shape,
    area: Shape,
}

/// A box whose own laid rect takes a point from a grown area: one a person operates, or an `input_opaque` one.
#[derive(Clone)]
struct Claimant {
    node: NodeId,
    shape: Shape,
    /// Whether it takes the point only where no transparent box inside it lets the point through.
    opaque: bool,
}

impl Contest {
    fn of(layer: Option<NodeId>) -> Self {
        let nodes: HashSet<NodeId> = with_input_ref(|r| {
            r.answers
                .iter()
                .filter(|(_, answer)| answer.answering == Answering::Operated)
                .map(|(node, _)| *node)
                .chain(r.outsets.keys().copied())
                .collect()
        });
        let growers = nodes
            .into_iter()
            .filter_map(|node| {
                let laid = layout_reactive::layout_signal(node)?.peek();
                let area = target_area(node, laid);
                if area == laid || !receives_input(node) || layer_of(node) != layer {
                    return None;
                }
                Some(Grower {
                    node,
                    real: drawn(node, laid)?,
                    area: reachable(node, area)?,
                })
            })
            .collect();
        Self {
            layer,
            growers,
            claimants: OnceCell::new(),
        }
    }

    /// Every box whose own laid rect takes a point from a grown area in this layer, where it is drawn.
    fn claimants(&self) -> &[Claimant] {
        self.claimants.get_or_init(|| {
            let claims: Vec<(NodeId, ReadSignal<Rect>, bool)> = with_input_ref(|r| {
                r.answers
                    .iter()
                    .filter(|(_, answer)| answer.answering == Answering::Operated)
                    .map(|(node, answer)| (*node, answer.rect, false))
                    .chain(
                        r.declared
                            .iter()
                            .filter(|d| d.mode == InputMode::Opaque)
                            .map(|d| (d.node, d.rect, true)),
                    )
                    .collect()
            });
            claims
                .into_iter()
                .filter(|&(node, _, _)| receives_input(node) && layer_of(node) == self.layer)
                .filter_map(|(node, rect, opaque)| {
                    Some(Claimant {
                        node,
                        shape: drawn(node, rect.peek())?,
                        opaque,
                    })
                })
                .collect()
        })
    }

    /// The contest narrowed to the boxes that reach into `region`, on the surface, which answers every point inside it as the whole contest does.
    fn around(&self, region: Rect) -> Contest {
        Contest {
            layer: self.layer,
            growers: self
                .growers
                .iter()
                .filter(|grower| grower.area.bounds().overlaps(region))
                .cloned()
                .collect(),
            claimants: OnceCell::from(
                self.claimants()
                    .iter()
                    .filter(|claimant| claimant.shape.bounds().overlaps(region))
                    .cloned()
                    .collect::<Vec<_>>(),
            ),
        }
    }

    /// The boxes the surface point `(x, y)` finds by their grown areas: of those whose grown area holds it though their laid rect does not, the ones drawn nearest it, unless a box whose own laid rect holds it takes it first.
    fn winners(&self, (x, y): (f32, f32)) -> Vec<NodeId> {
        let reaching: Vec<(NodeId, f32)> = self
            .growers
            .iter()
            .filter(|grower| !grower.real.contains(x, y) && grower.area.contains(x, y))
            .map(|grower| (grower.node, grower.real.distance(x, y)))
            .collect();
        if reaching.is_empty() {
            return Vec::new();
        }
        let claimants: Vec<NodeId> = self
            .claimants()
            .iter()
            .filter(|claimant| claimant.shape.contains(x, y))
            .filter(|claimant| !claimant.opaque || !lets_through(claimant.node, x, y))
            .map(|claimant| claimant.node)
            .collect();
        let eligible: Vec<(NodeId, f32)> = reaching
            .into_iter()
            .filter(|(node, _)| claimants.iter().all(|&claimant| is_inside(*node, claimant)))
            .collect();
        let nearest = eligible
            .iter()
            .map(|(_, distance)| *distance)
            .fold(f32::INFINITY, f32::min);
        eligible
            .into_iter()
            .filter(|(_, distance)| *distance <= nearest + SAME_DISTANCE)
            .map(|(node, _)| node)
            .collect()
    }
}

/// Whether a transparent box inside the opaque `node` lets the surface point `(x, y)` through it.
fn lets_through(node: NodeId, x: f32, y: f32) -> bool {
    from_surface(node, (x, y), true)
        .is_some_and(|(inner_x, inner_y)| pierced(node, inner_x, inner_y))
}

/// The rects of the surface that take the pointer now from what is beneath the surface, in surface coordinates: its interactive boxes as they are laid out, grown by the outset each declares and never by the minimum target, less the holes transparent boxes inside opaque ones leave.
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
        .filter_map(|(node, rect)| drawn(node, claimed_area(node, rect.peek())))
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

/// Whether a box inside `node` takes the point `at`, in the space `node` is laid out in, from it as a press there would find it: one a person operates, or an opaque one nothing pierces.
pub(crate) fn claimed_inside(node: NodeId, at: (f32, f32)) -> bool {
    let (x, y) = to_surface(node, at);
    let inside = |claim: NodeId| claim != node && is_inside(claim, node) && receives_input(claim);
    // Read first and tested outside the borrow, since where a box is drawn reads the registry again.
    let (answers, opaque) = with_input_ref(|r| {
        let answers: Vec<_> = r
            .answers
            .iter()
            .filter(|(_, answer)| answer.answering == Answering::Operated)
            .map(|(&node, answer)| (node, answer.rect))
            .collect();
        let opaque: Vec<_> = r
            .declared
            .iter()
            .filter(|d| d.mode == InputMode::Opaque)
            .map(|d| (d.node, d.rect))
            .collect();
        (answers, opaque)
    });
    let drawn_at =
        |claim: NodeId, area: Rect| drawn(claim, area).is_some_and(|shape| shape.contains(x, y));
    answers
        .into_iter()
        .any(|(claim, rect)| inside(claim) && drawn_at(claim, target_area(claim, rect.peek())))
        || opaque.into_iter().any(|(claim, rect)| {
            inside(claim)
                && drawn_at(claim, rect.peek())
                && from_surface(claim, (x, y), false).is_some_and(|(x, y)| !pierced(claim, x, y))
        })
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

/// A hover is routed as its leaving, so one held inside the withheld subtree settles.
pub(crate) fn withhold(event: &Event, route: impl FnOnce(&Event) -> EventResult) -> EventResult {
    match event {
        Event::PointerPressed { .. }
        | Event::Scrolled { .. }
        | Event::Dropped { .. }
        | Event::KeyPressed(_)
        | Event::KeyReleased { .. } => EventResult::Ignored,
        _ => route(event.leaving().as_ref().unwrap_or(event)),
    }
}

#[cfg(test)]
#[path = "input_region.test.rs"]
mod tests;

#[cfg(test)]
#[path = "input_region.target.test.rs"]
mod target_tests;

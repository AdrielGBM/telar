//! The layout runtime the widget tree drives: node rects as signals, dirty roots, and the overlay host.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use geometry_core::Rect;
use i18n_core::Direction;
use layout_core::{
    AvailableSpace, Displaced, LayoutEngine, LayoutError, LayoutStyle, MeasureFn, NodeId,
    StickyAnchor,
};
use reactive_core::{OwnerId, RwSignal, SurfaceHandle, batch, signal};
use rustc_hash::{FxHashMap, FxHashSet};

reactive_core::surface_local! {
    /// Which node each node hangs from — the tree's *shape*, kept in its own world rather than inside [`LAYOUT_RUNTIME`].
    ///
    /// It sits apart because of who has to read it and when: a measure closure runs *inside* the layout runtime's own borrow, and anything it reaches for that lives in that borrow is a re-entry. Text measured against a style its ancestors declared is exactly that reach, and the links it needs are structure, not layout state — nothing in a layout pass moves them.
    slot PARENTS: FxHashMap<NodeId, NodeId> = FxHashMap::default();
    access with_parents, with_parents_ref;
    context ParentsContext;
}

reactive_core::surface_local! {
    /// Which scroll area shows each scroll content, kept apart from [`PARENTS`] because a climb up the layout tree stops at a scroll's content, and kept apart from [`LAYOUT_RUNTIME`] for the reason [`PARENTS`] is: inheritance reads it while text is measured.
    slot SCROLL_HOSTS: FxHashMap<NodeId, NodeId> = FxHashMap::default();
    access with_scroll_hosts, with_scroll_hosts_ref;
    context ScrollHostsContext;
}

reactive_core::surface_local! {
    /// A per-surface layout tree: the taffy engine plus the node→rect-signal registry. The layout tree is a per-surface world so nodes can be created and laid out from anywhere — including reactive effects (reactive lists) that fire from an effect body. Several surfaces share one UI thread, so the runner activates each surface's [`LayoutContext`] around its build/event/frame; app code just calls the free functions, which operate on whichever surface is currently active.
    slot LAYOUT_RUNTIME: LayoutRuntime = LayoutRuntime::new();
    access with_runtime, with_runtime_ref;
    context LayoutContext;
}

/// Resets the active surface's layout runtime to a fresh, empty tree. The single-window app/preview harness calls this at construction; a multi-surface runner instead gives each surface its own [`LayoutContext`].
pub fn reset_layout_runtime() {
    with_runtime(|rt| *rt = LayoutRuntime::new());
    with_parents(|p| p.clear());
    with_scroll_hosts(|h| h.clear());
}

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Which tree the active surface's runtime holds: every fresh runtime, and so every [`reset_layout_runtime`], gets one no earlier tree had. A [`NodeId`] names a node only within one generation, since a reset restarts the ids. Whatever keeps ids past a reset checks this before freeing them, or it frees the next tree's nodes.
pub fn layout_generation() -> u64 {
    with_runtime_ref(|rt| rt.generation)
}

/// Creates a leaf node and returns it with the signal its laid-out rect is published through.
pub fn new_leaf(style: LayoutStyle) -> Result<(NodeId, RwSignal<Rect>), LayoutError> {
    let created = with_runtime(|rt| rt.new_leaf(style))?;
    note_created(created.0);
    Ok(created)
}

/// A leaf whose intrinsic size is computed by `measure` at layout time (e.g. text whose height depends on how many lines it wraps into at the resolved width).
///
/// The closure re-enters the owner that registered it, which is the third place this has to happen and the least obvious: a measure runs deep inside taffy's recursion, long after the build, with no owner stack at all. Text sized from something ambient — the region it sits in, a value its component provided — would otherwise resolve against the surface root and read whatever happened to be there. The effect flush and the event dispatch do the same thing for the same reason.
pub fn new_measured_leaf(
    style: LayoutStyle,
    mut measure: MeasureFn,
) -> Result<(NodeId, RwSignal<Rect>), LayoutError> {
    let owner = reactive_core::current_owner();
    let measure: MeasureFn =
        Box::new(move |input| reactive_core::with_owner(owner, || measure(input)));
    let created = with_runtime(|rt| rt.new_measured_leaf(style, measure))?;
    note_created(created.0);
    Ok(created)
}

/// [`new_measured_leaf`] for a leaf that draws what it measured itself, as boxes placed inside it rather than text a document lays out: its [`declared_css`] says the size it measured to, which a document has no other way to learn.
pub fn new_drawn_leaf(
    style: LayoutStyle,
    measure: MeasureFn,
) -> Result<(NodeId, RwSignal<Rect>), LayoutError> {
    let created = new_measured_leaf(style, measure)?;
    with_runtime(|rt| rt.drawn_leaves.insert(created.0));
    Ok(created)
}

/// Creates a container node holding `children`.
pub fn new_container(style: LayoutStyle, children: &[NodeId]) -> Result<NodeId, LayoutError> {
    let node = relinking(|rt| rt.new_container(style, children))?;
    note_created(node);
    Ok(node)
}

type AfterLayout = Box<dyn FnOnce()>;

reactive_core::dropless_thread_local! {
    /// Every open recording, innermost last.
    static RECORDINGS: released Vec<Recording> = const { Vec::new() };
    static AFTER_LAYOUT: released Vec<AfterLayout> = const { Vec::new() };
    static MEASURE_AGAIN: released Vec<NodeId> = const { Vec::new() };
}

/// The surface is part of a recording's claim because node ids are per-surface: a write during a build can flush an effect on another surface, and the ids that effect mints name nodes in a tree this recording cannot free.
struct Recording {
    root: Option<OwnerId>,
    surface: Option<SurfaceHandle>,
    nodes: Vec<(NodeId, Option<OwnerId>)>,
}

impl Recording {
    /// Only a node built under the recording's owner is its own: a write during a build can flush effects elsewhere in the tree, and what they create is not the build's to free.
    fn claims(&self, surface: Option<SurfaceHandle>, owner: Option<OwnerId>) -> bool {
        if surface != self.surface {
            return false;
        }
        match (self.root, owner) {
            (None, _) => true,
            (Some(root), Some(owner)) => reactive_core::owner_within(owner, root),
            (Some(_), None) => false,
        }
    }
}

fn note_created(node: NodeId) {
    let owner = reactive_core::current_owner();
    let surface = reactive_core::current_surface();
    RECORDINGS.with(|stack| {
        if let Some(innermost) = stack.borrow_mut().last_mut()
            && innermost.claims(surface, owner)
        {
            innermost.nodes.push((node, owner));
        }
    });
}

/// Starts recording the nodes created under the current owner from here on, so a build that panics or returns an error partway can free the ones nothing had attached yet — a disposed subtree only frees what hangs from its root.
pub fn record_nodes() -> NodeRecording {
    let depth = RECORDINGS.with(|stack| {
        let mut stack = stack.borrow_mut();
        stack.push(Recording {
            root: reactive_core::current_owner(),
            surface: reactive_core::current_surface(),
            nodes: Vec::new(),
        });
        stack.len() - 1
    });
    NodeRecording { depth, kept: false }
}

/// An open recording from [`record_nodes`]. Dropped without [`keep`](Self::keep), including by an unwind, it frees every node recorded since it opened, with whatever hangs from them.
#[must_use = "dropping the recording frees what it recorded"]
pub struct NodeRecording {
    depth: usize,
    kept: bool,
}

impl NodeRecording {
    /// Leaves the recorded nodes alive. The recording this one sits inside takes over the ones it would have recorded itself — built on its surface, under its owner — and no others.
    pub fn keep(mut self) {
        self.kept = true;
    }

    /// [`keep`](Self::keep), handing back the recorded nodes nothing else frees: those hanging from no node, held by none and showing in no scroll area. [`remove_node`] on each frees every node recorded, and whatever was attached beneath them since.
    pub fn keep_roots(self) -> Vec<NodeId> {
        let recorded: Vec<NodeId> = RECORDINGS.with(|stack| {
            stack
                .borrow()
                .get(self.depth)
                .map(|recording| recording.nodes.iter().map(|&(node, _)| node).collect())
                .unwrap_or_default()
        });
        self.keep();
        with_runtime_ref(|rt| {
            let held: FxHashSet<NodeId> = rt.held_roots.values().flatten().copied().collect();
            recorded
                .into_iter()
                .filter(|&node| {
                    rt.registry.contains_key(&node)
                        && !held.contains(&node)
                        && !rt.engine.is_scroll_content(node)
                        && parent(node).is_none()
                })
                .collect()
        })
    }

    fn close(&self) -> Option<Recording> {
        RECORDINGS.with(|stack| {
            let mut stack = stack.borrow_mut();
            if stack.len() <= self.depth {
                return None;
            }
            stack.drain(self.depth..).next()
        })
    }
}

impl Drop for NodeRecording {
    fn drop(&mut self) {
        let Some(recording) = self.close() else {
            return;
        };
        if self.kept {
            RECORDINGS.with(|stack| {
                if let Some(enclosing) = stack.borrow_mut().last_mut() {
                    let handed: Vec<_> = recording
                        .nodes
                        .into_iter()
                        .filter(|&(_, owner)| enclosing.claims(recording.surface, owner))
                        .collect();
                    enclosing.nodes.extend(handed);
                }
            });
            return;
        }
        if recording.nodes.is_empty() {
            return;
        }
        // A surface torn down while this was open took its tree with it, and its ids now name nodes in whichever tree is active.
        reactive_core::enter_surface_if_alive(recording.surface, || {
            for (node, _) in recording.nodes {
                remove_node(node);
            }
        });
    }
}

/// Lays out `root` against the given space and reflects the result into the signals that watch it. Collects the updates while holding the runtime borrow, then applies them in a batch *after* releasing it — a `.set()` can flush effects, and one of those may itself touch the layout runtime (a reactive list), which would re-enter the borrow.
pub fn compute_layout(
    root: NodeId,
    width: AvailableSpace,
    height: AvailableSpace,
) -> Result<(), LayoutError> {
    // Reconciled here rather than in `set_direction`, so a thread-wide flip reaches every surface without an override of its own; the size and grid are the active surface's own, reconciled on the same pass so a resize and the layout answering it agree.
    let direction = crate::direction::current_direction();
    let surface = crate::surface_size::surface_size();
    let grid = crate::grid::layout_grid();
    with_runtime(|rt| {
        rt.engine.set_direction(direction);
        rt.engine.set_surface_size(surface);
        rt.engine.set_grid(grid);
    });
    let updates = with_runtime(|rt| -> Result<Vec<Update>, LayoutError> {
        let updates = rt.compute_layout(root, width, height)?;
        let again = MEASURE_AGAIN.with(|nodes| std::mem::take(&mut *nodes.borrow_mut()));
        if again.is_empty() {
            return Ok(updates);
        }
        for node in again {
            rt.engine.mark_dirty(node).ok();
        }
        let again = rt.compute_layout(root, width, height)?;
        Ok(if again.is_empty() { updates } else { again })
    })?;
    publish(updates);
    announce_relinks();
    Ok(())
}

/// From inside a measure: lays `node` out again before the pass now running publishes, once. For a measure that learned, late in a pass, what its earlier answers in that pass had to guess.
pub fn measure_again(node: NodeId) {
    MEASURE_AGAIN.with(|nodes| nodes.borrow_mut().push(node));
}

/// Runs `f` once the layout pass now running publishes its rects, in the same batch: how a measure, which runs under the runtime's borrow where a signal set could re-enter it, hands its view something it learned.
pub fn after_layout(f: impl FnOnce() + 'static) {
    AFTER_LAYOUT.with(|queue| queue.borrow_mut().push(Box::new(f)));
}

/// Sets what `root`'s sticky nodes stick against: the part of its tree a viewport shows, in the root's own coordinates — for a scroll's content, the offset and the size of its visible window.
///
/// A scroll area calls this for its content on every scroll, and the sticky subtrees under that root are placed again for it without a layout pass. A root never given a view sticks against its own box, which does not scroll.
pub fn set_sticky_view(root: NodeId, view: Rect) {
    let updates = with_runtime(|rt| rt.set_sticky_view(root, view));
    publish(updates);
}

/// Applies what a walk collected under the runtime borrow, after it is released: a `set` can flush effects, and one of those may itself touch the layout runtime (a reactive list), which would re-enter the borrow.
fn publish(updates: Vec<Update>) {
    let learned = AFTER_LAYOUT.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
    if updates.is_empty() && learned.is_empty() {
        return;
    }
    batch(|| {
        for after in learned {
            after();
        }
        for update in updates {
            match update {
                Update::Rect(sig, rect) => {
                    if sig.peek() != rect {
                        sig.set(rect);
                    }
                }
                Update::Position(sig, at) => sig.set(at),
            }
        }
    });
}

/// How many times one [`relayout_if_dirty`] lays the tree out while each pass leaves it dirty again: room for a list to measure what it built and fill what that left room for, and a bound on a tree whose every pass changes it.
const PASSES_PER_RELAYOUT: usize = 8;

/// Every root laid out before, at the space it was laid out in, and every root standing against the surface, at the surface's size.
fn roots_to_lay_out() -> Vec<(NodeId, AvailableSpace, AvailableSpace)> {
    let surface = crate::surface_size::surface_size();
    let surface_space = (
        AvailableSpace::Definite(surface.width),
        AvailableSpace::Definite(surface.height),
    );
    with_runtime_ref(|rt| {
        rt.last_space
            .iter()
            .filter(|(node, _)| !rt.surface_roots.contains(*node))
            .map(|(&n, &(w, h))| (n, w, h))
            .chain(
                rt.surface_roots
                    .iter()
                    .map(|&n| (n, surface_space.0, surface_space.1)),
            )
            .collect()
    })
}

/// Re-lays out every root that has been computed at least once, picking up any nodes a reactive change dirtied since the last frame. Each `compute_layout` early-returns when its root is clean and the space is unchanged, so this is cheap on a still frame. The runtime calls it once per redraw (after flushing reactive effects, before rendering) so a data change deep in the tree — e.g. a reactive list adding an item — is reflected in layout without the app shell knowing about it. Node dirtiness propagates up to the root through taffy, so a dirtied list container makes its root recompute.
///
/// What a pass publishes can change the tree again — a list that builds only the rows on screen measures them and builds the rows they leave room for — so the roots are laid out again until a pass leaves none of them dirty, a bounded number of times: the frame drawn after it shows no box that was built but never placed.
///
/// A root that stands against the surface (see [`lay_out_against_surface`]) is laid out here at the surface's current size, from the first frame on, whether or not anything computed it before.
pub fn relayout_if_dirty() {
    for pass in 0..PASSES_PER_RELAYOUT {
        let roots = roots_to_lay_out();
        let due = pass == 0
            || with_runtime_ref(|rt| {
                roots.iter().any(|(root, width, height)| {
                    rt.engine.is_dirty(*root) || rt.last_space.get(root) != Some(&(*width, *height))
                })
            });
        if !due {
            break;
        }
        for (root, width, height) in roots {
            let _ = compute_layout(root, width, height);
        }
    }
    let hooks: Vec<Rc<dyn Fn()>> = with_runtime_ref(|rt| {
        rt.relayout_hooks
            .iter()
            .map(|(_, hook)| Rc::clone(hook))
            .collect()
    });
    for hook in hooks {
        hook();
    }
}

/// Runs `hook` after every [`relayout_if_dirty`] on the active surface, once that surface's own roots are laid out, until the returned handle drops.
///
/// How a surface drawn inside this one's tree keeps up: nothing else lays it out each frame, and it has to come after this surface's pass, which is what gives it its box.
pub fn on_relayout(hook: impl Fn() + 'static) -> RelayoutHook {
    let id = with_runtime(|rt| {
        let id = rt.next_relayout_hook;
        rt.next_relayout_hook += 1;
        rt.relayout_hooks.push((id, Rc::new(hook)));
        id
    });
    RelayoutHook {
        id,
        surface: reactive_core::current_surface(),
    }
}

/// A hook registered with [`on_relayout`], withdrawn from the surface it was registered on when dropped, whichever surface is active then.
#[must_use = "the hook is withdrawn as soon as this handle drops"]
pub struct RelayoutHook {
    id: u64,
    surface: Option<SurfaceHandle>,
}

impl Drop for RelayoutHook {
    fn drop(&mut self) {
        let id = self.id;
        // A surface torn down first took its hooks with it, and the world active now is not this hook's.
        reactive_core::enter_surface_if_alive(self.surface, || {
            with_runtime(|rt| rt.relayout_hooks.retain(|(hook, _)| *hook != id));
        });
    }
}

/// Makes `root` a layout root that stands against the surface: every [`relayout_if_dirty`] lays it out at the surface's size and origin, until the node is freed.
///
/// What a layer fixed over the page is laid out as. It hangs from nothing, so its rects are surface coordinates and its window-absolute positions are recorded like the main root's, and it is never taken as the overlay host, which stays the page it stands over.
pub fn lay_out_against_surface(root: NodeId) {
    with_runtime(|rt| {
        rt.surface_roots.insert(root);
    });
}

/// Frees `root`, a layout root of its own, whenever [`remove_node`] frees `holder`.
///
/// For a subtree laid out apart from the node that shows it, as a fixed layer's content is apart from the place it was declared: nothing in the layout tree links the two, so freeing the place alone would leave the content behind, still laid out by every [`relayout_if_dirty`] after whoever built it has gone.
pub fn free_with(root: NodeId, holder: NodeId) {
    with_runtime(|rt| rt.held_roots.entry(holder).or_default().push(root));
}

/// Makes `host` a scroll container showing `content`, as an `overflow: auto` box shows its children in CSS.
///
/// The content is laid out inside the host in the same pass, so the host is sized by it wherever it is sized by its content — a shrink-to-fit parent, an auto height, a `max_height` it is clamped to — and is freed with it. It is still placed apart: its rects are published in a space of its own with its top-left at the origin, the space the scroll offset indexes into, and no parent link joins it to the host, so a climb from inside it ends at the content. [`scroll_host`] answers which host shows it, for a reader that has to cross, as inheritance does.
pub fn set_scroll_content(host: NodeId, content: NodeId) -> Result<(), LayoutError> {
    relinking(|rt| {
        let before = rt.engine.children(host);
        rt.engine.set_scroll_content(host, content)?;
        for dropped in before {
            if parent(dropped) == Some(host) {
                unlink_parent(rt, dropped);
            }
        }
        unlink_parent(rt, content);
        rt.reordered.insert(host);
        rt.engine.mark_dirty(host)
    })?;
    with_scroll_hosts(|h| h.insert(content, host));
    Ok(())
}

/// The scroll area that shows `content`, a scroll's content: `None` for any other node.
pub fn scroll_host(content: NodeId) -> Option<NodeId> {
    with_scroll_hosts_ref(|h| h.get(&content).copied())
}

/// How many layout passes the active surface has run: computes that found something dirty and laid it out, not the calls that found everything clean.
pub fn layout_passes() -> u64 {
    with_runtime_ref(|rt| rt.passes)
}

/// One signal a completed layout has to move, collected under the runtime borrow and applied outside it.
enum Update {
    Rect(RwSignal<Rect>, Rect),
    /// Window-absolute top-left, for the nodes something anchors to. See `LayoutRuntime::abs_pos_signals`.
    Position(RwSignal<(f32, f32)>, (f32, f32)),
}

/// What a walk placed, as the rect writes it calls for and — when the walk ran from the window's origin — the window-absolute positions it found.
struct Placed<'a> {
    registry: &'a FxHashMap<NodeId, RwSignal<Rect>>,
    updates: Vec<Update>,
    positions: Option<Vec<(NodeId, f32, f32)>>,
}

type PlacedParts = (Vec<Update>, Option<Vec<(NodeId, f32, f32)>>);

impl<'a> Placed<'a> {
    fn new(registry: &'a FxHashMap<NodeId, RwSignal<Rect>>, root: NodeId) -> Self {
        // Only a parent-less root runs from the window origin, so only then are the walked rects window-absolute.
        let is_window_walk = with_parents_ref(|p| !p.contains_key(&root));
        Self {
            registry,
            updates: Vec::new(),
            positions: is_window_walk.then(Vec::new),
        }
    }

    fn visit(&mut self, node: NodeId, rect: Rect) -> bool {
        if let Some(sig) = self.registry.get(&node)
            && sig.peek() != rect
        {
            self.updates.push(Update::Rect(*sig, rect));
        }
        if let Some(positions) = self.positions.as_mut() {
            positions.push((node, rect.x, rect.y));
        }
        true
    }

    fn finish(self) -> PlacedParts {
        (self.updates, self.positions)
    }
}

/// The signal a node's laid-out rect is published through, or `None` if the node is gone.
pub fn track_layout(node: NodeId) -> Option<RwSignal<Rect>> {
    with_runtime(|rt| rt.track_layout(node))
}

/// The node's WINDOW-absolute rect (top-left from the top-level walk, size from its layout), or `None` if it has not been laid out under a window root yet. Unlike `track_layout`, this is correct even for a node in a sub-root computed separately (whose rect signal is root-local) — use it to anchor a hoisted overlay to a trigger, since the overlay hoists out of ancestor transforms and needs absolute coordinates.
///
/// This is the trigger's *laid-out* position. Scrolling moves content by a render transform, not by relaying it out, so a node inside a scrolled viewport appears somewhere else on screen — `ui_core::visible_rect` applies the offsets on top of this, which is what an anchored overlay wants.
pub fn absolute_rect(node: NodeId) -> Option<Rect> {
    // Both halves subscribe, which is what makes an anchored overlay follow its trigger on its own.
    let (position, size) = with_runtime(|rt| {
        let position = *rt.abs_pos.get(&node)?;
        let signal = *rt
            .abs_pos_signals
            .entry(node)
            .or_insert_with(|| reactive_core::in_surface_world(|| reactive_core::signal(position)));
        Some((signal, rt.registry.get(&node).copied()))
    })?;
    let (x, y) = position.get();
    let size = size.map(|s| s.get()).unwrap_or_default();
    Some(Rect::new(x, y, size.width, size.height))
}

/// The padding, margin, border and gap layout resolved for `node`, or `None` for a node this runtime does not own.
///
/// A plain read: it does not subscribe the caller, so it suits an inspector that samples the tree rather than a widget that must follow it.
pub fn box_model(node: NodeId) -> Option<geometry_core::BoxModel> {
    with_runtime_ref(|rt| rt.engine.box_model(node).ok())
}

/// The width `node` was laid out at before layout rounded its edges to whole pixels, or `None` for a node this runtime does not own. A plain read, like [`box_model`].
pub fn unrounded_width(node: NodeId) -> Option<f32> {
    with_runtime_ref(|rt| rt.engine.unrounded_width(node).ok())
}

/// The height `node` was laid out at before layout rounded its edges to whole pixels, or `None` for a node this runtime does not own. A plain read, like [`box_model`].
pub fn unrounded_height(node: NodeId) -> Option<f32> {
    with_runtime_ref(|rt| rt.engine.unrounded_height(node).ok())
}

/// The node `node` hangs from, or `None` at a root.
///
/// The **layout-tree** parent, which is not always the visual one: a hoisted overlay is recorded against the host it attached to, so anything walking up from inside one arrives where the markup put it rather than where the compositor draws it. That is the link a cascade has to follow — CSS inherits through the document, not through the stacking context — and it is the same one [`is_hidden`] already climbs.
pub fn parent(node: NodeId) -> Option<NodeId> {
    with_parents_ref(|p| p.get(&node).copied())
}

/// [`parent`], read reactively: the caller runs again when `node` is hung from another node or taken down from the one it hangs from.
///
/// What a reader of a node's ancestry follows, since a moved subtree changes what is above it without any node in it changing.
pub fn track_parent(node: NodeId) -> Option<NodeId> {
    let read = with_runtime(|rt| {
        *rt.parent_reads
            .entry(node)
            .or_insert_with(|| reactive_core::in_surface_world(|| signal(0u64)))
    });
    let _ = read.get();
    parent(node)
}

/// Runs `change` on the runtime, then tells whoever tracked a parent link it moved, or the CSS of a node it moved across a direction, once the runtime is no longer borrowed.
fn relinking<R>(change: impl FnOnce(&mut LayoutRuntime) -> R) -> R {
    let result = with_runtime(change);
    announce_relinks();
    result
}

fn announce_relinks() {
    let moved = with_runtime(|rt| {
        let mut moved = std::mem::take(&mut rt.relinked);
        moved.extend(
            std::mem::take(&mut rt.reordered)
                .into_iter()
                .filter_map(|node| rt.children_reads.get(&node).copied()),
        );
        moved.extend(
            rt.engine
                .take_redirected()
                .into_iter()
                .filter_map(|node| rt.css_reads.get(&node).copied()),
        );
        moved
    });
    for read in moved {
        read.update(|generation| *generation = generation.wrapping_add(1));
    }
}

/// The nodes `node` holds, in layout order, a hoisted overlay's content last among its host's; empty for a leaf or a freed node.
pub fn children(node: NodeId) -> Vec<NodeId> {
    with_runtime_ref(|rt| rt.engine.children(node))
}

/// [`children`], read reactively: the caller runs again whenever `node`'s child list changes, a reorder that keeps the same children included.
///
/// What a reader of document order follows, since moving a sibling changes where a node falls without its rect or its parent changing.
pub fn track_children(node: NodeId) -> Vec<NodeId> {
    let read = with_runtime(|rt| {
        *rt.children_reads
            .entry(node)
            .or_insert_with(|| reactive_core::in_surface_world(|| signal(0u64)))
    });
    let _ = read.get();
    children(node)
}

/// `node` and everything above it, nearest first — and it ends even when the links form a cycle.
///
/// Parent links are a map the runtime maintains, not a tree it owns, so a loop in them is reachable: an overlay attached under its own content closes one. Every climb then spins instead of answering, which costs the whole surface rather than the one node that is wrong — resolving a text's inherited style walks this on every build. Tortoise-and-hare ends the walk at the repeat, allocating nothing and costing one extra lookup per two steps, which is what lets the hot path use it.
pub fn ancestors(node: NodeId) -> Ancestors {
    Ancestors {
        cursor: Some(node),
        trail: node,
        halve: false,
    }
}

/// The iterator [`ancestors`] returns.
pub struct Ancestors {
    cursor: Option<NodeId>,
    /// Trails `cursor` at half its speed, so the two meet only inside a cycle.
    trail: NodeId,
    halve: bool,
}

impl Iterator for Ancestors {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let current = self.cursor?;
        let next = parent(current);
        if self.halve {
            self.trail = parent(self.trail).unwrap_or(self.trail);
        }
        self.halve = !self.halve;
        self.cursor = match next {
            Some(node) if node == self.trail => None,
            next => next,
        };
        Some(current)
    }
}

/// Records that `child` hangs from `parent`.
///
/// The one place a parent link is written, because the invariant every climb here depends on — that following these links from any node reaches a root — belongs to no single caller. A link that would close a cycle is refused rather than stored.
fn link_parent(rt: &mut LayoutRuntime, child: NodeId, parent: NodeId) {
    if ancestors(parent).any(|above| above == child) {
        return;
    }
    let previous = with_parents(|p| p.insert(child, parent));
    if previous != Some(parent) {
        rt.note_relinked(child);
        rt.reordered.extend(previous);
    }
    rt.reordered.insert(parent);
}

fn unlink_parent(rt: &mut LayoutRuntime, child: NodeId) -> Option<NodeId> {
    let parent = with_parents(|p| p.remove(&child))?;
    rt.note_relinked(child);
    rt.reordered.insert(parent);
    Some(parent)
}

/// Whether `node` is `ancestor` or sits anywhere beneath it.
///
/// Follows the parent links the runtime records, which is exactly as far as the layout tree reaches: a hoisted overlay is linked to the host it attached to, so the climb crosses into one — but a scroll's content is a root of its own with no link to its viewport at all, so nothing inside one is a descendant of the scroll area that shows it. What bridges that gap is the input registry, which records its own link from the content to the viewport and climbs that instead.
pub fn is_descendant_of(node: NodeId, ancestor: NodeId) -> bool {
    with_runtime(|rt| rt.is_in_subtree(node, ancestor))
}

/// Whether `node` is out of layout flow, by its own `display:none` or any ancestor's.
///
/// The climb is the point: taffy stops laying out under a hidden node, so a descendant keeps the size it had when it was last shown and looks perfectly ordinary to anyone reading its rect. Only the chain says it is gone. Follows the same parent links as [`is_descendant_of`], so it crosses into a hoisted overlay.
pub fn is_hidden(node: NodeId) -> bool {
    with_runtime(|rt| rt.is_hidden_by_display(node))
}

/// Marks every measured leaf stale unless the active surface already measured at `generation`, so the next compute sizes its content again — once per generation, however many roots and frames follow.
///
/// The generation is the caller's: whatever measures content says when its answers may have changed, and this only remembers the last one it was told. What moves it for text is the generation of the measurer the surface lays its text out with.
pub fn remeasure_since(generation: u64) {
    with_runtime(|rt| {
        if rt.measured_at != generation {
            rt.measured_at = generation;
            rt.engine.mark_measured_dirty();
        }
    });
}

/// Marks a node's layout stale, so the next compute re-runs the root it belongs to.
pub fn mark_dirty(node: NodeId) -> Result<(), LayoutError> {
    with_runtime(|rt| rt.engine.mark_dirty(node))
}

/// Replaces `node`'s layout style and dirties it, so the next pass lays it out again.
///
/// What a widget whose style is *derived* from reactive state calls when that state moves — a theme's metric tokens, today. Unlike rebuilding the widget it keeps the node, its children, and everything they hold; the engine re-resolves the new style against the current direction exactly as it would at construction.
pub fn set_layout_style(node: NodeId, style: LayoutStyle) -> Result<(), LayoutError> {
    let place = with_runtime(|rt| {
        let placement = rt.placements.get_mut(&node)?;
        placement.declared = style.clone();
        Some(Rc::clone(&placement.place))
    });
    // Laid over outside the runtime's borrow: what a caller places a node with may read text measured against the tree.
    let style = match place {
        Some(place) => laid_over(&place, style),
        None => style,
    };
    restyle(node, |rt| match rt.engine.set_style(node, style)? {
        true => rt.engine.mark_dirty(node),
        false => Ok(()),
    })
}

/// How the caller placing a node sizes and positions it, laid over whatever style the node declares for itself.
type Place = Rc<dyn Fn(LayoutStyle) -> LayoutStyle>;

/// `declared` with `place` laid over it, the caller's winning but on whether the node is in flow: it is hidden while either hides it, since a caller showing a node never means to undo what the node hides of itself.
fn laid_over(place: &Place, declared: LayoutStyle) -> LayoutStyle {
    let shown = declared.is_shown();
    let placed = place(declared);
    let both = shown && placed.is_shown();
    placed.shown(both)
}

/// A placed node: the caller's placement, and the style the node itself last declared, which every later placement is laid over.
struct Placement {
    place: Place,
    declared: LayoutStyle,
}

/// Lays `place` over the style `node` declares, now and every time the node declares another through [`set_layout_style`]: what the caller of a component says about where it sits and how large it is (`width:`, `grow:`, `self:`), over what the component says about itself, the caller's winning but where the component hides itself. Calling it again replaces the placement, laid over the style the node declared, not over the last placement.
pub fn place_layout(node: NodeId, place: Place) -> Result<(), LayoutError> {
    let declared = with_runtime(|rt| match rt.placements.get(&node) {
        Some(placement) => Some(placement.declared.clone()),
        None => rt.engine.declared_style(node).cloned(),
    })
    .ok_or_else(|| LayoutError::Engine(format!("node {node:?} no longer exists")))?;
    with_runtime(|rt| {
        rt.placements.insert(
            node,
            Placement {
                place: Rc::clone(&place),
                declared: declared.clone(),
            },
        )
    });
    let style = laid_over(&place, declared);
    restyle(node, |rt| match rt.engine.set_style(node, style)? {
        true => rt.engine.mark_dirty(node),
        false => Ok(()),
    })
}

/// Shows or hides a node in layout flow. A hidden node takes no space (and lays out none of its subtree); mark an ancestor dirty and recompute for the change to take effect. Used for responsive layouts (e.g. collapsing a sidebar on narrow windows).
pub fn set_display(node: NodeId, visible: bool) {
    restyle(node, |rt| rt.engine.set_display(node, visible))
}

/// Gives `node` and everything beneath it a writing direction of its own, in place of the surface's, or with `None` hands them back to it. Laid out anew on the next pass, and whoever read the [`declared_css`] of a box beneath it is told where that CSS changed.
pub fn set_own_direction(node: NodeId, direction: Option<Direction>) {
    relinking(|rt| {
        rt.engine.set_own_direction(node, direction);
        rt.engine.mark_dirty(node).ok();
    });
}

/// Applies `change` to `node`'s style, then tells whoever read its [`declared_css`] if that CSS is no longer what they read.
///
/// A box's rect is not enough to follow: a sticky box switched off where it was not displaced keeps its rect, and the document would go on sticking it.
fn restyle<R>(node: NodeId, change: impl FnOnce(&mut LayoutRuntime) -> R) -> R {
    let (result, moved) = with_runtime(|rt| {
        let css = rt
            .css_reads
            .get(&node)
            .map(|&read| (read, rt.engine_css(node)));
        let display = rt
            .display_reads
            .get(&node)
            .map(|&read| (read, rt.engine.is_display_none(node)));
        let result = change(rt);
        let css = css
            .filter(|(_, before)| rt.engine_css(node) != *before)
            .map(|(read, _)| read);
        let display = display
            .filter(|(_, before)| rt.engine.is_display_none(node) != *before)
            .map(|(read, _)| read);
        (result, [css, display])
    });
    for read in moved.into_iter().flatten() {
        read.update(|generation| *generation = generation.wrapping_add(1));
    }
    result
}

/// Whether `node`'s own style takes it out of layout flow.
///
/// One node rather than the chain [`is_hidden`] climbs, because only the caller knows how far up its question goes: a layer fixed over the page asks it of every box it was declared inside, scroll areas included, whose content the layout tree does not link to them.
pub fn is_display_none(node: NodeId) -> bool {
    with_runtime_ref(|rt| rt.engine.is_display_none(node))
}

/// [`is_display_none`], read reactively: the caller runs again when the node is hidden or shown.
pub fn track_display_none(node: NodeId) -> bool {
    let (hidden, read) = with_runtime_ref(|rt| {
        (
            rt.engine.is_display_none(node),
            rt.display_reads.get(&node).copied(),
        )
    });
    if let Some(read) = read {
        let _ = read.get();
    }
    hidden
}

/// Lays `node`'s children along the horizontal axis, after the node was built as a column. A reconciling list boxed inside a `row` calls this: its own node exists before it is attached, so the direction it should have cannot be known at construction.
pub fn set_container_row(node: NodeId) {
    with_runtime(|rt| rt.engine.make_flex_row(node));
    mark_dirty(node).ok();
}

/// Whether `node` sticks to the edges of the view it is seen through, which stacks it above the boxes beside it. See [`LayoutStyle::sticky`](layout_core::LayoutStyle::sticky).
pub fn is_sticky(node: NodeId) -> bool {
    with_runtime(|rt| rt.engine.is_sticky(node))
}

/// How far `node` is moved from its place in the flow by sticking to the edge of the view it is seen through, as `(dx, dy)` in its tree's own coordinates: `(0.0, 0.0)` for a box that does not stick. A box stuck to the top of a scrolled list sits among the rows by where this takes it back to, not by where it shows.
pub fn sticky_displacement(node: NodeId) -> (f32, f32) {
    with_runtime(|rt| {
        rt.engine
            .is_sticky(node)
            .then(|| rt.sticky_displacements.get(&node).copied())
            .flatten()
            .unwrap_or_default()
    })
}

/// Whether `node` is a flex row (main axis horizontal). A transparent `for … gap:N` fragment reads its host container's axis to know which edge the per-item gap margin sits on.
pub fn container_is_row(node: NodeId) -> bool {
    with_runtime(|rt| rt.engine.is_row(node))
}

/// Sets `node`'s leading main-axis margin (`left` for a row host, `top` for a column) to `px` — the primitive a transparent `for … gap:N` uses to space its items without a container of its own. Marks the node dirty.
pub fn set_leading_margin(node: NodeId, is_row: bool, px: f32) {
    with_runtime(|rt| rt.engine.set_leading_margin(node, is_row, px))
}

/// Keeps `width` beside the content of the scroll container `host` for its vertical bar, marking it dirty when that changes. See [`LayoutEngine::set_scroll_gutter`](layout_core::LayoutEngine::set_scroll_gutter).
pub fn set_scroll_gutter(host: NodeId, width: f32) {
    with_runtime(|rt| rt.engine.set_scroll_gutter(host, width))
}

/// Lays `node` out at `fraction` of the height it takes, what it holds laid out whole inside it and cut off past it, or as tall as it takes again with `None`: a box opening or shutting over a few frames. See [`LayoutEngine::set_height_share`](layout_core::LayoutEngine::set_height_share).
pub fn set_height_share(node: NodeId, fraction: Option<f32>) {
    restyle(node, |rt| rt.engine.set_height_share(node, fraction))
}

/// Sets `node`'s minimum height to `px` after the initial layout (dirtying it, which propagates up), so a content-measured leaf grows to at least `px` even when its content is shorter. A scrolling editor uses it to fill its viewport so a click anywhere in the empty area — not just over the text — lands on the leaf.
pub fn set_min_height(node: NodeId, px: f32) {
    with_runtime(|rt| rt.engine.set_min_height(node, Some(px)))
}

/// Replaces `parent`'s children with `children`, in order, marking `parent` dirty. Operates on the thread-local runtime; `parent` must be a container already registered in the runtime. An overlay's content [attached](attach_overlay) to `parent` is not one of the children this sets: it stays, after them, until it is detached.
pub fn set_children(parent: NodeId, children: &[NodeId]) -> Result<(), LayoutError> {
    relinking(|rt| rt.set_children(parent, children))
}

/// Takes `node` out of the node that holds it, leaving it and everything beneath it alive: a root of its own until [`set_children`] hangs it somewhere else.
///
/// What moving a built subtree needs between two parents. [`set_children`] on the new parent already takes a child from its old one, but a subtree with nowhere to go yet has to leave a parent that is about to be freed, or [`remove_node`] on that parent frees the subtree with it. A node that hangs from nothing is left as it is.
pub fn detach_node(node: NodeId) {
    relinking(|rt| {
        let Some(parent) = unlink_parent(rt, node) else {
            return;
        };
        if rt.engine.children(parent).contains(&node) {
            rt.engine.remove_child(parent, node).ok();
            rt.engine.mark_dirty(parent).ok();
        }
    });
}

/// Frees `node` and every node beneath it, with their rect signals and bookkeeping. The caller must have removed it from its parent's child list (via [`set_children`]) first; a node already freed is skipped.
pub fn remove_node(node: NodeId) {
    relinking(|rt| rt.remove_node(node))
}

/// How many layout nodes the active surface's runtime holds. What a test watches to see a disposal free every node it should.
pub fn live_node_count() -> usize {
    with_runtime_ref(|rt| rt.engine.node_count())
}

/// The area an overlay may occupy: the laid-out rect of the host its content is attached to, which is the window (or the surface) it will be composed into.
///
/// What a panel needs to stay on screen. Without it an anchored bubble is placed from its trigger alone and runs off whichever edge the trigger happens to be near — which is not a rare case but the common one, a tooltip on the rightmost button of a toolbar.
pub fn overlay_viewport() -> Option<geometry_core::Rect> {
    with_runtime(|rt| {
        let host = rt.overlay_host.node()?;
        rt.engine.layout(host).ok()
    })
}

/// Pins the overlay host to `node` — the app's window-spanning root — so overlays always fill the viewport even when the app computes several independent layout roots (e.g. a shell with a separate sidebar root computed after the main one, which the auto-detection would otherwise pick as the host). Call it each relayout with the current main root (it survives hot-reload rebuilds, which mint a new root node). Once pinned, auto-detection no longer overrides the host. Content waiting for a host is attached to it at once.
pub fn set_overlay_host(node: NodeId) {
    relinking(|rt| {
        rt.overlay_host.pin(node);
        rt.attach_waiting_overlays();
    });
}

/// Attaches `node` (an overlay's out-of-flow content) as an extra child of the current layout host — the top-level root computed against the window — so it fills the viewport regardless of where the `overlay` was declared in the tree. The host is marked dirty so the next frame lays the overlay out.
///
/// With no host yet — an overlay open while its tree is still being built, before the surface's first layout pass — the content waits and is attached as soon as a host is detected or pinned. Returns `false` only when the content is refused, because the host sits inside it.
pub fn attach_overlay(node: NodeId) -> bool {
    relinking(|rt| match rt.overlay_host.node() {
        Some(host) => rt.attach_to_host(host, node),
        None => {
            rt.overlay_host.wait(node);
            true
        }
    })
}

/// Detaches an overlay's content from the layout host (inverse of [`attach_overlay`]), or withdraws it while it still waits for one; the caller frees it afterwards with [`remove_node`]. A no-op if the host is gone.
pub fn detach_overlay(node: NodeId) {
    relinking(|rt| {
        rt.overlay_host.withdraw(node);
        // The host the overlay actually attached to, recorded at attach — not the current one: auto-detection may have moved the host to another root since, and taffy panics if `node` is not a child of what it is removed from.
        if let Some(host) = unlink_parent(rt, node) {
            rt.engine.remove_child(host, node).ok();
            rt.engine.mark_dirty(host).ok();
        }
    });
}

/// The layout root overlays attach their out-of-flow content to, so an overlay fills the viewport regardless of where it is declared.
///
/// One type rather than a node beside a flag, because the two are one rule: who the host is, and when auto-detection is still allowed to say. Split apart, the rule lived in [`Self::offer`]'s caller and nothing tied it to the flag it reads.
#[derive(Default)]
struct OverlayHost {
    node: Option<NodeId>,
    /// Pinned by the app, so auto-detection must not override it. An app with several independent roots needs this: the window-spanning root is the host, not whichever root happened to be computed last.
    pinned: bool,
    /// Content attached while there was no host, in the order it arrived. A tree is built before its surface's first layout pass, so an overlay open from the start would otherwise have nowhere to attach to.
    waiting: Vec<NodeId>,
    /// Content hanging from a host, whichever host it was. The host's own children are set by whoever built it, and a list set there knows nothing of these: a root with an `if` in it is the host of what that `if` opens, and its next list would drop it.
    carried: FxHashSet<NodeId>,
}

impl OverlayHost {
    /// The node overlays attach to, or `None` before any root has been computed.
    fn node(&self) -> Option<NodeId> {
        self.node
    }

    /// Pins the host to `node`, so auto-detection no longer overrides it.
    fn pin(&mut self, node: NodeId) {
        self.node = Some(node);
        self.pinned = true;
    }

    /// Offers `root` as the host for the compute about to run, taking it only when the rule allows.
    ///
    /// A top-level root computed against the window is the overlay host, refreshed each compute so it stays current across a hot-reload rebuild. A definite height marks the surface root; a sub-root laid out for its intrinsic height must not become the host, or an overlay declared inside it would attach to that root and be torn down with it.
    ///
    /// `is_top_level` is a closure so the parent map is only borrowed once the cheaper terms have already agreed.
    fn offer(&mut self, root: NodeId, height: AvailableSpace, is_top_level: impl FnOnce() -> bool) {
        if !self.pinned && matches!(height, AvailableSpace::Definite(_)) && is_top_level() {
            self.node = Some(root);
        }
    }

    fn wait(&mut self, content: NodeId) {
        self.waiting.push(content);
    }

    fn withdraw(&mut self, content: NodeId) {
        self.waiting.retain(|&waiting| waiting != content);
        self.carried.remove(&content);
    }

    fn carry(&mut self, content: NodeId) {
        self.carried.insert(content);
    }

    /// `parent`'s new child list `children`, with the content `before` shows it carrying kept at the end.
    fn keeping_carried(&self, before: &[NodeId], children: &[NodeId]) -> Vec<NodeId> {
        let kept = before
            .iter()
            .filter(|&child| self.carried.contains(child) && !children.contains(child));
        children.iter().chain(kept).copied().collect()
    }

    /// Lets go of whatever `freed` names. A freed host is forgotten rather than kept, since taffy hands its id back out: an overlay opened while the next tree builds waits for that tree's root instead of attaching to a stale id.
    fn forget(&mut self, freed: &FxHashSet<NodeId>) {
        self.waiting.retain(|waiting| !freed.contains(waiting));
        self.carried.retain(|carried| !freed.contains(carried));
        if self.node.is_some_and(|host| freed.contains(&host)) {
            self.node = None;
            self.pinned = false;
        }
    }
}

struct LayoutRuntime {
    engine: LayoutEngine,
    /// What the caller placing each placed node lays over the style it declares, and that declared style, so a node that declares another keeps the caller's placement: see [`place_layout`].
    placements: FxHashMap<NodeId, Placement>,
    generation: u64,
    registry: FxHashMap<NodeId, RwSignal<Rect>>,
    // So `compute_layout` can re-run when only the space changed.
    last_space: FxHashMap<NodeId, (AvailableSpace, AvailableSpace)>,
    // Whether each compute-root was authored with an auto width and height, captured on its first compute, before filling the space pins them.
    root_auto: FxHashMap<NodeId, (bool, bool)>,
    overlay_host: OverlayHost,
    // Captured during the top-level root's walk, which runs from the window origin. Node rect signals stay root-local, so this map is the one place with window-absolute positions — which is what lets `absolute_rect` anchor a hoisted overlay to a trigger in a sub-root.
    abs_pos: FxHashMap<NodeId, (f32, f32)>,
    /// The observable half of `abs_pos`, minted on first `absolute_rect` and never eagerly.
    ///
    /// Lazy is a constraint, not a preference: `new_leaf` already creates a rect signal per node, so minting a second one per node would double the reactive arena and its subscription bookkeeping for a value almost nothing reads. Absolute position is what a hoisted overlay anchors to — a handful of nodes.
    abs_pos_signals: FxHashMap<NodeId, RwSignal<(f32, f32)>>,
    /// How many times the engine has laid anything out, for [`layout_passes`].
    passes: u64,
    /// The measurement generation its measured leaves were last sized at. See [`remeasure_since`].
    measured_at: u64,
    /// What each root's sticky nodes stick against, for the roots something has said it for. See [`set_sticky_view`].
    sticky_views: FxHashMap<NodeId, Rect>,
    /// The outermost sticky nodes each root's last walk met, so a new view places only their subtrees again.
    sticky_anchors: FxHashMap<NodeId, Vec<StickyAnchor>>,
    /// How far the last walk moved each sticky node from its place in the flow. See [`sticky_displacement`].
    sticky_displacements: FxHashMap<NodeId, (f32, f32)>,
    /// The roots laid out against the surface. See [`lay_out_against_surface`].
    surface_roots: FxHashSet<NodeId>,
    /// The measured leaves that draw their content themselves, which a document cannot measure and has to be told the size of: see [`declared_css`].
    drawn_leaves: FxHashSet<NodeId>,
    /// The roots each node frees along with itself. See [`free_with`].
    held_roots: FxHashMap<NodeId, Vec<NodeId>>,
    /// What runs after each [`relayout_if_dirty`], keyed by the handle that withdraws it. See [`on_relayout`].
    relayout_hooks: Vec<(u64, Rc<dyn Fn()>)>,
    next_relayout_hook: u64,
    /// A generation per node whose [`declared_css`] something read, bumped by [`restyle`] when that CSS changes. Minted on first read, like `abs_pos_signals`: only a document backend reads it.
    css_reads: FxHashMap<NodeId, RwSignal<u64>>,
    /// A generation per node, bumped by [`restyle`] when the node is hidden or shown. Made with the node rather than on first read, as every box that draws tracks its own display. See [`track_display_none`].
    display_reads: FxHashMap<NodeId, RwSignal<u64>>,
    /// A generation per node whose parent something tracked, bumped when the node is hung somewhere else or taken down. See [`track_parent`].
    parent_reads: FxHashMap<NodeId, RwSignal<u64>>,
    /// A generation per node whose child list something tracked, bumped when that list changes, a reorder included. See [`track_children`].
    children_reads: FxHashMap<NodeId, RwSignal<u64>>,
    /// The tracked links a change moved, announced once the runtime is no longer borrowed. See [`relinking`].
    relinked: Vec<RwSignal<u64>>,
    /// The nodes whose child list a change moved, announced with `relinked`; a set, since one reorder relinks many children under the same parent.
    reordered: FxHashSet<NodeId>,
    // Guards against a recursive `compute()`: an effect that reads a layout signal and calls `compute_layout`.
    #[cfg(debug_assertions)]
    is_computing: bool,
}

impl LayoutRuntime {
    fn new() -> Self {
        Self {
            engine: LayoutEngine::new(),
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            placements: FxHashMap::default(),
            registry: FxHashMap::default(),
            last_space: FxHashMap::default(),
            root_auto: FxHashMap::default(),
            overlay_host: OverlayHost::default(),
            abs_pos: FxHashMap::default(),
            abs_pos_signals: FxHashMap::default(),
            passes: 0,
            measured_at: 0,
            sticky_views: FxHashMap::default(),
            sticky_anchors: FxHashMap::default(),
            sticky_displacements: FxHashMap::default(),
            surface_roots: FxHashSet::default(),
            drawn_leaves: FxHashSet::default(),
            held_roots: FxHashMap::default(),
            relayout_hooks: Vec::new(),
            next_relayout_hook: 0,
            css_reads: FxHashMap::default(),
            display_reads: FxHashMap::default(),
            parent_reads: FxHashMap::default(),
            children_reads: FxHashMap::default(),
            relinked: Vec::new(),
            reordered: FxHashSet::default(),
            #[cfg(debug_assertions)]
            is_computing: false,
        }
    }

    /// `node`'s declared CSS against the direction, surface and grid the engine last resolved with, which reads no signal.
    fn engine_css(&self, node: NodeId) -> Option<layout_core::Css> {
        self.engine
            .declared_style(node)
            .map(|style| {
                style.to_css(
                    self.engine.direction_at(node),
                    self.engine.surface_size(),
                    self.engine.grid(),
                )
            })
            .map(|css| self.height_share_css(node, css))
    }

    /// `css` held at the height layout gave `node`, while it is laid out at a share of the height it takes.
    fn height_share_css(&self, node: NodeId, css: layout_core::Css) -> layout_core::Css {
        match self.engine.height_share(node) {
            Some(_) => css.cut_to(self.engine.layout(node).map_or(0.0, |rect| rect.height)),
            None => css,
        }
    }

    /// The signals a node is made with, under the owner making it, so they are freed with what built the node: its rect, and the generation its display is tracked by.
    fn register(&mut self, node: NodeId) -> RwSignal<Rect> {
        let rect = signal(Rect::default());
        self.registry.insert(node, rect);
        self.display_reads.insert(node, signal(0u64));
        rect
    }

    pub(crate) fn new_leaf(
        &mut self,
        style: LayoutStyle,
    ) -> Result<(NodeId, RwSignal<Rect>), LayoutError> {
        let node = self.engine.new_leaf(style)?;
        Ok((node, self.register(node)))
    }

    pub(crate) fn new_measured_leaf(
        &mut self,
        style: LayoutStyle,
        measure: MeasureFn,
    ) -> Result<(NodeId, RwSignal<Rect>), LayoutError> {
        let node = self.engine.new_measured_leaf(style, measure)?;
        Ok((node, self.register(node)))
    }

    pub(crate) fn new_container(
        &mut self,
        style: LayoutStyle,
        children: &[NodeId],
    ) -> Result<NodeId, LayoutError> {
        let node = self.engine.new_container(style, children)?;
        self.register(node);
        for &child in children {
            link_parent(self, child, node);
        }
        Ok(node)
    }

    fn compute_layout(
        &mut self,
        root: NodeId,
        width: AvailableSpace,
        height: AvailableSpace,
    ) -> Result<Vec<Update>, LayoutError> {
        let stands_on_surface = self.surface_roots.contains(&root);
        self.overlay_host.offer(root, height, || {
            !stands_on_surface && with_parents_ref(|parents| !parents.contains_key(&root))
        });
        self.attach_waiting_overlays();
        // A changed available space must re-run layout even when the node is clean.
        let is_space_changed = self.last_space.get(&root) != Some(&(width, height));
        if is_space_changed {
            self.engine.mark_dirty(root).ok();
            self.last_space.insert(root, (width, height));
        } else if !self.engine.is_dirty(root) {
            return Ok(Vec::new());
        }
        // A layout root fills the definite space it is computed in, so an auto width or height becomes that space.
        let (width_auto, height_auto) = match self.root_auto.get(&root).copied() {
            Some(v) => v,
            None => {
                let v = self.engine.is_size_auto(root);
                self.root_auto.insert(root, v);
                v
            }
        };
        let mut did_fill_root = false;
        if width_auto {
            let w = match width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            };
            self.engine.set_width(root, w);
            did_fill_root = true;
        }
        if height_auto {
            let h = match height {
                AvailableSpace::Definite(h) => Some(h),
                _ => None,
            };
            self.engine.set_height(root, h);
            did_fill_root = true;
        }
        if did_fill_root {
            self.engine.mark_dirty(root).ok();
        }
        // Clean here only when the root was freed: nothing above can dirty a node that is gone.
        if !self.engine.is_dirty(root) {
            return Ok(Vec::new());
        }
        #[cfg(debug_assertions)]
        {
            assert!(
                !self.is_computing,
                "[rsx layout] cycle detected: compute_layout() called recursively. \
                 An effect is reading a layout signal and then calling compute_layout() again inside its body. \
                 This causes an infinite re-layout loop (capped by MAX_FLUSH_ITERATIONS). \
                 Move style mutations outside of layout-observing effects."
            );
            self.is_computing = true;
        }
        self.engine.compute_layout(root, width, height)?;
        self.passes += 1;
        let placed = self.place(root);
        #[cfg(debug_assertions)]
        {
            self.is_computing = false;
        }
        placed
    }

    /// The rect writes for where the last pass put `root`'s nodes, and the nodes of every scroll content it shows, each content walked as a root of its own.
    fn place(&mut self, root: NodeId) -> Result<Vec<Update>, LayoutError> {
        let mut updates = Vec::new();
        let mut roots = vec![root];
        while let Some(at) = roots.pop() {
            let view = match self.sticky_views.get(&at) {
                Some(view) => Ok(*view),
                None => self.engine.root_rect(at),
            };
            let mut placed = Placed::new(&self.registry, at);
            let walked = view.and_then(|view| {
                self.engine
                    .walk_moved(at, view, &mut |node, rect| placed.visit(node, rect))
            });
            let placed = placed.finish();
            let walked = walked?;
            self.note_displaced(&walked.displaced);
            if walked.anchors.is_empty() {
                self.sticky_anchors.remove(&at);
            } else {
                self.sticky_anchors.insert(at, walked.anchors);
            }
            updates.extend(self.settle(placed));
            roots.extend(walked.scroll_contents);
        }
        Ok(updates)
    }

    fn attach_to_host(&mut self, host: NodeId, content: NodeId) -> bool {
        // A host sitting inside the content it would carry closes a parent cycle, and no root is reachable from it.
        if ancestors(host).any(|above| above == content) {
            return false;
        }
        if self.engine.add_child(host, content).is_err() {
            return false;
        }
        link_parent(self, content, host);
        self.overlay_host.carry(content);
        self.engine.mark_dirty(host).ok();
        true
    }

    fn attach_waiting_overlays(&mut self) {
        let Some(host) = self.overlay_host.node() else {
            return;
        };
        for content in std::mem::take(&mut self.overlay_host.waiting) {
            self.attach_to_host(host, content);
        }
    }

    /// Places `root`'s sticky subtrees again for a new view, from the layout it already has.
    fn set_sticky_view(&mut self, root: NodeId, view: Rect) -> Vec<Update> {
        if self.sticky_views.insert(root, view) == Some(view) {
            return Vec::new();
        }
        let Some(anchors) = self.sticky_anchors.get(&root) else {
            return Vec::new();
        };
        let mut placed = Placed::new(&self.registry, root);
        let mut displaced = Vec::new();
        for anchor in anchors {
            // An anchor whose node has gone since the walk that found it has nothing left to place.
            if let Ok(moved) = self
                .engine
                .walk_anchor(anchor, view, &mut |node, rect| placed.visit(node, rect))
            {
                displaced.extend(moved);
            }
        }
        let placed = placed.finish();
        self.note_displaced(&displaced);
        self.settle(placed)
    }

    fn note_displaced(&mut self, displaced: &[Displaced]) {
        self.sticky_displacements
            .extend(displaced.iter().map(|moved| (moved.node, moved.by)));
    }

    /// The signal writes a walk calls for, recording the window-absolute positions it found on the way.
    fn settle(&mut self, (mut updates, positions): PlacedParts) -> Vec<Update> {
        for (node, x, y) in positions.into_iter().flatten() {
            self.abs_pos.insert(node, (x, y));
            // Only where somebody asked: a node nobody anchors to has no signal and never gets one.
            if let Some(sig) = self.abs_pos_signals.get(&node)
                && sig.peek() != (x, y)
            {
                updates.push(Update::Position(*sig, (x, y)));
            }
        }
        updates
    }

    fn is_hidden_by_display(&self, node: NodeId) -> bool {
        ancestors(node).any(|at| self.engine.is_display_none(at))
    }

    fn is_in_subtree(&self, node: NodeId, ancestor: NodeId) -> bool {
        ancestors(node).any(|at| at == ancestor)
    }

    pub(crate) fn track_layout(&self, node: NodeId) -> Option<RwSignal<Rect>> {
        self.registry.get(&node).cloned()
    }

    fn set_children(&mut self, parent: NodeId, children: &[NodeId]) -> Result<(), LayoutError> {
        let before = self.engine.children(parent);
        let children = &self.overlay_host.keeping_carried(&before, children)[..];
        // A list that reconciles to the children it already had, as one following a signal that moved without changing what it shows does, lays out nothing anew.
        if before == children && self.engine.is_alive(parent) {
            return Ok(());
        }
        // Refused before the engine moves anything, since `link_parent` refuses the link: a child the engine listed under `parent` would hang from wherever its link still points.
        if let Some(holder) = ancestors(parent).find(|above| children.contains(above)) {
            return Err(LayoutError::Engine(format!(
                "node {holder:?} cannot hang from {parent:?}, which sits inside it"
            )));
        }
        if let Err(error) = self.engine.set_children(parent, children) {
            report_dead_child(&self.engine, parent, children);
            return Err(error);
        }
        for dropped in before.into_iter().filter(|old| !children.contains(old)) {
            if with_parents_ref(|p| p.get(&dropped) == Some(&parent)) {
                unlink_parent(self, dropped);
            }
        }
        for &child in children {
            link_parent(self, child, parent);
        }
        self.reordered.insert(parent);
        self.engine.mark_dirty(parent).ok();
        Ok(())
    }

    fn note_relinked(&mut self, node: NodeId) {
        if let Some(&read) = self.parent_reads.get(&node) {
            self.relinked.push(read);
        }
    }

    /// Frees `node` and every node beneath it: taffy's own `remove` orphans the children, and nothing else would ever free them.
    fn remove_node(&mut self, node: NodeId) {
        let mut freed = FxHashSet::default();
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if !freed.insert(at) {
                continue;
            }
            pending.extend(self.engine.children(at));
            pending.extend(self.held_roots.remove(&at).into_iter().flatten());
            self.engine.remove(at);
            self.registry.remove(&at);
            self.placements.remove(&at);
            self.last_space.remove(&at);
            self.root_auto.remove(&at);
            self.abs_pos.remove(&at);
            self.abs_pos_signals.remove(&at);
            self.css_reads.remove(&at);
            self.display_reads.remove(&at);
            self.parent_reads.remove(&at);
            self.children_reads.remove(&at);
            self.sticky_views.remove(&at);
            self.sticky_anchors.remove(&at);
            self.sticky_displacements.remove(&at);
            self.surface_roots.remove(&at);
            self.drawn_leaves.remove(&at);
        }
        self.overlay_host.forget(&freed);
        // A freed id is handed out again, so an anchor left naming one would place whatever reuses it.
        for anchors in self.sticky_anchors.values_mut() {
            anchors.retain(|anchor| !freed.contains(&anchor.node()));
        }
        let emptied_hosts: Vec<NodeId> = with_scroll_hosts(|h| {
            let emptied = h
                .iter()
                .filter(|(content, host)| freed.contains(*content) && !freed.contains(*host))
                .map(|(_, host)| *host)
                .collect();
            h.retain(|content, host| !freed.contains(content) && !freed.contains(host));
            emptied
        });
        self.reordered.extend(emptied_hosts);
        // Every link naming a freed node goes with it, not only the one it owned: taffy hands a freed index back out.
        let (orphaned, bereaved): (Vec<NodeId>, Vec<NodeId>) = with_parents(|p| {
            let orphaned = p
                .iter()
                .filter(|(below, above)| freed.contains(*above) && !freed.contains(*below))
                .map(|(below, _)| *below)
                .collect();
            let bereaved = p
                .iter()
                .filter(|(below, above)| freed.contains(*below) && !freed.contains(*above))
                .map(|(_, above)| *above)
                .collect();
            p.retain(|below, above| !freed.contains(below) && !freed.contains(above));
            (orphaned, bereaved)
        });
        self.reordered.extend(bereaved);
        for node in orphaned {
            self.note_relinked(node);
        }
    }
}

/// The first of `children` that is freed while `parent` is still alive; a dead `parent` is the expected stale-effect case and names nothing.
fn dead_child_under_live_parent(
    engine: &LayoutEngine,
    parent: NodeId,
    children: &[NodeId],
) -> Option<NodeId> {
    if !engine.is_alive(parent) {
        return None;
    }
    children
        .iter()
        .copied()
        .find(|&child| !engine.is_alive(child))
}

fn report_dead_child(engine: &LayoutEngine, parent: NodeId, children: &[NodeId]) {
    if let Some(dead) = dead_child_under_live_parent(engine, parent, children) {
        tracing::error!(
            ?parent,
            ?dead,
            "set_children skipped: a child no longer exists"
        );
        debug_assert!(
            false,
            "set_children on {parent:?} skipped the whole update: child {dead:?} no longer exists"
        );
    }
}

#[cfg(test)]
#[path = "context.test.rs"]
mod tests;

/// The CSS for what `node` was asked for, resolved against the direction in force and the active surface's size and grid.
///
/// For a backend whose output is a document rather than pixels: it is handed the box's intent, not the rect the intent produced, so the browser can lay the box out itself. `None` for a node this runtime does not own — a widget mid-teardown, or one built on another surface.
///
/// Subscribes the caller to the surface's size when the style is written as a fraction of it: those lengths reach the document as pixels, which go stale on a resize even where the box's own rect happens not to move. And to the style itself, for the same reason: a box can stop sticking without moving.
pub fn declared_css(node: NodeId) -> Option<layout_core::Css> {
    let surface = crate::surface_size::surface_size();
    let grid = crate::grid::layout_grid();
    let (css, follows_surface, drawn, read) = with_runtime(|rt| {
        let (css, follows_surface) = rt.engine.declared_style(node).map(|style| {
            (
                style.to_css(rt.engine.direction_at(node), surface, grid),
                style.is_surface_relative(),
            )
        })?;
        let content = rt
            .drawn_leaves
            .contains(&node)
            .then(|| rt.engine.measured_content(node))
            .flatten();
        let css = match content {
            Some(content) => css.sized_by_content(content),
            None => css,
        };
        let cut = rt.engine.height_share(node).is_some();
        let css = rt.height_share_css(node, css);
        let read = *rt
            .css_reads
            .entry(node)
            .or_insert_with(|| reactive_core::in_surface_world(|| signal(0u64)));
        Some((css, follows_surface, content.is_some() || cut, read))
    })?;
    let _ = read.get();
    if follows_surface {
        crate::surface_size::use_surface_size();
    }
    if drawn {
        // What it measured to, or the share of its height it is laid out at, is laid out, not declared: either moves its rect and no style.
        let _ = track_layout(node).map(|rect| rect.get());
    }
    Some(css)
}

#[cfg(test)]
#[path = "context.sticky.test.rs"]
mod sticky_tests;

#[cfg(test)]
#[path = "context.direction.test.rs"]
mod direction_tests;

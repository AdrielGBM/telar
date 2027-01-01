//! The layout runtime the widget tree drives: node rects as signals, dirty roots, and the roots laid out against the surface.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use geometry_core::{Rect, Size};
use i18n_core::Direction;
use layout_core::{
    AvailableSpace, Displaced, LayoutEngine, LayoutError, LayoutStyle, MeasureFn, NodeId,
    Occupancy, StackingLevel, StickyAnchor,
};
use reactive_core::{OwnerId, ReadSignal, RwSignal, SurfaceHandle, batch, signal};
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
    /// Which box each subtree laid out apart inherits from — the scroll area showing a scroll's content, the place a root standing against the surface was declared — kept apart from [`PARENTS`] because a climb up the layout tree stops at such a subtree, and kept apart from [`LAYOUT_RUNTIME`] for the reason [`PARENTS`] is: inheritance reads it while text is measured.
    slot HOSTS: FxHashMap<NodeId, NodeId> = FxHashMap::default();
    access with_hosts, with_hosts_ref;
    context HostsContext;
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
    with_hosts(|h| h.clear());
}

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Which tree the active surface's runtime holds: every fresh runtime, and so every [`reset_layout_runtime`], gets one no earlier tree had. A [`NodeId`] names a node only within one generation, since a reset restarts the ids. Whatever keeps ids past a reset checks this before freeing them, or it frees the next tree's nodes.
pub fn layout_generation() -> u64 {
    with_runtime_ref(|rt| rt.generation)
}

/// Creates a leaf node and returns it with the signal its laid-out rect is published through.
pub fn new_leaf(style: LayoutStyle) -> Result<(NodeId, ReadSignal<Rect>), LayoutError> {
    let created = with_runtime(|rt| rt.new_leaf(style))?;
    note_created(created.0);
    Ok(created)
}

/// Creates a scroll container, to be given what it scrolls with [`set_scroll_content`], and returns it with the signal its laid-out rect is published through.
pub fn new_scroll(style: LayoutStyle) -> Result<(NodeId, ReadSignal<Rect>), LayoutError> {
    let created = with_runtime(|rt| rt.new_scroll(style))?;
    note_created(created.0);
    Ok(created)
}

/// A leaf whose intrinsic size is computed by `measure` at layout time (e.g. text whose height depends on how many lines it wraps into at the resolved width).
///
/// The closure re-enters the owner that registered it, which is the third place this has to happen and the least obvious: a measure runs deep inside taffy's recursion, long after the build, with no owner stack at all. Text sized from something ambient — the region it sits in, a value its component provided — would otherwise resolve against the surface root and read whatever happened to be there. The effect flush and the event dispatch do the same thing for the same reason.
pub fn new_measured_leaf(
    style: LayoutStyle,
    mut measure: MeasureFn,
) -> Result<(NodeId, ReadSignal<Rect>), LayoutError> {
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
) -> Result<(NodeId, ReadSignal<Rect>), LayoutError> {
    let created = new_measured_leaf(style, measure)?;
    with_runtime(|rt| rt.drawn_leaves.insert(created.0));
    Ok(created)
}

/// Creates a container node holding `children`.
pub fn new_container(style: LayoutStyle, children: &[NodeId]) -> Result<NodeId, LayoutError> {
    new_container_holding(Occupancy::Many, style, children)
}

/// [`new_container`] for a node that is only ever given as many children as `occupancy` says, which refuses a style declaring what that leaves nothing to say of.
pub fn new_container_holding(
    occupancy: Occupancy,
    style: LayoutStyle,
    children: &[NodeId],
) -> Result<NodeId, LayoutError> {
    let node = relinking(|rt| rt.new_container(occupancy, style, children))?;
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
    with_runtime(|rt| rt.builders.insert(node, owner));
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
    let direction = crate::direction::peek_direction();
    let surface = crate::surface_size::peek_surface_size();
    let grid = crate::grid::layout_grid();
    with_runtime(|rt| {
        rt.engine.set_direction(direction);
        rt.engine.set_surface_size(surface);
        rt.engine.set_grid(grid);
    });
    // A measure reads what its leaf shows under the runtime's borrow, and a memo computed there may ask the runtime where a box stands.
    reactive_core::settle_memos();
    let updates = with_runtime(|rt| {
        if !rt.lay_out(root, width, height)? {
            return Ok(Vec::new());
        }
        let again = MEASURE_AGAIN.with(|nodes| std::mem::take(&mut *nodes.borrow_mut()));
        if !again.is_empty() {
            for node in again {
                rt.engine.mark_dirty(node).ok();
            }
            rt.lay_out(root, width, height)?;
        }
        rt.place(root)
    })?;
    batch(|| {
        crate::surface_size::laid_out_at(surface);
        publish(updates);
    });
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

/// Sets what `root`'s sticky nodes stick against: the part of its tree a viewport shows, in the root's own coordinates — for a scroll's content, the offset and the size of its visible window, whose edges they stick to inside the scroll's padding.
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
                Update::Size(sig, size) => sig.set(size),
                Update::Position(sig, at) => sig.set(at),
            }
        }
    });
}

/// How many times one [`relayout_if_dirty`] lays the tree out while each pass leaves it dirty again: room for a list to measure what it built and fill what that left room for, and a bound on a tree whose every pass changes it.
const PASSES_PER_RELAYOUT: usize = 8;

/// Every root laid out before, at the space it was laid out in, and every root standing against the surface, at the surface's size.
fn roots_to_lay_out() -> Vec<(NodeId, AvailableSpace, AvailableSpace)> {
    let surface = crate::surface_size::peek_surface_size();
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

/// Makes `root` a layout root that stands against the surface, declared at `site`: every [`relayout_if_dirty`] lays it out at the surface's size and origin, and it inherits from `site` as if it hung there.
///
/// What a layer fixed over the page and an overlay's content are laid out as, whatever box the page's own root is: it hangs from nothing, so its rects are surface coordinates and its window-absolute positions are recorded like the main root's. Its writing direction is `site`'s, and [`inherits_from`] names `site` for every other inherited value.
///
/// It stands there until the node is freed or the owner current here is disposed, whichever comes first: an owner disposed without freeing its nodes takes their rect signals with it, and laying the root out again would write to them.
pub fn lay_out_against_surface(root: NodeId, site: NodeId) -> Result<(), LayoutError> {
    relinking(|rt| {
        rt.engine.set_declared_at(root, site)?;
        rt.surface_roots.insert(root);
        Ok::<_, LayoutError>(())
    })?;
    with_hosts(|h| h.insert(root, site));
    let surface = reactive_core::current_surface();
    reactive_core::on_cleanup(move || {
        reactive_core::enter_surface_if_alive(surface, || {
            with_runtime(|rt| rt.surface_roots.remove(&root));
        });
    });
    Ok(())
}

/// Frees `root`, a layout root of its own, whenever [`remove_node`] frees `holder`.
///
/// For a subtree laid out apart from the node that shows it, as a fixed layer's content is apart from the place it was declared: nothing in the layout tree links the two, so freeing the place alone would leave the content behind, still laid out by every [`relayout_if_dirty`] after whoever built it has gone.
pub fn free_with(root: NodeId, holder: NodeId) {
    with_runtime(|rt| rt.held_roots.entry(holder).or_default().push(root));
}

/// Gives the scroll container `host`, which [`new_scroll`] made, the `content` it shows, as an `overflow: auto` box shows its children in CSS.
///
/// The content is laid out inside the host in the same pass, so the host is sized by it wherever it is sized by its content — a shrink-to-fit parent, an auto height, a `max_height` it is clamped to — and is freed with it. It is still placed apart: its rects are published in the space the scroll offset indexes into, which starts at the host's top-left corner while nothing is scrolled, and no parent link joins it to the host, so a climb from inside it ends at the content. [`inherits_from`] answers which host shows it, for a reader that has to cross, as inheritance does.
///
/// The host's padding stands around the content and scrolls with it. Answers the signal all that scrolls is published through in that same space, the content and the padding around it: how far the offset goes is read from this, and where anything in the content is from its own rect.
pub fn set_scroll_content(host: NodeId, content: NodeId) -> Result<ReadSignal<Rect>, LayoutError> {
    let extent = signal(Rect::default());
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
        rt.scroll_extents.insert(content, extent);
        rt.engine.mark_dirty(host)
    })?;
    with_hosts(|h| h.insert(content, host));
    Ok(extent.read_only())
}

/// The box `root`, a subtree laid out apart, inherits from: the scroll area showing a scroll's content, or the place a root [standing against the surface](lay_out_against_surface) was declared. `None` for any other node.
pub fn inherits_from(root: NodeId) -> Option<NodeId> {
    with_hosts_ref(|h| h.get(&root).copied())
}

/// How many layout passes the active surface has run: computes that found something dirty and laid it out, not the calls that found everything clean.
pub fn layout_passes() -> u64 {
    with_runtime_ref(|rt| rt.passes)
}

/// One signal a completed layout has to move, collected under the runtime borrow and applied outside it.
enum Update {
    Rect(RwSignal<Rect>, Rect),
    /// Before rounding, for the nodes something reads the exact size of. See `LayoutRuntime::unrounded_sizes`.
    Size(RwSignal<Size>, Size),
    /// Window-absolute top-left, for the nodes something anchors to. See `LayoutRuntime::abs_pos_signals`.
    Position(RwSignal<(f32, f32)>, (f32, f32)),
}

/// What a walk placed, as the rect and size writes it calls for and — when the walk ran from the window's origin — the window-absolute positions it found.
struct Placed<'a> {
    registry: &'a FxHashMap<NodeId, RwSignal<Rect>>,
    unrounded_sizes: &'a FxHashMap<NodeId, RwSignal<Size>>,
    parts: PlacedParts,
}

#[derive(Default)]
struct PlacedParts {
    updates: Vec<Update>,
    /// The nodes it reached that something reads the unrounded size of.
    sized: Vec<NodeId>,
    positions: Option<Vec<(NodeId, f32, f32)>>,
}

impl<'a> Placed<'a> {
    fn new(
        registry: &'a FxHashMap<NodeId, RwSignal<Rect>>,
        unrounded_sizes: &'a FxHashMap<NodeId, RwSignal<Size>>,
        root: NodeId,
    ) -> Self {
        // Only a parent-less root runs from the window origin, so only then are the walked rects window-absolute.
        let is_window_walk = with_parents_ref(|p| !p.contains_key(&root));
        Self {
            registry,
            unrounded_sizes,
            parts: PlacedParts {
                positions: is_window_walk.then(Vec::new),
                ..PlacedParts::default()
            },
        }
    }

    fn visit(&mut self, node: NodeId, rect: Rect) -> bool {
        if let Some(sig) = self.registry.get(&node)
            && sig.peek() != rect
        {
            self.parts.updates.push(Update::Rect(*sig, rect));
        }
        if self.unrounded_sizes.contains_key(&node) {
            self.parts.sized.push(node);
        }
        if let Some(positions) = self.parts.positions.as_mut() {
            positions.push((node, rect.x, rect.y));
        }
        true
    }

    fn finish(self) -> PlacedParts {
        self.parts
    }
}

/// The signal a node's laid-out rect is published through, or `None` if the node is gone.
pub fn layout_signal(node: NodeId) -> Option<ReadSignal<Rect>> {
    with_runtime(|rt| rt.layout_signal(node))
}

/// The node's WINDOW-absolute rect (top-left from the top-level walk, size from its layout), or `None` if it has not been laid out under a window root yet. Unlike `layout_signal`, this is correct even for a node in a sub-root computed separately (whose rect signal is root-local) — use it to anchor a hoisted overlay to a trigger, since the overlay hoists out of ancestor transforms and needs absolute coordinates.
///
/// This is the trigger's *laid-out* position. Scrolling moves content by a render transform, not by relaying it out, so a node inside a scrolled viewport appears somewhere else on screen — `ui_core::visible_rect` applies the offsets on top of this, which is what an anchored overlay wants.
pub fn use_absolute_rect(node: NodeId) -> Option<Rect> {
    // Both halves subscribe, which is what makes an anchored overlay follow its trigger on its own.
    let (position, size) = with_runtime(|rt| {
        let position = *rt.abs_pos.get(&node)?;
        let builder = rt.builder_of(node);
        let signal = followed(&mut rt.abs_pos_signals, node, builder, position);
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

/// Whether layout kept room for the top and for the bottom of the frame of `node`, which a surface of whole cells does not for a [`bordered`](layout_core::LayoutStyle::bordered) box one row tall. A plain read.
pub fn frames_rows(node: NodeId) -> (bool, bool) {
    with_runtime_ref(|rt| rt.engine.frames_rows(node))
}

/// The width `node` was laid out at before layout rounded its edges to whole pixels, or `None` for a node this runtime does not own.
///
/// Subscribes the caller, which runs again even where the change was too small to move the node's rounded rect, and in the same batch as that rect where it was not.
pub fn use_unrounded_width(node: NodeId) -> Option<f32> {
    unrounded_size(node).map(|size| size.width)
}

/// The height `node` was laid out at before layout rounded its edges to whole pixels, followed as [`use_unrounded_width`] is, or `None` for a node this runtime does not own.
pub fn use_unrounded_height(node: NodeId) -> Option<f32> {
    unrounded_size(node).map(|size| size.height)
}

fn unrounded_size(node: NodeId) -> Option<Size> {
    let read = with_runtime(|rt| {
        let size = rt.engine.unrounded_size(node).ok()?;
        let builder = rt.builder_of(node);
        Some(followed(&mut rt.unrounded_sizes, node, builder, size))
    })?;
    Some(read.get())
}

/// The signal `reads` holds for `node`, made holding `now` the first time it is asked for, under what built the node so it goes with it, or in the surface's own world where nothing did.
fn followed<T: Clone + 'static>(
    reads: &mut FxHashMap<NodeId, RwSignal<T>>,
    node: NodeId,
    builder: Option<OwnerId>,
    now: T,
) -> RwSignal<T> {
    if let Some(read) = reads.get(&node).filter(|read| read.is_alive()) {
        return *read;
    }
    let read = match builder.filter(|&builder| reactive_core::owner_is_alive(builder)) {
        Some(builder) => reactive_core::with_owner(Some(builder), || signal(now)),
        None => reactive_core::in_surface_world(|| signal(now)),
    };
    reads.insert(node, read);
    read
}

/// The node `node` hangs from, or `None` at a root.
///
/// The **layout-tree** parent, the link a cascade follows and the same one [`peek_hidden`] climbs. A root laid out [against the surface](lay_out_against_surface) has none, so a climb from inside an overlay or a fixed layer ends at its content.
pub fn parent(node: NodeId) -> Option<NodeId> {
    with_parents_ref(|p| p.get(&node).copied())
}

/// [`parent`], read reactively: the caller runs again when `node` is hung from another node or taken down from the one it hangs from.
///
/// What a reader of a node's ancestry follows, since a moved subtree changes what is above it without any node in it changing.
pub fn use_parent(node: NodeId) -> Option<NodeId> {
    let read = with_runtime(|rt| {
        let builder = rt.builder_of(node);
        // A freed node hangs from nothing ever again, and nothing would let go of a signal made for it.
        rt.engine
            .is_alive(node)
            .then(|| followed(&mut rt.parent_reads, node, builder, 0))
    })?;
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
    for read in moved.into_iter().filter(|read| read.is_alive()) {
        read.update(|generation| *generation = generation.wrapping_add(1));
    }
}

/// The nodes `node` holds, in layout order; empty for a leaf or a freed node.
pub fn children(node: NodeId) -> Vec<NodeId> {
    with_runtime_ref(|rt| rt.engine.children(node))
}

/// [`children`], read reactively: the caller runs again whenever `node`'s child list changes, a reorder that keeps the same children included.
///
/// What a reader of document order follows, since moving a sibling changes where a node falls without its rect or its parent changing.
pub fn use_children(node: NodeId) -> Vec<NodeId> {
    let read = with_runtime(|rt| {
        let builder = rt.builder_of(node);
        rt.engine
            .is_alive(node)
            .then(|| followed(&mut rt.children_reads, node, builder, 0))
    });
    let Some(read) = read else {
        return Vec::new();
    };
    let _ = read.get();
    children(node)
}

/// `node` and everything above it, nearest first — and it ends even when the links form a cycle.
///
/// Parent links are a map the runtime maintains, not a tree it owns, so a loop in them is reachable. Every climb then spins instead of answering, which costs the whole surface rather than the one node that is wrong — resolving a text's inherited style walks this on every build. Tortoise-and-hare ends the walk at the repeat, allocating nothing and costing one extra lookup per two steps, which is what lets the hot path use it.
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
/// Follows the parent links the runtime records, which is exactly as far as the layout tree reaches: a scroll's content is a root of its own with no link to its viewport at all, and so is an overlay's, so nothing inside one is a descendant of the box that shows it or declared it. What bridges that gap is the input registry, which records its own link from the content to the viewport and climbs that instead.
pub fn is_descendant_of(node: NodeId, ancestor: NodeId) -> bool {
    with_runtime(|rt| rt.is_in_subtree(node, ancestor))
}

/// Whether `node` is out of layout flow, by its own `display:none` or any ancestor's.
///
/// The climb is the point: taffy stops laying out under a hidden node, so a descendant keeps the size it had when it was last shown and looks perfectly ordinary to anyone reading its rect. Only the chain says it is gone. Follows the same parent links as [`is_descendant_of`].
pub fn peek_hidden(node: NodeId) -> bool {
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
///
/// It runs where nobody could be handed an error, so it answers with none: a style the node has nothing to apply part of to ([`LayoutError::Idle`]) leaves the node with the one it had and goes to [`report_refused`].
pub fn set_layout_style(node: NodeId, style: LayoutStyle) {
    let placement = with_runtime(|rt| {
        let placement = rt.placements.get_mut(&node)?;
        placement.declared = style.clone();
        placement.has_taken_part |= !style.is_contents();
        Some(placement.clone())
    });
    // Laid over outside the runtime's borrow: what a caller places a node with may read text measured against the tree.
    let style = placement.map_or(style, |placement| placement.style());
    if let Err(error) = declare_style(node, style) {
        report_refused(node, &error);
    }
}

/// Reports that `node` was refused a style where nobody could be handed the `error`, as in an effect: to the log and, in a debug build, by a panic. Says nothing of a node that is gone, which what follows state may outlive.
pub fn report_refused(node: NodeId, error: &LayoutError) {
    if let LayoutError::Idle { .. } = error {
        tracing::error!(?node, "layout style not applied: {error}");
        debug_assert!(false, "layout style of {node:?} not applied: {error}");
    }
}

fn declare_style(node: NodeId, style: LayoutStyle) -> Result<(), LayoutError> {
    restyle(node, |rt| {
        let changed = rt.engine.set_style(node, style)?;
        // The size a root fills is written into its style, so only what is declared anew can say whether it still fills.
        rt.root_auto.remove(&node);
        match changed {
            true => rt.engine.mark_dirty(node),
            false => Ok(()),
        }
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
#[derive(Clone)]
struct Placement {
    place: Place,
    declared: LayoutStyle,
    /// Whether the node has been laid out as a box since it was placed, so that a placement waits while it has `contents` instead of being refused.
    has_taken_part: bool,
}

impl Placement {
    /// The style the node is laid out by, which over a node that takes no part in layout for now has only whether both show it.
    fn style(&self) -> LayoutStyle {
        let placed = laid_over(&self.place, self.declared.clone());
        match self.has_taken_part && self.declared.is_contents() {
            true => self.declared.clone().shown(placed.is_shown()),
            false => placed,
        }
    }
}

/// Lays `place` over the style `node` declares, now and every time the node declares another through [`set_layout_style`]: what the caller of a component says about where it sits and how large it is (`width:`, `grow:`, `self:`), over what the component says about itself, the caller's winning but where the component hides itself. Calling it again replaces the placement, laid over the style the node declared, not over the last placement. One that declares what the node has nothing to apply it to is refused, leaving the last one in place: on a box with `contents` that is anything but whether it is shown, unless the box has taken part in layout since it was placed, and then the placement waits until it does again.
pub fn place_layout(node: NodeId, place: Place) -> Result<(), LayoutError> {
    let (declared, has_taken_part) = with_runtime(|rt| match rt.placements.get(&node) {
        Some(placement) => Some((placement.declared.clone(), placement.has_taken_part)),
        None => {
            let declared = rt.engine.declared_style(node)?;
            Some((declared.clone(), !declared.is_contents()))
        }
    })
    .ok_or_else(|| LayoutError::Engine(format!("node {node:?} no longer exists")))?;
    let placement = Placement {
        place,
        declared,
        has_taken_part,
    };
    declare_style(node, placement.style()).map_err(|error| named_contents(node, error))?;
    with_runtime(|rt| rt.placements.insert(node, placement));
    Ok(())
}

/// `error` saying what `node` stands for, where [`name_contents`] named it: whoever places a loop never wrote a box with `contents`.
fn named_contents(node: NodeId, error: LayoutError) -> LayoutError {
    let name = with_runtime_ref(|rt| rt.contents_names.get(&node).copied());
    match (error, name) {
        (LayoutError::Idle { declared, .. }, Some(on)) => LayoutError::Idle {
            declared,
            on,
            instead: "it takes no part in layout, what it holds laid out by the box holding it, so place a box around it",
        },
        (error, _) => error,
    }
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

/// Applies `change` to `node`'s style, then tells whoever read its [`declared_css`], or that of a box it holds, if that CSS is no longer what they read.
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
        let sticks = rt.engine.is_sticky(node);
        let result = change(rt);
        let stacking = (rt.engine.is_sticky(node) != sticks).then_some(rt.stacking_read);
        let css = css
            .filter(|(_, before)| rt.engine_css(node) != *before)
            .map(|(read, _)| read);
        let display = display
            .filter(|(_, before)| rt.engine.is_display_none(node) != *before)
            .map(|(read, _)| read);
        (result, [css, display, stacking])
    });
    for read in moved.into_iter().flatten().filter(|read| read.is_alive()) {
        read.update(|generation| *generation = generation.wrapping_add(1));
    }
    announce_relinks();
    result
}

/// Whether `node`'s own style takes it out of layout flow.
///
/// One node rather than the chain [`peek_hidden`] climbs, because only the caller knows how far up its question goes: a layer fixed over the page asks it of every box it was declared inside, scroll areas included, whose content the layout tree does not link to them.
pub fn peek_display_none(node: NodeId) -> bool {
    with_runtime_ref(|rt| rt.engine.is_display_none(node))
}

/// [`peek_display_none`], read reactively: the caller runs again when the node is hidden or shown.
pub fn use_display_none(node: NodeId) -> bool {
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

/// How high `node` stacks among the boxes beside it, subscribing the caller to boxes starting and ceasing to stick, and, where it is a loop or a branch, to those it stands for coming, going, hiding and showing. See [`LayoutEngine::stacking_level`](layout_core::LayoutEngine::stacking_level).
pub fn use_stacking_level(node: NodeId) -> StackingLevel {
    let (level, read) = with_runtime(|rt| (rt.engine.stacking_level(node), rt.stacking_read));
    let _ = read.get();
    follow_standing(node);
    level
}

/// Subscribes the caller to what `node` stands for where it takes no part in layout: the boxes it holds, in turn, and which of them are shown.
fn follow_standing(node: NodeId) {
    if !with_runtime_ref(|rt| rt.engine.is_contents(node)) {
        return;
    }
    use_display_none(node);
    for child in use_children(node) {
        use_display_none(child);
        follow_standing(child);
    }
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

/// Adds `px` to the margin `node` declares on its leading edge along the main axis of the box laying it out (`left` in a row, `top` in a column), whichever box that comes to be: what a transparent `for … gap:N` spaces its items with, having no container of its own, and, negative, what overlaps the frames of joined controls. Marks the node dirty and reaches a document's CSS.
pub fn set_leading_margin(node: NodeId, px: f32) {
    restyle(node, |rt| rt.engine.set_leading_margin(node, px))
}

/// Keeps `node` at least `px` long along a row, or a column where `is_row` is `false`. Marks the node dirty and reaches a document's CSS. See [`LayoutEngine::set_least_extent`](layout_core::LayoutEngine::set_least_extent).
pub fn set_least_extent(node: NodeId, is_row: bool, px: f32) {
    restyle(node, |rt| rt.engine.set_least_extent(node, is_row, px))
}

/// Whether what the scroll container's `content` holds runs past its own box, as last laid out. See [`LayoutEngine::runs_past_its_box`](layout_core::LayoutEngine::runs_past_its_box).
pub fn runs_past_its_box(content: NodeId) -> bool {
    with_runtime_ref(|rt| rt.engine.runs_past_its_box(content)).unwrap_or(false)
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

/// Replaces `parent`'s children with `children`, in order, marking `parent` dirty. Operates on the thread-local runtime; `parent` must be a container already registered in the runtime.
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

/// Frees `node` and every node beneath it, with their rect signals and bookkeeping. One its parent still holds leaves it, and a node already freed is skipped.
pub fn remove_node(node: NodeId) {
    remove_nodes(vec![node]);
}

/// [`remove_node`] for each of `nodes` at once, which costs one pass over the tree's links however many they are.
pub fn remove_nodes(nodes: Vec<NodeId>) {
    relinking(|rt| rt.remove_nodes(nodes))
}

/// How many layout nodes the active surface's runtime holds. What a test watches to see a disposal free every node it should.
pub fn live_node_count() -> usize {
    with_runtime_ref(|rt| rt.engine.node_count())
}

/// The owner each live node was created under, or `None` for one created under no owner at all, whose build runs in the surface root.
///
/// What tells a node still written to from one nothing runs for any more: an effect that names a node lives as long as the owner the node was built under.
pub fn live_node_builders() -> Vec<Option<OwnerId>> {
    with_runtime_ref(|rt| rt.builders.values().copied().collect())
}

/// The owner `node` was created under, or `None` for one created under no owner or not held by this runtime: what something made for the node, rather than by it, is made under so that it goes when the node's build does.
pub fn node_builder(node: NodeId) -> Option<OwnerId> {
    with_runtime_ref(|rt| rt.builder_of(node))
}

/// Names what `node`, a box with `contents`, stands for, `"a loop"`, in the error [`place_layout`] refuses a placement of it with.
pub fn name_contents(node: NodeId, name: &'static str) {
    with_runtime(|rt| rt.contents_names.insert(node, name));
}

struct LayoutRuntime {
    engine: LayoutEngine,
    /// What the caller placing each placed node lays over the style it declares, and that declared style, so a node that declares another keeps the caller's placement: see [`place_layout`].
    placements: FxHashMap<NodeId, Placement>,
    /// What each box with `contents` that says so stands for. See [`name_contents`].
    contents_names: FxHashMap<NodeId, &'static str>,
    generation: u64,
    registry: FxHashMap<NodeId, RwSignal<Rect>>,
    /// The size each node was laid out at before rounding, for the nodes something reads it of: made on the first read, under what built the node so it goes with it. See [`use_unrounded_width`].
    unrounded_sizes: FxHashMap<NodeId, RwSignal<Size>>,
    /// All that the scroll container showing each content scrolls. See [`set_scroll_content`].
    scroll_extents: FxHashMap<NodeId, RwSignal<Rect>>,
    // So `compute_layout` can re-run when only the space changed.
    last_space: FxHashMap<NodeId, (AvailableSpace, AvailableSpace)>,
    // Whether each compute-root was authored with an auto width and height, captured on its first compute, before filling the space pins them.
    root_auto: FxHashMap<NodeId, (bool, bool)>,
    // Captured during the top-level root's walk, which runs from the window origin. Node rect signals stay root-local, so this map is the one place with window-absolute positions — which is what lets `use_absolute_rect` anchor a hoisted overlay to a trigger in a sub-root.
    abs_pos: FxHashMap<NodeId, (f32, f32)>,
    /// The observable half of `abs_pos`, minted on first `use_absolute_rect` and never eagerly.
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
    /// The owner each node was created under. See [`live_node_builders`].
    builders: FxHashMap<NodeId, Option<OwnerId>>,
    /// What runs after each [`relayout_if_dirty`], keyed by the handle that withdraws it. See [`on_relayout`].
    relayout_hooks: Vec<(u64, Rc<dyn Fn()>)>,
    next_relayout_hook: u64,
    /// A generation per node whose [`declared_css`] something read, bumped by [`restyle`] when that CSS changes. Minted on first read, like `abs_pos_signals`: only a document backend reads it.
    css_reads: FxHashMap<NodeId, RwSignal<u64>>,
    /// A generation per node, bumped by [`restyle`] when the node is hidden or shown. Made with the node rather than on first read, as every box that draws tracks its own display. See [`use_display_none`].
    display_reads: FxHashMap<NodeId, RwSignal<u64>>,
    /// A generation bumped by [`restyle`] when a node starts or ceases to stick: one for them all, since a box stacks its children by what each of them stands for, however deep. See [`use_stacking_level`].
    stacking_read: RwSignal<u64>,
    /// A generation per node whose parent something tracked, bumped when the node is hung somewhere else or taken down. See [`use_parent`].
    parent_reads: FxHashMap<NodeId, RwSignal<u64>>,
    /// A generation per node whose child list something tracked, bumped when that list changes, a reorder included. See [`use_children`].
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
            contents_names: FxHashMap::default(),
            registry: FxHashMap::default(),
            unrounded_sizes: FxHashMap::default(),
            scroll_extents: FxHashMap::default(),
            last_space: FxHashMap::default(),
            root_auto: FxHashMap::default(),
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
            builders: FxHashMap::default(),
            relayout_hooks: Vec::new(),
            next_relayout_hook: 0,
            css_reads: FxHashMap::default(),
            display_reads: FxHashMap::default(),
            stacking_read: reactive_core::in_surface_world(|| signal(0u64)),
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
            .declared_css(node, self.engine.surface_size(), self.engine.grid())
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
    fn register(&mut self, node: NodeId) -> ReadSignal<Rect> {
        let rect = signal(Rect::default());
        self.registry.insert(node, rect);
        self.display_reads.insert(node, signal(0u64));
        rect.read_only()
    }

    pub(crate) fn new_leaf(
        &mut self,
        style: LayoutStyle,
    ) -> Result<(NodeId, ReadSignal<Rect>), LayoutError> {
        let node = self.engine.new_leaf(style)?;
        Ok((node, self.register(node)))
    }

    pub(crate) fn new_scroll(
        &mut self,
        style: LayoutStyle,
    ) -> Result<(NodeId, ReadSignal<Rect>), LayoutError> {
        let node = self.engine.new_scroll(style)?;
        Ok((node, self.register(node)))
    }

    pub(crate) fn new_measured_leaf(
        &mut self,
        style: LayoutStyle,
        measure: MeasureFn,
    ) -> Result<(NodeId, ReadSignal<Rect>), LayoutError> {
        let node = self.engine.new_measured_leaf(style, measure)?;
        Ok((node, self.register(node)))
    }

    pub(crate) fn new_container(
        &mut self,
        occupancy: Occupancy,
        style: LayoutStyle,
        children: &[NodeId],
    ) -> Result<NodeId, LayoutError> {
        let node = self
            .engine
            .new_container_holding(occupancy, style, children)?;
        self.register(node);
        for &child in children {
            link_parent(self, child, node);
        }
        Ok(node)
    }

    /// Lays `root` out in the given space, answering whether there was anything to lay out: a clean root in the space it already had is left as it is.
    fn lay_out(
        &mut self,
        root: NodeId,
        width: AvailableSpace,
        height: AvailableSpace,
    ) -> Result<bool, LayoutError> {
        // A changed available space must re-run layout even when the node is clean.
        let is_space_changed = self.last_space.get(&root) != Some(&(width, height));
        if is_space_changed {
            self.engine.mark_dirty(root).ok();
            self.last_space.insert(root, (width, height));
        } else if !self.engine.is_dirty(root) {
            return Ok(false);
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
            return Ok(false);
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
        let computed = self.engine.compute_layout(root, width, height);
        #[cfg(debug_assertions)]
        {
            self.is_computing = false;
        }
        computed?;
        self.passes += 1;
        Ok(true)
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
            let mut placed = Placed::new(&self.registry, &self.unrounded_sizes, at);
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
            if let Some(sig) = self.scroll_extents.get(&at).filter(|sig| sig.is_alive()) {
                updates.push(Update::Rect(*sig, self.engine.scroll_extent(at)?));
            }
            roots.extend(walked.scroll_contents);
        }
        Ok(updates)
    }

    /// Places `root`'s sticky subtrees again for a new view, from the layout it already has.
    fn set_sticky_view(&mut self, root: NodeId, view: Rect) -> Vec<Update> {
        if self.sticky_views.insert(root, view) == Some(view) {
            return Vec::new();
        }
        let Some(anchors) = self.sticky_anchors.get(&root) else {
            return Vec::new();
        };
        let mut placed = Placed::new(&self.registry, &self.unrounded_sizes, root);
        let mut displaced = Vec::new();
        for anchor in anchors {
            // An anchor whose node has gone since the walk that found it has nothing left to place.
            if let Ok(moved) = self
                .engine
                .walk_anchor(root, anchor, view, &mut |node, rect| {
                    placed.visit(node, rect)
                })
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
    fn settle(&mut self, placed: PlacedParts) -> Vec<Update> {
        let PlacedParts {
            mut updates,
            sized,
            positions,
        } = placed;
        for node in sized {
            if let Some(sig) = self.unrounded_sizes.get(&node)
                && sig.is_alive()
                && let Ok(size) = self.engine.unrounded_size(node)
                && sig.peek() != size
            {
                updates.push(Update::Size(*sig, size));
            }
        }
        for (node, x, y) in positions.into_iter().flatten() {
            self.abs_pos.insert(node, (x, y));
            // Only where somebody asked: a node nobody anchors to has no signal and never gets one.
            if let Some(sig) = self.abs_pos_signals.get(&node)
                && sig.is_alive()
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

    pub(crate) fn layout_signal(&self, node: NodeId) -> Option<ReadSignal<Rect>> {
        self.registry.get(&node).map(RwSignal::read_only)
    }

    fn set_children(&mut self, parent: NodeId, children: &[NodeId]) -> Result<(), LayoutError> {
        let before = self.engine.children(parent);
        // A list that reconciles to the children it already had, as one following a signal that moved without changing what it shows does, lays out nothing anew.
        let (replaced, arriving) = match layout_core::changed_run(&before, children) {
            None if self.engine.is_alive(parent) => return Ok(()),
            None => (0..0, 0..0),
            Some((replaced, arriving)) => (replaced, arriving),
        };
        let arriving = &children[arriving];
        let arrives: FxHashSet<NodeId> = arriving.iter().copied().collect();
        // Refused before the engine moves anything, since `link_parent` refuses the link: a child the engine listed under `parent` would hang from wherever its link still points.
        if let Some(holder) = ancestors(parent).find(|above| arrives.contains(above)) {
            return Err(LayoutError::Engine(format!(
                "node {holder:?} cannot hang from {parent:?}, which sits inside it"
            )));
        }
        if let Err(error) = self.engine.set_children(parent, children) {
            report_dead_child(&self.engine, parent, children);
            return Err(error);
        }
        for &dropped in before[replaced].iter().filter(|old| !arrives.contains(old)) {
            if with_parents_ref(|p| p.get(&dropped) == Some(&parent)) {
                unlink_parent(self, dropped);
            }
        }
        for &child in arriving {
            link_parent(self, child, parent);
        }
        self.reordered.insert(parent);
        self.engine.mark_dirty(parent).ok();
        Ok(())
    }

    fn builder_of(&self, node: NodeId) -> Option<OwnerId> {
        self.builders.get(&node).copied().flatten()
    }

    fn note_relinked(&mut self, node: NodeId) {
        if let Some(&read) = self.parent_reads.get(&node) {
            self.relinked.push(read);
        }
    }

    /// Frees `node` and every node beneath it: taffy's own `remove` orphans the children, and nothing else would ever free them.
    fn remove_nodes(&mut self, mut pending: Vec<NodeId>) {
        let mut freed = FxHashSet::default();
        while let Some(at) = pending.pop() {
            if !freed.insert(at) {
                continue;
            }
            pending.extend(self.engine.children(at));
            pending.extend(self.held_roots.remove(&at).into_iter().flatten());
            self.engine.remove(at);
            self.registry.remove(&at);
            self.unrounded_sizes.remove(&at);
            self.scroll_extents.remove(&at);
            self.placements.remove(&at);
            self.contents_names.remove(&at);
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
            self.builders.remove(&at);
        }
        // A freed id is handed out again, so an anchor left naming one would place whatever reuses it.
        for anchors in self.sticky_anchors.values_mut() {
            anchors.retain(|anchor| !freed.contains(&anchor.node()));
        }
        let emptied_hosts: Vec<NodeId> = with_hosts(|h| {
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
    let surface = crate::surface_size::peek_surface_size();
    let grid = crate::grid::layout_grid();
    let (css, follows_surface, drawn, read) = with_runtime(|rt| {
        let css = rt.engine.declared_css(node, surface, grid)?;
        let follows_surface = rt.engine.declared_style(node)?.is_surface_relative();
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
        let builder = rt.builder_of(node);
        let read = followed(&mut rt.css_reads, node, builder, 0);
        Some((css, follows_surface, content.is_some() || cut, read))
    })?;
    let _ = read.get();
    if follows_surface {
        crate::surface_size::use_surface_size();
    }
    if drawn {
        // What it measured to, or the share of its height it is laid out at, is laid out, not declared: either moves its rect and no style.
        let _ = layout_signal(node).map(|rect| rect.get());
    }
    Some(css)
}

#[cfg(test)]
#[path = "context.sticky.test.rs"]
mod sticky_tests;

#[cfg(test)]
#[path = "context.centering.test.rs"]
mod centering_tests;

#[cfg(test)]
#[path = "context.direction.test.rs"]
mod direction_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "context.model.test.rs"]
mod model_tests;

//! The node storage taffy lays out, which also knows what each layout pass moved.
//!
//! Taffy's own tree rounds every node of the root it computed and says nothing of what changed, so a pass that moved one box cost as much as the page. This one records each node whose layout taffy wrote a different value for, rounds only the subtrees holding something new, and stamps what that rounding moved, for a walk to visit those subtrees alone.

use std::cell::Cell;
use std::ops::Range;

use rustc_hash::{FxHashMap, FxHashSet};
use slotmap::{DefaultKey, SecondaryMap, SlotMap};
use taffy::{
    BlockContext, BoxSizing, Cache, CacheTree, CalcHandle, ClearState, DetailedGridInfo,
    DetailedLayoutInfo, Display, GridTemplateComponent, GridTemplateRepetition, JustifyContent,
    Layout, LayoutBlockContainer, LayoutContainingBlock, LayoutFlexboxContainer,
    LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree, MaxTrackSizingFunction,
    MaybeMath, MaybeResolve, MinTrackSizingFunction, NodeId, Overflow, Position, RepetitionCount,
    RequestedAxis, ResolveOrZero, RunMode, ScrollableOverflow, SizingMode, Style,
    TrackSizingFunction, TraversePartialTree, TraverseTree, compute_block_layout,
    compute_cached_layout, compute_flexbox_layout, compute_grid_layout, compute_hidden_layout,
    compute_oof_layout, compute_root_layout,
};

use geometry_core::LayoutGrid;

use crate::engine::{HeldBox, MeasureFn};

/// Where a walk last placed a node from: its parent's position, whether it was under a hidden box, and whether it was displaced as a sticky one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacedFrom {
    pub(crate) origin: (f32, f32),
    pub(crate) hidden: bool,
    pub(crate) sticky: bool,
}

/// How far the boxes under a node reach from its own top-left, rounded: every box but those of a hidden subtree or a scroll container's content, which reach only as far as the container. `left` is how far left of that corner the farthest of them starts, zero when none starts left of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Reach {
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
}

/// What the tree itself lays out by, apart from the style taffy reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Arrangement {
    /// The box takes no part in layout: what it holds is laid out by the box holding it, as if held there directly, and its own box is the smallest covering them.
    pub(crate) contents: bool,
    /// A grid of this many columns of one whole width each, the room less than a step a column left over split to either side.
    pub(crate) even_columns: Option<u16>,
}

struct Node {
    style: Style,
    arrangement: Arrangement,
    children: Vec<NodeId>,
    /// The children taffy lays out, with each box taking no part in layout replaced by what it holds; `None` while that is `children` itself.
    flow: Option<Vec<NodeId>>,
    parent: Option<NodeId>,
    cache: Cache,
    unrounded: Layout,
    rounded: Layout,
    has_measure: bool,
    /// The content of a scroll container: laid out inside it, but reaching nothing on its behalf.
    scroll_content: bool,
    /// The share of its height it is laid out at, what it holds laid out whole inside it.
    height_share: Option<f32>,
    /// The style its parent lays it out by while it is laid out at a share of its height: sized by what it answers rather than by what it declares, and neither grown nor shrunk, so the share it answers is the room it takes.
    as_item: Option<Style>,
    reach: Reach,
    /// Its unrounded layout, or that of something under it, or the list of its children, changed since it was last rounded. Every ancestor of a stale node is stale too.
    stale: bool,
    /// Where its unrounded location was measured from and where its parent stood, both unrounded, when it was last rounded; `None` before it ever was. The two differ under a box taking no part in layout, whose children are placed from the box laying them out.
    rounded_from: Option<((f32, f32), (f32, f32))>,
    /// The node that held it when it was last rounded: under another it stands somewhere else, even where its place in its parent is the same.
    rounded_under: Option<NodeId>,
    /// Its unrounded size when it was last rounded: a change of it too small to move an edge onto another pixel moves the node all the same.
    rounded_size: taffy::Size<f32>,
    /// The rounding pass that last changed its rounded layout or its unrounded size, or those of anything under it, or rounded it for the first time.
    moved_in: u64,
    // Cells, because a walk reads the tree and records where it placed each node as it goes.
    placed_from: Cell<Option<PlacedFrom>>,
    placed_in: Cell<u64>,
}

impl Node {
    fn new(style: Style) -> Self {
        Self {
            style,
            arrangement: Arrangement::default(),
            children: Vec::new(),
            flow: None,
            parent: None,
            cache: Cache::new(),
            unrounded: Layout::new(),
            rounded: Layout::new(),
            has_measure: false,
            scroll_content: false,
            height_share: None,
            as_item: None,
            reach: Reach::default(),
            stale: true,
            rounded_from: None,
            rounded_under: None,
            rounded_size: taffy::Size::ZERO,
            moved_in: 0,
            placed_from: Cell::new(None),
            placed_in: Cell::new(0),
        }
    }
}

/// The layout tree's nodes: their styles, children, measure hooks, and both the layout taffy computed and the whole-pixel one drawn from it.
pub(crate) struct LayoutTree {
    nodes: SlotMap<DefaultKey, Node>,
    measures: SecondaryMap<DefaultKey, MeasureFn>,
    /// How many rounding passes have run, which is what [`moved_in`](Self::moved_in) is counted in.
    rounding_passes: u64,
    /// The step every edge is rounded onto: a whole pixel, or a whole cell of a surface that quantizes.
    grid: LayoutGrid,
    /// The grid changed since the last rounding, which puts every edge somewhere new whether taffy moved it or not.
    regrid: bool,
    /// The boxes whose [`Node::flow`] has to be gathered again before the next pass.
    reflow: FxHashSet<NodeId>,
}

impl LayoutTree {
    pub(crate) fn new() -> Self {
        Self {
            nodes: SlotMap::new(),
            measures: SecondaryMap::new(),
            rounding_passes: 0,
            grid: LayoutGrid::UNIT,
            regrid: false,
            reflow: FxHashSet::default(),
        }
    }

    /// Rounds every edge onto `grid` from the next pass on.
    pub(crate) fn set_grid(&mut self, grid: LayoutGrid) {
        if self.grid != grid {
            self.grid = grid;
            self.regrid = true;
        }
    }

    fn node(&self, node: NodeId) -> &Node {
        &self.nodes[DefaultKey::from(node)]
    }

    fn node_mut(&mut self, node: NodeId) -> &mut Node {
        &mut self.nodes[DefaultKey::from(node)]
    }

    pub(crate) fn new_leaf(&mut self, style: Style, arrangement: Arrangement) -> NodeId {
        self.nodes
            .insert(Node {
                arrangement,
                ..Node::new(style)
            })
            .into()
    }

    pub(crate) fn new_measured_leaf(
        &mut self,
        style: Style,
        arrangement: Arrangement,
        measure: MeasureFn,
    ) -> NodeId {
        let key = self.nodes.insert(Node {
            has_measure: true,
            arrangement,
            ..Node::new(style)
        });
        self.measures.insert(key, measure);
        key.into()
    }

    pub(crate) fn new_with_children(
        &mut self,
        style: Style,
        arrangement: Arrangement,
        children: &[NodeId],
    ) -> NodeId {
        let node: NodeId = self
            .nodes
            .insert(Node {
                arrangement,
                ..Node::new(style)
            })
            .into();
        for &child in children {
            self.node_mut(child).parent = Some(node);
        }
        self.node_mut(node).children = children.to_vec();
        self.reflow.insert(node);
        node
    }

    /// Frees `node` and its measure hook, taking it out of its parent's children and leaving its own children without a parent.
    pub(crate) fn remove(&mut self, node: NodeId) {
        if let Some(parent) = self.node(node).parent {
            self.node_mut(parent)
                .children
                .retain(|&child| child != node);
            self.reshaped(parent);
        }
        let key = DefaultKey::from(node);
        for child in std::mem::take(&mut self.nodes[key].children) {
            self.node_mut(child).parent = None;
        }
        self.measures.remove(key);
        self.nodes.remove(key);
    }

    pub(crate) fn add_child(&mut self, parent: NodeId, child: NodeId) {
        self.node_mut(child).parent = Some(parent);
        self.node_mut(parent).children.push(child);
        self.reshaped(parent);
    }

    /// Puts `arriving` in the place of the children of `parent` that `replaced` spans, taking each out of whichever other node held it.
    pub(crate) fn replace_children(
        &mut self,
        parent: NodeId,
        replaced: Range<usize>,
        arriving: &[NodeId],
    ) {
        let leaving: Vec<NodeId> = self
            .node_mut(parent)
            .children
            .splice(replaced, arriving.iter().copied())
            .collect();
        for child in leaving {
            self.node_mut(child).parent = None;
        }
        for &child in arriving {
            if let Some(previous) = self.node(child).parent {
                self.remove_child(previous, child);
            }
            self.node_mut(child).parent = Some(parent);
        }
        self.reshaped(parent);
    }

    /// Takes `child` out of `parent`'s children, if it is among them.
    pub(crate) fn remove_child(&mut self, parent: NodeId, child: NodeId) {
        let children = &mut self.node_mut(parent).children;
        let Some(index) = children.iter().position(|&at| at == child) else {
            return;
        };
        children.remove(index);
        self.node_mut(child).parent = None;
        self.reshaped(parent);
    }

    pub(crate) fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.node(node).parent
    }

    /// Whether `node` takes no part in layout, hidden or not.
    pub(crate) fn is_contents(&self, node: NodeId) -> bool {
        self.node(node).arrangement.contents
    }

    /// Whether `node` is shown and takes no part in layout, its children laid out by the box above it.
    pub(crate) fn passes_through(&self, node: NodeId) -> bool {
        let data = self.node(node);
        self.is_contents(node) && data.style.display != Display::None
    }

    /// Whether `node` has no place of its own: it is hidden, or takes no part in layout and holds nothing that has one.
    pub(crate) fn stands_nowhere(&self, node: NodeId) -> bool {
        let data = self.node(node);
        data.style.display == Display::None
            || data.arrangement.contents
                && data
                    .children
                    .iter()
                    .all(|&child| self.stands_nowhere(child))
    }

    /// The box that lays `node` out: its parent, or past every box taking no part in layout, the first one above them that does.
    pub(crate) fn layout_parent(&self, node: NodeId) -> Option<NodeId> {
        let mut at = self.node(node).parent;
        while let Some(parent) = at.filter(|&parent| self.passes_through(parent)) {
            at = self.node(parent).parent;
        }
        at
    }

    /// The boxes `node` lays out, with each box taking no part in layout replaced by what it holds.
    pub(crate) fn flow_children(&self, node: NodeId) -> Vec<NodeId> {
        self.in_flow(&self.node(node).children)
    }

    /// `boxes` with each one taking no part in layout replaced by what it holds.
    pub(crate) fn in_flow(&self, boxes: &[NodeId]) -> Vec<NodeId> {
        let mut flow = Vec::with_capacity(boxes.len());
        self.gather_flow(boxes, &mut flow);
        flow
    }

    fn gather_flow(&self, boxes: &[NodeId], flow: &mut Vec<NodeId>) {
        for &at in boxes {
            match self.passes_through(at) {
                true => self.gather_flow(&self.node(at).children, flow),
                false => flow.push(at),
            }
        }
    }

    pub(crate) fn children(&self, node: NodeId) -> &[NodeId] {
        &self.node(node).children
    }

    pub(crate) fn style(&self, node: NodeId) -> &Style {
        &self.node(node).style
    }

    pub(crate) fn set_style(&mut self, node: NodeId, style: Style, arrangement: Arrangement) {
        let passed_through = self.passes_through(node);
        let data = self.node_mut(node);
        data.as_item = data.height_share.map(|_| sized_by_answer(&style));
        data.style = style;
        data.arrangement = arrangement;
        if passed_through != self.passes_through(node) {
            self.reshaped_around(node);
        }
        self.mark_dirty(node);
        // Whether it is shown decides how far its parent reaches, whatever layout makes of it.
        self.mark_stale(node);
    }

    pub(crate) fn set_height_share(&mut self, node: NodeId, height_share: Option<f32>) {
        let data = self.node_mut(node);
        data.as_item = height_share.map(|_| sized_by_answer(&data.style));
        data.height_share = height_share;
        self.mark_dirty(node);
        self.mark_stale(node);
    }

    /// The style `node`'s parent lays it out by.
    fn item_style(&self, node: NodeId) -> &Style {
        let data = self.node(node);
        data.as_item.as_ref().unwrap_or(&data.style)
    }

    /// Marks `node` as the content of a scroll container, before it is hung from one.
    pub(crate) fn mark_scroll_content(&mut self, node: NodeId) {
        self.node_mut(node).scroll_content = true;
    }

    /// How far the boxes under `node` reach from its top-left, as of the last rounding.
    pub(crate) fn reach(&self, node: NodeId) -> Reach {
        self.node(node).reach
    }

    pub(crate) fn has_measure(&self, node: NodeId) -> bool {
        self.node(node).has_measure
    }

    /// The layout as drawn: every edge on a whole pixel of the root it was computed from.
    pub(crate) fn layout(&self, node: NodeId) -> &Layout {
        &self.node(node).rounded
    }

    /// The layout as computed, before rounding.
    pub(crate) fn unrounded_layout(&self, node: NodeId) -> &Layout {
        &self.node(node).unrounded
    }

    /// Clears the cached layout of `node` and every ancestor, so the next pass lays them out again.
    pub(crate) fn mark_dirty(&mut self, node: NodeId) {
        let mut at = Some(node);
        while let Some(node) = at {
            // A box taking no part in layout caches nothing, so its being empty says nothing of the box above it.
            let passes_through = self.passes_through(node);
            let data = self.node_mut(node);
            if matches!(data.cache.clear(), ClearState::AlreadyEmpty) && !passes_through {
                return;
            }
            at = data.parent;
        }
    }

    pub(crate) fn is_dirty(&self, node: NodeId) -> bool {
        self.node(node).cache.is_empty()
    }

    /// Lays `root` out in `available_space` and rounds what that moved.
    pub(crate) fn compute(
        &mut self,
        root: NodeId,
        available_space: taffy::Size<taffy::AvailableSpace>,
        measure: impl FnMut(
            LayoutInput,
            Option<&mut MeasureFn>,
            &Style,
            &[HeldBox],
        ) -> (LayoutOutput, Vec<Option<(f32, f32)>>),
    ) {
        self.gather_flows();
        compute_root_layout(
            &mut Pass {
                tree: self,
                measure,
                grids: FxHashMap::default(),
            },
            root,
            available_space,
        );
        self.rounding_passes += 1;
        let regrid = std::mem::take(&mut self.regrid);
        self.round(root, (0.0, 0.0), (0.0, 0.0), regrid);
    }

    fn gather_flows(&mut self) {
        for node in std::mem::take(&mut self.reflow) {
            if !self.nodes.contains_key(DefaultKey::from(node)) {
                continue;
            }
            let flow = self
                .node(node)
                .children
                .iter()
                .any(|&child| self.passes_through(child))
                .then(|| self.flow_children(node));
            self.node_mut(node).flow = flow;
        }
    }

    /// The children taffy lays `node` out with.
    fn flow(&self, node: NodeId) -> &[NodeId] {
        let data = self.node(node);
        data.flow.as_deref().unwrap_or(&data.children)
    }

    /// The rounding pass the last [`compute`](Self::compute) ran, which [`moved_in`](Self::moved_in) is compared with.
    pub(crate) fn rounding_passes(&self) -> u64 {
        self.rounding_passes
    }

    /// The rounding pass that last moved `node` or something under it. A walk that last placed it before that pass has to place this subtree again; one after can leave it where it is, as long as it is placed from where it was.
    pub(crate) fn moved_in(&self, node: NodeId) -> u64 {
        self.node(node).moved_in
    }

    pub(crate) fn placed_from(&self, node: NodeId) -> Option<PlacedFrom> {
        self.node(node).placed_from.get()
    }

    pub(crate) fn placed_in(&self, node: NodeId) -> u64 {
        self.node(node).placed_in.get()
    }

    pub(crate) fn note_placed(&self, node: NodeId, from: PlacedFrom, walk: u64) {
        let data = self.node(node);
        data.placed_from.set(Some(from));
        data.placed_in.set(walk);
    }

    /// Marks `node` and its ancestors as holding something rounding has not seen yet.
    fn mark_stale(&mut self, node: NodeId) {
        let mut at = Some(node);
        while let Some(node) = at {
            let data = self.node_mut(node);
            if data.stale {
                return;
            }
            data.stale = true;
            at = data.parent;
        }
    }

    /// A change to `parent`'s children: laid out again, and rounded again so that a child added at the origin with no size is still reached.
    fn reshaped(&mut self, parent: NodeId) {
        self.mark_dirty(parent);
        self.mark_stale(parent);
        let host = match self.passes_through(parent) {
            true => self.layout_parent(parent),
            false => Some(parent),
        };
        self.reflow.extend(host);
    }

    /// `node` started or stopped taking part in layout, which changes what the box above it lays out.
    fn reshaped_around(&mut self, node: NodeId) {
        if let Some(parent) = self.node(node).parent {
            self.reshaped(parent);
        }
        self.reflow.insert(node);
    }

    /// Rounds `node`, whose unrounded location is measured from `origin`, under a parent standing at `from`, both before rounding, and the children that are stale or whose parent moved; returns whether anything it rounded moved, stamping each such node with this pass.
    ///
    /// Each edge is rounded where it falls in the root, not where it falls in its parent, so the gaps between boxes stay whole steps however their fractions add up, and a box ends where its parent's edge would put it. `regrid` rounds every node, as a new grid moves them all.
    fn round(&mut self, node: NodeId, origin: (f32, f32), from: (f32, f32), regrid: bool) -> bool {
        let passes_through = self.passes_through(node);
        if passes_through {
            self.cover_children(node);
        }
        let grid = self.grid;
        let data = self.node_mut(node);
        let unrounded = data.unrounded;
        let at = (
            origin.0 + unrounded.location.x,
            origin.1 + unrounded.location.y,
        );
        let rounded = rounded(&unrounded, from, at, grid);
        let mut moved = data.rounded_from.is_none()
            || data.rounded_under != data.parent
            || data.rounded != rounded
            || data.rounded_size != unrounded.size;
        data.rounded = rounded;
        data.rounded_size = unrounded.size;
        data.rounded_from = Some((origin, from));
        data.rounded_under = data.parent;
        data.stale = false;
        let children_origin = if passes_through { origin } else { at };
        let mut reach = Reach::default();
        for index in 0..self.node(node).children.len() {
            let child = self.node(node).children[index];
            let child_data = self.node(child);
            if regrid
                || child_data.stale
                || child_data.rounded_from != Some((children_origin, at))
                || child_data.rounded_under != Some(node)
            {
                moved |= self.round(child, children_origin, at, regrid);
            }
            let child_data = self.node(child);
            if child_data.scroll_content || self.stands_nowhere(child) {
                continue;
            }
            let (location, size) = (child_data.rounded.location, child_data.rounded.size);
            reach.left = reach.left.min(location.x + child_data.reach.left);
            reach.right = reach
                .right
                .max(location.x + size.width.max(child_data.reach.right));
            reach.bottom = reach
                .bottom
                .max(location.y + size.height.max(child_data.reach.bottom));
        }
        self.node_mut(node).reach = reach;
        if moved {
            self.node_mut(node).moved_in = self.rounding_passes;
        }
        moved
    }

    /// Lays out `node`, a box taking no part in layout, as the smallest box covering what it holds, measured from where they are: the box laying them out.
    fn cover_children(&mut self, node: NodeId) {
        let mut cover: Option<(f32, f32, f32, f32)> = None;
        for index in 0..self.node(node).children.len() {
            let child = self.node(node).children[index];
            if self.stands_nowhere(child) {
                continue;
            }
            if self.passes_through(child) {
                self.cover_children(child);
            }
            let layout = self.node(child).unrounded;
            let (left, top) = (layout.location.x, layout.location.y);
            let (right, bottom) = (left + layout.size.width, top + layout.size.height);
            cover = Some(match cover {
                None => (left, top, right, bottom),
                Some((l, t, r, b)) => (l.min(left), t.min(top), r.max(right), b.max(bottom)),
            });
        }
        let (left, top, right, bottom) = cover.unwrap_or_default();
        let mut layout = Layout::new();
        layout.location = taffy::Point { x: left, y: top };
        layout.size = taffy::Size {
            width: right - left,
            height: bottom - top,
        };
        self.node_mut(node).unrounded = layout;
    }
}

/// `unrounded` with every edge on a whole pixel of the root, and the box's own edges on a whole step of `grid`, for a box whose top-left stands at `at` there before rounding, under a parent standing at `from`.
fn rounded(unrounded: &Layout, from: (f32, f32), at: (f32, f32), grid: LayoutGrid) -> Layout {
    let (x, y) = at;
    let size = unrounded.size;
    let mut layout = *unrounded;
    layout.location.x = grid.edge_x(x) - grid.edge_x(from.0);
    layout.location.y = grid.edge_y(y) - grid.edge_y(from.1);
    layout.size.width = grid.edge_x(x + size.width) - grid.edge_x(x);
    layout.size.height = grid.edge_y(y + size.height) - grid.edge_y(y);
    layout.scrollbar_size.width = unrounded.scrollbar_size.width.round();
    layout.scrollbar_size.height = unrounded.scrollbar_size.height.round();
    layout.border.left = (x + unrounded.border.left).round() - x.round();
    layout.border.right =
        (x + size.width).round() - (x + size.width - unrounded.border.right).round();
    layout.border.top = (y + unrounded.border.top).round() - y.round();
    layout.border.bottom =
        (y + size.height).round() - (y + size.height - unrounded.border.bottom).round();
    layout.padding.left = (x + unrounded.padding.left).round() - x.round();
    layout.padding.right =
        (x + size.width).round() - (x + size.width - unrounded.padding.right).round();
    layout.padding.top = (y + unrounded.padding.top).round() - y.round();
    layout.padding.bottom =
        (y + size.height).round() - (y + size.height - unrounded.padding.bottom).round();
    let overflow = unrounded.scrollable_overflow_rect;
    layout.scrollable_overflow_rect = ScrollableOverflow::new(
        taffy::Rect {
            left: (x + overflow.left()).round() - x.round(),
            right: (x + overflow.right()).round() - x.round(),
            top: (y + overflow.top()).round() - y.round(),
            bottom: (y + overflow.bottom()).round() - y.round(),
        },
        overflow.is_reversed(),
    );
    layout
}

/// The tree as taffy's algorithms see it for one pass, with the hook that measures a leaf.
struct Pass<'t, M> {
    tree: &'t mut LayoutTree,
    measure: M,
    /// The tracks of each grid holding a box out of the flow, which says where in the grid the box goes.
    grids: FxHashMap<NodeId, DetailedLayoutInfo>,
}

impl<M> Pass<'_, M>
where
    M: FnMut(
        LayoutInput,
        Option<&mut MeasureFn>,
        &Style,
        &[HeldBox],
    ) -> (LayoutOutput, Vec<Option<(f32, f32)>>),
{
    fn lay_out(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return compute_hidden_layout(self, node);
        }
        compute_cached_layout(self, node, inputs, |pass, node, inputs| {
            let Some(fraction) = pass.tree.node(node).height_share else {
                return pass.lay_out_whole(node, inputs, block_ctx);
            };
            // Its own size, not its content's, even where the parent asks only what its content takes: the parent sizes it by this answer alone.
            let whole = LayoutInput {
                known_dimensions: taffy::Size {
                    height: None,
                    ..inputs.known_dimensions
                },
                sizing_mode: SizingMode::InherentSize,
                ..inputs
            };
            let laid = pass.lay_out_whole(node, whole, block_ctx);
            LayoutOutput {
                size: taffy::Size {
                    height: laid.size.height * fraction,
                    ..laid.size
                },
                ..laid
            }
        })
    }

    fn lay_out_whole(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        let mut laid = self.lay_out_in_flow(node, inputs, block_ctx);
        if inputs.run_mode == RunMode::PerformLayout {
            compute_oof_layout(self, node, &mut laid);
        }
        laid
    }

    fn lay_out_in_flow(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        let has_children = !self.tree.flow(node).is_empty();
        match (self.tree.node(node).style.display, has_children) {
            (Display::None, _) => compute_hidden_layout(self, node),
            (_, true) if self.tree.node(node).has_measure => self.lay_out_holding(node, inputs),
            (Display::Block, true) => compute_block_layout(self, node, inputs, block_ctx),
            (Display::FlowRoot, true) => compute_block_layout(self, node, inputs, None),
            (Display::Flex, true) => compute_flexbox_layout(self, node, inputs),
            (Display::Grid, true) => match self.tree.node(node).arrangement.even_columns {
                Some(count) => self.lay_out_even_grid(node, inputs, count),
                None => compute_grid_layout(self, node, inputs),
            },
            (_, false) => {
                let key = DefaultKey::from(node);
                let tree = &mut *self.tree;
                let style = &tree.nodes[key].style;
                let measure = if tree.nodes[key].has_measure {
                    tree.measures.get_mut(key)
                } else {
                    None
                };
                (self.measure)(inputs, measure, style, &[]).0
            }
        }
    }

    /// Lays out a measured node that holds boxes among what it measures, as text holds boxes among its words: each child is laid out shrunk to fit the node's content width, the node is measured around them, and once it is placed each child goes where its measure put it, or is hidden where it put it nowhere.
    fn lay_out_holding(&mut self, node: NodeId, inputs: LayoutInput) -> LayoutOutput {
        let children = self.tree.flow(node).to_vec();
        let room = holding_room(&self.tree.node(node).style, &inputs);
        let parent_size = taffy::Size {
            width: room.into_option(),
            height: None,
        };
        let boxes: Vec<HeldLayout> = children
            .iter()
            .map(|&child| self.lay_out_held(child, room, parent_size))
            .collect();
        let held: Vec<HeldBox> = boxes.iter().map(|laid| laid.held).collect();
        let key = DefaultKey::from(node);
        let tree = &mut *self.tree;
        let (output, placed) = (self.measure)(
            inputs,
            tree.measures.get_mut(key),
            &tree.nodes[key].style,
            &held,
        );
        if inputs.run_mode != RunMode::PerformLayout {
            return output;
        }
        let style = &self.tree.node(node).style;
        let parent = inputs.parent_size.width;
        let left = style.padding.left.resolve_or_zero(parent, NO_CALC)
            + style.border.left.resolve_or_zero(parent, NO_CALC);
        let top = style.padding.top.resolve_or_zero(parent, NO_CALC)
            + style.border.top.resolve_or_zero(parent, NO_CALC);
        for (order, (&child, laid)) in children.iter().zip(&boxes).enumerate() {
            let order = order as u32;
            match placed.get(order as usize).copied().flatten() {
                Some((x, y)) => {
                    let layout = Layout {
                        order,
                        location: taffy::Point {
                            x: left + x + laid.margin.left,
                            y: top + y + laid.margin.top,
                        },
                        ..laid.layout
                    };
                    self.set_unrounded_layout(child, &layout);
                }
                None => {
                    compute_hidden_layout(self, child);
                    self.set_unrounded_layout(child, &Layout::with_order(order));
                }
            }
        }
        output
    }

    /// Lays `child` out as a box held among what its parent measures: as wide as it takes unwrapped where that fits in `room`, never narrower than its widest unbreakable content, its height following from that.
    fn lay_out_held(
        &mut self,
        child: NodeId,
        room: taffy::AvailableSpace,
        parent_size: taffy::Size<Option<f32>>,
    ) -> HeldLayout {
        let style = self.tree.item_style(child);
        if style.display == Display::None {
            return HeldLayout::default();
        }
        let margin = style
            .margin
            .map(|side| side.resolve_or_zero(parent_size.width, NO_CALC));
        let (padding, border) = (
            style
                .padding
                .map(|side| side.resolve_or_zero(parent_size.width, NO_CALC)),
            style
                .border
                .map(|side| side.resolve_or_zero(parent_size.width, NO_CALC)),
        );
        let across = margin.left + margin.right;
        let sized = |pass: &mut Self, width: taffy::AvailableSpace| {
            pass.lay_out(
                child,
                LayoutInput {
                    run_mode: RunMode::ComputeSize,
                    sizing_mode: SizingMode::InherentSize,
                    axis: RequestedAxis::Horizontal,
                    known_dimensions: taffy::Size::NONE,
                    known_dimensions_are_definite: taffy::Size {
                        width: false,
                        height: false,
                    },
                    parent_size,
                    available_space: taffy::Size {
                        width,
                        height: taffy::AvailableSpace::MaxContent,
                    },
                    vertical_margins_are_collapsible: taffy::Line::FALSE,
                },
                None,
            )
            .size
            .width
        };
        let narrowest = sized(self, taffy::AvailableSpace::MinContent);
        let widest = sized(self, taffy::AvailableSpace::MaxContent);
        let width = match room {
            taffy::AvailableSpace::Definite(room) => (room - across).min(widest).max(narrowest),
            taffy::AvailableSpace::MinContent => narrowest,
            taffy::AvailableSpace::MaxContent => widest,
        };
        let laid = self.lay_out(
            child,
            LayoutInput {
                run_mode: RunMode::PerformLayout,
                sizing_mode: SizingMode::InherentSize,
                axis: RequestedAxis::Both,
                known_dimensions: taffy::Size {
                    width: Some(width),
                    height: None,
                },
                known_dimensions_are_definite: taffy::Size {
                    width: true,
                    height: false,
                },
                parent_size,
                available_space: taffy::Size {
                    width: taffy::AvailableSpace::Definite(width),
                    height: taffy::AvailableSpace::MaxContent,
                },
                vertical_margins_are_collapsible: taffy::Line::FALSE,
            },
            None,
        );
        let height = laid.size.height;
        HeldLayout {
            held: HeldBox {
                width: width + across,
                height: height + margin.top + margin.bottom,
                baseline: margin.top + laid.baselines.first.unwrap_or(height),
            },
            margin,
            layout: Layout {
                size: laid.size,
                scrollable_overflow_rect: laid.scrollable_overflow_rect,
                padding,
                border,
                margin,
                ..Layout::new()
            },
        }
    }

    /// Lays out a grid of `count` columns of one whole width each wherever the grid's width is settled, as `1fr` columns where it is not, since what each holds is all there is to size them by.
    fn lay_out_even_grid(&mut self, node: NodeId, inputs: LayoutInput, count: u16) -> LayoutOutput {
        let Some(room) = settled_room(&self.tree.node(node).style, &inputs) else {
            return compute_grid_layout(self, node, inputs);
        };
        let unwrapped = LayoutInput {
            run_mode: RunMode::ComputeSize,
            sizing_mode: SizingMode::ContentSize,
            axis: RequestedAxis::Horizontal,
            known_dimensions: taffy::Size::NONE,
            available_space: taffy::Size {
                width: taffy::AvailableSpace::MaxContent,
                ..inputs.available_space
            },
            ..inputs
        };
        let content = self.lay_out(node, unwrapped, None).size.width;
        let style = &self.tree.node(node).style;
        let parent = inputs.parent_size.width;
        let content_room = content - inset(style, parent) - gutter(style);
        let even = even_columns(style, room, content_room, count, self.tree.grid);
        let declared = std::mem::replace(&mut self.tree.node_mut(node).style, even);
        let laid = compute_grid_layout(self, node, inputs);
        self.tree.node_mut(node).style = declared;
        laid
    }
}

const NO_CALC: fn(CalcHandle, f32) -> f32 = |_, _| 0.0;

/// A box held among what a measured node lays out, laid out to the size it takes there: that size as its measure sees it, and the layout it gets once placed, short of where.
#[derive(Clone, Copy, Default)]
struct HeldLayout {
    held: HeldBox,
    margin: taffy::Rect<f32>,
    layout: Layout,
}

/// The content width a measured node lays the boxes it holds out in: what is settled of its own width, or the room it is given, less its padding and border.
fn holding_room(style: &Style, inputs: &LayoutInput) -> taffy::AvailableSpace {
    if let Some(room) = settled_room(style, inputs) {
        return taffy::AvailableSpace::Definite(room.max(0.0));
    }
    let parent = inputs.parent_size.width;
    match inputs.available_space.width {
        taffy::AvailableSpace::Definite(width) => {
            taffy::AvailableSpace::Definite((width - inset(style, parent)).max(0.0))
        }
        other => other,
    }
}

fn inset(style: &Style, parent: Option<f32>) -> f32 {
    style.padding.left.resolve_or_zero(parent, NO_CALC)
        + style.padding.right.resolve_or_zero(parent, NO_CALC)
        + style.border.left.resolve_or_zero(parent, NO_CALC)
        + style.border.right.resolve_or_zero(parent, NO_CALC)
}

/// The room a vertical scroll bar keeps beside a box's content.
fn gutter(style: &Style) -> f32 {
    match style.overflow.y {
        Overflow::Scroll => style.scrollbar_width,
        _ => 0.0,
    }
}

/// The width a grid lays its columns out in, once the box laying it out or its own declared width settles it; `None` while it is sized by what it holds, which leaves no room to share.
fn settled_room(style: &Style, inputs: &LayoutInput) -> Option<f32> {
    let parent = inputs.parent_size.width;
    let inset = inset(style, parent);
    let sizing = match style.box_sizing {
        BoxSizing::ContentBox => inset,
        BoxSizing::BorderBox => 0.0,
    };
    let declared = match inputs.sizing_mode {
        SizingMode::InherentSize => style.size.width.maybe_resolve(parent, NO_CALC),
        SizingMode::ContentSize => None,
    };
    let width = inputs
        .known_dimensions
        .width
        .or(declared.map(|width| width + sizing))?
        .maybe_clamp(
            style
                .min_size
                .width
                .maybe_resolve(parent, NO_CALC)
                .map(|min| min + sizing),
            style
                .max_size
                .width
                .maybe_resolve(parent, NO_CALC)
                .map(|max| max + sizing),
        )
        .max(inset);
    Some(width - inset - gutter(style))
}

/// `style` with `count` columns as wide as the widest whole number of steps that fit side by side in `room`, or as what they hold unwrapped needs where that is wider, `content_room` being the room all of them take so, and the room left over centered.
fn even_columns(
    style: &Style,
    room: f32,
    content_room: f32,
    count: u16,
    grid: LayoutGrid,
) -> Style {
    let gaps = style.gap.width.resolve_or_zero(Some(room), NO_CALC) * f32::from(count - 1);
    let whole = ((room - gaps) / f32::from(count) / grid.x()).floor() * grid.x();
    let unwrapped = (content_room - gaps) / f32::from(count);
    let column = whole.max(unwrapped);
    let mut even = style.clone();
    even.grid_template_columns = vec![GridTemplateComponent::Repeat(GridTemplateRepetition {
        count: RepetitionCount::Count(count),
        tracks: vec![TrackSizingFunction {
            min: MinTrackSizingFunction::auto(),
            max: MaxTrackSizingFunction::length(column),
        }],
        line_names: Vec::new(),
    })];
    even.justify_content = JustifyContent::CENTER;
    even
}

impl<M> TraversePartialTree for Pass<'_, M> {
    type ChildIter<'a>
        = std::iter::Copied<std::slice::Iter<'a, NodeId>>
    where
        Self: 'a;

    fn child_ids(&self, parent: NodeId) -> Self::ChildIter<'_> {
        self.tree.flow(parent).iter().copied()
    }

    fn child_count(&self, parent: NodeId) -> usize {
        self.tree.flow(parent).len()
    }

    fn get_child_id(&self, parent: NodeId, index: usize) -> NodeId {
        self.tree.flow(parent)[index]
    }
}

impl<M> TraverseTree for Pass<'_, M> {}

impl<M> LayoutPartialTree for Pass<'_, M>
where
    M: FnMut(
        LayoutInput,
        Option<&mut MeasureFn>,
        &Style,
        &[HeldBox],
    ) -> (LayoutOutput, Vec<Option<(f32, f32)>>),
{
    type CoreContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;

    type CustomIdent = String;

    fn get_core_container_style(&self, node: NodeId) -> Self::CoreContainerStyle<'_> {
        &self.tree.node(node).style
    }

    fn set_unrounded_layout(&mut self, node: NodeId, layout: &Layout) {
        let data = self.tree.node_mut(node);
        if data.unrounded != *layout {
            data.unrounded = *layout;
            self.tree.mark_stale(node);
        }
    }

    fn compute_child_layout(&mut self, node: NodeId, inputs: LayoutInput) -> LayoutOutput {
        self.lay_out(node, inputs, None)
    }
}

impl<M> CacheTree for Pass<'_, M> {
    fn cache_get(&self, node: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.tree.node(node).cache.get(input)
    }

    fn cache_store(&mut self, node: NodeId, input: &LayoutInput, output: LayoutOutput) {
        self.tree.node_mut(node).cache.store(input, output)
    }

    fn cache_clear(&mut self, node: NodeId) {
        self.tree.node_mut(node).cache.clear();
    }
}

impl<M> LayoutBlockContainer for Pass<'_, M>
where
    M: FnMut(
        LayoutInput,
        Option<&mut MeasureFn>,
        &Style,
        &[HeldBox],
    ) -> (LayoutOutput, Vec<Option<(f32, f32)>>),
{
    type BlockContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;

    type BlockItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_block_container_style(&self, node: NodeId) -> Self::BlockContainerStyle<'_> {
        &self.tree.node(node).style
    }

    fn get_block_child_style(&self, child: NodeId) -> Self::BlockItemStyle<'_> {
        self.tree.item_style(child)
    }

    fn compute_block_child_layout(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.lay_out(node, inputs, block_ctx)
    }
}

impl<M> LayoutFlexboxContainer for Pass<'_, M>
where
    M: FnMut(
        LayoutInput,
        Option<&mut MeasureFn>,
        &Style,
        &[HeldBox],
    ) -> (LayoutOutput, Vec<Option<(f32, f32)>>),
{
    type FlexboxContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;

    type FlexboxItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_flexbox_container_style(&self, node: NodeId) -> Self::FlexboxContainerStyle<'_> {
        &self.tree.node(node).style
    }

    fn get_flexbox_child_style(&self, child: NodeId) -> Self::FlexboxItemStyle<'_> {
        self.tree.item_style(child)
    }
}

impl<M> LayoutGridContainer for Pass<'_, M>
where
    M: FnMut(
        LayoutInput,
        Option<&mut MeasureFn>,
        &Style,
        &[HeldBox],
    ) -> (LayoutOutput, Vec<Option<(f32, f32)>>),
{
    type GridContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;

    type GridItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_grid_container_style(&self, node: NodeId) -> Self::GridContainerStyle<'_> {
        &self.tree.node(node).style
    }

    fn get_grid_child_style(&self, child: NodeId) -> Self::GridItemStyle<'_> {
        self.tree.item_style(child)
    }

    fn set_detailed_grid_info(&mut self, node: NodeId, info: DetailedGridInfo) {
        let holds_out_of_flow = self
            .tree
            .flow(node)
            .iter()
            .any(|&child| self.tree.node(child).style.position == Position::Absolute);
        if holds_out_of_flow {
            self.grids
                .insert(node, DetailedLayoutInfo::Grid(Box::new(info)));
        }
    }
}

impl<M> LayoutContainingBlock for Pass<'_, M>
where
    M: FnMut(
        LayoutInput,
        Option<&mut MeasureFn>,
        &Style,
        &[HeldBox],
    ) -> (LayoutOutput, Vec<Option<(f32, f32)>>),
{
    type OofItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_oof_item_style(&self, node: NodeId) -> Self::OofItemStyle<'_> {
        self.tree.item_style(node)
    }

    // Every box is a containing block, so the boxes hoisted to one are children of it and rounding reaches them there.
    fn clear_hoisted_children(&mut self, _: NodeId) {}

    fn add_hoisted_children(&mut self, _: NodeId, _: &[NodeId]) {}

    fn get_detailed_layout_info(&self, node: NodeId) -> &DetailedLayoutInfo {
        self.grids.get(&node).unwrap_or(&DetailedLayoutInfo::None)
    }
}

/// `style` with its height left to what the box answers and its flexing turned off.
fn sized_by_answer(style: &Style) -> Style {
    let auto = taffy::Dimension::auto();
    Style {
        size: taffy::Size {
            height: auto,
            ..style.size
        },
        min_size: taffy::Size {
            height: taffy::LengthPercentageAuto::auto(),
            ..style.min_size
        },
        max_size: taffy::Size {
            height: taffy::LengthPercentageAuto::auto(),
            ..style.max_size
        },
        flex_basis: auto,
        flex_grow: 0.0,
        flex_shrink: 0.0,
        aspect_ratio: None,
        ..style.clone()
    }
}

#[cfg(test)]
#[path = "tree.test.rs"]
mod tests;

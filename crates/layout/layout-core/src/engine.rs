//! The layout engine: taffy's algorithms over a tree of its own, behind an id-keyed API, plus the measure hooks and dirty tracking the reactive layer drives it with.

use std::ops::Range;

use rustc_hash::{FxHashMap, FxHashSet};
use taffy::ResolveOrZero;

use geometry_core::{LayoutGrid, Size};
use i18n_core::Direction;

use crate::error::LayoutError;
use crate::sticky::StickyInsets;
use crate::style::{AvailableSpace, Holds, LayoutStyle, Occupancy, length_of, taffy_direction};
use crate::tree::{LayoutTree, PlacedFrom};

/// A node in the layout tree. Ids are reused after a node is freed, so a stale one may name a live node.
pub type NodeId = taffy::NodeId;

/// Per-node measure callback: given what it is asked (see [`MeasureInput`]), returns its intrinsic size, and once it is placed where its first baseline is and where each box it holds stands (see [`Measured`]). Used for text, whose height depends on how many lines it wraps into, and whose min-content width is its longest word rather than zero.
pub type MeasureFn = Box<dyn FnMut(MeasureInput<'_>) -> Measured>;

/// What a measured leaf is asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureInput<'a> {
    /// The width the leaf is laid out in: a definite width, or a request for its min-content or max-content size.
    pub width: AvailableSpace,
    /// The content width of the box holding the leaf, when it is definite: what a fraction the leaf resolves for itself is of, as a box's own `%` is.
    pub containing_width: Option<f32>,
    /// Whether the leaf is being placed rather than only sized: then it also answers its first baseline and where each box it holds stands.
    pub placing: bool,
    /// The content height the leaf is placed at, when it is placed and its parent settled a height for it rather than leaving it the one it measures to: what a leaf that centers what it draws in its box centers it in.
    pub height: Option<f32>,
    /// The boxes the leaf holds among what it lays out, in order, each laid out to the size it takes there: its children, for a leaf that has any.
    pub held: &'a [HeldBox],
}

impl MeasureInput<'_> {
    /// Asked for `width` inside a box of unknown width, only to be sized, holding no box.
    pub fn new(width: AvailableSpace) -> Self {
        Self {
            width,
            containing_width: None,
            placing: false,
            height: None,
            held: &[],
        }
    }
}

/// A box a measured leaf holds among what it lays out, as its margin box: its size, and how far down from its top its first baseline is, which is its bottom for a box with no line in it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldBox {
    /// Its margin box's width.
    pub width: f32,
    /// Its margin box's height.
    pub height: f32,
    /// How far below its margin box's top its first baseline is.
    pub baseline: f32,
}

/// What a measured leaf answers: its content size, and when it is placed (see [`MeasureInput::placing`]) its first baseline, from its content's top, and the top-left corner each box it holds stands at in its content box, `None` for one it leaves out, such as one a clamp cut.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measured {
    /// Its content width.
    pub width: f32,
    /// Its content height.
    pub height: f32,
    /// How far below its content's top its first baseline is, once placed.
    pub baseline: Option<f32>,
    /// Where each box it holds stands in its content box, once placed, in the order it was given them.
    pub placed: Vec<Option<(f32, f32)>>,
}

impl From<(f32, f32)> for Measured {
    fn from((width, height): (f32, f32)) -> Self {
        Self {
            width,
            height,
            ..Self::default()
        }
    }
}

/// The layout tree: nodes, their styles, and the measure hooks for the leaves that size themselves.
pub struct LayoutEngine {
    tree: LayoutTree,
    direction: Direction,
    surface: Size,
    grid: LayoutGrid,
    /// What every node was asked for, which every path pushing a style to taffy resolves from. See [`current_style`](Self::current_style) for why it is every node and not only those needing it.
    styles: FxHashMap<NodeId, LayoutStyle>,
    /// Every node this engine currently owns. Kept because taffy has no total way to ask: `style()` indexes its slot map and panics on a freed key rather than answering, so there is nothing to guard with. See [`alive`](Self::alive) for why anything asks at all.
    live: FxHashSet<NodeId>,
    /// The nodes that say a direction of their own, read on every climb [`use_direction_at`](Self::use_direction_at) makes, which is how a tree with none skips the climb.
    directed: FxHashMap<NodeId, Direction>,
    /// The nodes whose CSS was rewritten by a change of the direction above them, of their own or of the engine's, or of how the box around them aligns what it holds, since [`take_redirected`](Self::take_redirected) last emptied it.
    redirected: FxHashSet<NodeId>,
    /// The insets of every sticky node as last resolved, which taffy never sees.
    sticky: FxHashMap<NodeId, StickyInsets>,
    /// The content of every scroll container: laid out inside its container, so the container is sized by it as CSS sizes an overflow box, yet walked as a root of its own, so its rects stay in the space the scroll offset indexes into.
    scroll_contents: FxHashSet<NodeId>,
    /// Every root laid out apart from the box it was declared in, with that box: the root takes its direction from there, as a box placed over the page in CSS inherits from where it is written.
    declared_at: FxHashMap<NodeId, NodeId>,
    /// The nodes that may be laid out in one of two rooms, which [`compute_layout`](Self::compute_layout) settles as it learns how large each asks to be.
    choosing_room: FxHashSet<NodeId>,
    /// What the last [`walk_moved`](Self::walk_moved) of each root left behind.
    walks: FxHashMap<NodeId, RootWalk>,
    /// How many [`walk_moved`](Self::walk_moved) walks have run, which is how each numbers the nodes it reaches.
    walks_made: u64,
}

impl LayoutEngine {
    /// An empty engine, on a unit grid with no surface size yet.
    pub fn new() -> Self {
        Self {
            tree: LayoutTree::new(),
            direction: Direction::default(),
            surface: Size::ZERO,
            grid: LayoutGrid::UNIT,
            styles: FxHashMap::default(),
            live: FxHashSet::default(),
            directed: FxHashMap::default(),
            redirected: FxHashSet::default(),
            sticky: FxHashMap::default(),
            scroll_contents: FxHashSet::default(),
            declared_at: FxHashMap::default(),
            choosing_room: FxHashSet::default(),
            walks: FxHashMap::default(),
            walks_made: 0,
        }
    }

    /// The direction logical edges resolve against wherever no box says one of its own.
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// The direction `node` resolves against: the nearest one said on it or a box above it with [`set_own_direction`](Self::set_own_direction), or the engine's [`direction`](Self::direction). A root [declared in a box](Self::set_declared_at) climbs on from that box.
    pub fn direction_at(&self, node: NodeId) -> Direction {
        if self.directed.is_empty() {
            return self.direction;
        }
        let mut at = Some(node);
        while let Some(current) = at.filter(|current| self.live.contains(current)) {
            if let Some(&direction) = self.directed.get(&current) {
                return direction;
            }
            at = self.inherits_from(current);
        }
        self.direction
    }

    /// The box `node` takes its direction from: its parent, or for a root laid out apart, the box it was declared in.
    fn inherits_from(&self, node: NodeId) -> Option<NodeId> {
        self.tree
            .parent(node)
            .or_else(|| self.declared_at.get(&node).copied())
    }

    /// Makes `root`, a layout root of its own, take its direction from `site`, the box it was declared in, and re-resolves it against the direction in force there.
    pub fn set_declared_at(&mut self, root: NodeId, site: NodeId) -> Result<(), LayoutError> {
        self.alive(root)?;
        self.alive(site)?;
        self.declared_at.insert(root, site);
        self.redirect(root);
        Ok(())
    }

    /// The direction a node built from `style` resolves against before anything holds it.
    fn direction_of_new(&self, style: &LayoutStyle) -> Direction {
        style.logical.direction.unwrap_or(self.direction)
    }

    /// The direction the box holding `node` resolves against, which `node` takes unless it says one of its own.
    fn inherited_direction(&self, node: NodeId) -> Direction {
        match self.inherits_from(node) {
            Some(parent) => self.direction_at(parent),
            None => self.direction,
        }
    }

    /// Gives `node` and everything beneath it a direction of its own, in place of the one around it, or with `None` hands them back to it. Re-resolves only the nodes whose direction this changes, and does nothing to one that has been freed.
    pub fn set_own_direction(&mut self, node: NodeId, direction: Option<Direction>) {
        if self.alive(node).is_err() {
            return;
        }
        if self.styles.get(&node).map(|s| s.logical.direction) == Some(direction) {
            return;
        }
        let before = self.css(node);
        self.mutate_style(node, |style| style.logical.direction = direction);
        if self.css(node) != before {
            self.redirected.insert(node);
        }
        self.redirect_children(node);
    }

    /// Takes the nodes whose CSS something other than their own style rewrote since the last take: a node moved under a box with a direction of its own or out from under one, one beneath a box whose own direction changed, or that box itself; a leaf that [centers what it draws](LayoutStyle::centers_in_its_height) in a box that began or ceased to center it; and a node hung from a measured node, which holds it inline among what it measures.
    pub fn take_redirected(&mut self) -> FxHashSet<NodeId> {
        std::mem::take(&mut self.redirected)
    }

    /// `node`'s CSS where it sits now.
    fn css(&self, node: NodeId) -> Option<crate::Css> {
        self.declared_css(node, self.surface, self.grid)
    }

    /// `node`'s CSS resolved as layout resolves it, leading margin included, on a surface of `surface` size that resolves to `grid`.
    pub fn declared_css(
        &self,
        node: NodeId,
        surface: Size,
        grid: LayoutGrid,
    ) -> Option<crate::Css> {
        let style = self.styles.get(&node)?;
        let direction = self.direction_at(node);
        let mut resolved = style.resolve(direction, surface, grid);
        self.place_leading_margin(node, style, &mut resolved);
        resolved.align_self = self.alignment_in_place(node, style);
        let held = self
            .tree
            .parent(node)
            .is_some_and(|parent| self.tree.has_measure(parent));
        Some(style.css_from(&resolved, direction, surface, grid, held))
    }

    /// Re-resolves `node`, and what it holds, wherever the direction they last resolved against is not the one in force there now: after a move under a box with a direction of its own, or out from under one.
    fn redirect(&mut self, node: NodeId) {
        if !self.live.contains(&node) {
            return;
        }
        let resolved = self.tree.style(node).direction;
        if resolved == taffy_direction(self.direction_at(node)) {
            return;
        }
        let style = self.current_style(node);
        self.push_style(node, &style);
        self.redirected.insert(node);
        self.redirect_children(node);
    }

    fn redirect_children(&mut self, parent: NodeId) {
        let declared_here = self
            .declared_at
            .iter()
            .filter(|(_, site)| **site == parent)
            .map(|(root, _)| *root)
            .collect::<Vec<_>>();
        for root in declared_here {
            if self.current_style(root).logical.direction.is_none() {
                self.redirect(root);
            }
        }
        self.redirect_each(self.tree.children(parent).to_vec());
    }

    /// [`redirect`](Self::redirect) for each of `children` that reads no way of its own.
    fn redirect_each(&mut self, children: Vec<NodeId>) {
        for child in children {
            if !self.directed.contains_key(&child) {
                self.redirect(child);
            }
        }
    }

    /// Re-resolves every direction-dependent node against `direction`, returning whether anything changed. The caller still has to mark the tree dirty and recompute — this only rewrites styles.
    ///
    /// This is what lets one build serve both directions: rather than rebuilding the widget tree, each node that was authored logically is resolved again from the intent recorded when it was created.
    ///
    /// Every node whose CSS that rewrote is [redirected](Self::take_redirected), as a document told the box's CSS rather than its rect holds what it was told until asked again.
    pub fn set_direction(&mut self, direction: Direction) -> bool {
        if self.direction == direction {
            return false;
        }
        let before: Vec<_> = self
            .styles
            .keys()
            .map(|&node| (node, self.css(node)))
            .collect();
        self.direction = direction;
        self.push_every_style();
        let rewritten: Vec<_> = before
            .into_iter()
            .filter(|(node, css)| self.css(*node) != *css)
            .map(|(node, _)| node)
            .collect();
        self.redirected.extend(rewritten);
        true
    }

    /// The step definite lengths are put on as they resolve.
    pub fn grid(&self) -> LayoutGrid {
        self.grid
    }

    /// Re-resolves every node on `grid`, returning whether it changed. Like [`set_direction`](Self::set_direction) this only rewrites styles: each is put on the new grid from the lengths it was written with, never from ones an earlier grid already rounded.
    pub fn set_grid(&mut self, grid: LayoutGrid) -> bool {
        if self.grid == grid {
            return false;
        }
        self.grid = grid;
        self.tree.set_grid(grid);
        self.push_every_style();
        true
    }

    fn push_every_style(&mut self) {
        let styles = std::mem::take(&mut self.styles);
        for (&node, style) in &styles {
            self.push_style(node, style);
        }
        // A leading margin is placed from the parent's resolved axis, which the pass above may have reached only after the child.
        for (&node, style) in styles
            .iter()
            .filter(|(_, style)| style.logical.leading_margin.is_some())
        {
            self.push_style(node, style);
        }
        self.styles = styles;
    }

    /// The size fractions of the surface currently resolve against.
    pub fn surface_size(&self) -> Size {
        self.surface
    }

    /// Re-resolves every node written as a fraction of the surface against `surface`, returning whether any was. Like [`set_direction`](Self::set_direction) this only rewrites styles, and only those that name the surface: every other node keeps its cached layout.
    pub fn set_surface_size(&mut self, surface: Size) -> bool {
        if self.surface == surface {
            return false;
        }
        self.surface = surface;
        let styles = std::mem::take(&mut self.styles);
        let mut resolved = false;
        for (&node, style) in styles
            .iter()
            .filter(|(_, style)| style.is_surface_relative())
        {
            self.push_style(node, style);
            resolved = true;
        }
        self.styles = styles;
        resolved
    }

    /// Records the intent this node was built from, which every later push resolves again.
    fn track(&mut self, node: NodeId, style: LayoutStyle) {
        self.live.insert(node);
        match style.logical.direction {
            Some(direction) => self.directed.insert(node, direction),
            None => self.directed.remove(&node),
        };
        match style.rooms.is_some_and(|rooms| rooms.is_choice()) {
            true => self.choosing_room.insert(node),
            false => self.choosing_room.remove(&node),
        };
        self.styles.insert(node, style);
    }

    /// The intent this node was built from.
    ///
    /// Every node keeps one — including those needing nothing resolved — so this is exact rather than reconstructed. It costs one style per node, which is what taffy already holds, and buys two things: a direction flip re-resolves from what was written instead of trying to un-swap edges it can no longer tell apart, and a backend whose output is a document can ask what a box was *asked* for rather than only where it ended up.
    fn current_style(&self, node: NodeId) -> LayoutStyle {
        self.styles.get(&node).cloned().unwrap_or_default()
    }

    /// The intent `node` was built from, for a caller that wants to read it rather than change it.
    pub fn declared_style(&self, node: NodeId) -> Option<&LayoutStyle> {
        self.styles.get(&node)
    }

    /// Resolves `style` and pushes it to taffy, then re-resolves the children whose alignment follows it.
    fn push_style(&mut self, node: NodeId, style: &LayoutStyle) {
        let led_from = self.leading_edge_in(node);
        self.push_resolved(node, style);
        let moved = self.leading_edge_in(node) != led_from;
        self.refit(self.tree.flow_children(node), moved);
    }

    /// Resolves `style` and pushes it to taffy, placing what `resolve` cannot because it depends on the parent: the leading margin, whose physical edge follows the parent's axis, and the alignment of an item sized by its content or centering what it draws.
    fn push_resolved(&mut self, node: NodeId, style: &LayoutStyle) {
        let direction = style
            .logical
            .direction
            .unwrap_or_else(|| self.inherited_direction(node));
        let mut resolved = style.resolve(direction, self.surface, self.grid);
        self.note_sticky(node, style, direction);
        self.place_leading_margin(node, style, &mut resolved);
        self.tree.set_height_share(node, style.logical.height_share);
        resolved.align_self = self.alignment_in_place(node, style);
        self.fall_back_from_stretch(node, &mut resolved);
        self.tree.set_style(node, resolved, style.arrangement());
    }

    /// Adds `style`'s leading margin to the length `node` declares on the physical edge of `resolved` that leads in the box holding it.
    fn place_leading_margin(&self, node: NodeId, style: &LayoutStyle, resolved: &mut taffy::Style) {
        let Some(px) = style.logical.leading_margin else {
            return;
        };
        let edge = match self
            .tree
            .layout_parent(node)
            .and_then(|parent| self.leading_edge_in(parent))
        {
            Some(LeadingEdge::Top) => &mut resolved.margin.top,
            Some(LeadingEdge::Left) => &mut resolved.margin.left,
            Some(LeadingEdge::Right) => &mut resolved.margin.right,
            None => return,
        };
        // An auto or percent margin cannot take a length on top of it without calc, which taffy is built without, so the node's own margin stands.
        if let taffy::style::ExpandedLengthPercentageAuto::Length(own) = edge.expand() {
            *edge = taffy::LengthPercentageAuto::length(own + px);
        }
    }

    /// The edge what `node` holds leads from: its own, or that of the box laying `node` out where it takes no part in layout.
    fn leading_edge_in(&self, node: NodeId) -> Option<LeadingEdge> {
        let host = match self.tree.passes_through(node) {
            true => self.tree.layout_parent(node)?,
            false => node,
        };
        self.style_of(host).map(LeadingEdge::of)
    }

    /// How `node`, built from `style`, stands across the box laying it out: as `style` says, or stretched where that box would center up and down a leaf that [centers what it draws](LayoutStyle::centers_in_its_height) itself.
    fn alignment_in_place(&self, node: NodeId, style: &LayoutStyle) -> Option<taffy::AlignSelf> {
        let written = style.inner.align_self;
        if written.is_some() || !style.logical.centers_in_its_height {
            return written;
        }
        let parent = self
            .tree
            .layout_parent(node)
            .and_then(|parent| self.style_of(parent))?;
        let up_and_down = match parent.display {
            taffy::Display::Flex => matches!(
                parent.flex_direction,
                taffy::FlexDirection::Row | taffy::FlexDirection::RowReverse
            ),
            taffy::Display::Grid => true,
            _ => false,
        };
        (up_and_down && parent.align_items.keyword == taffy::AlignItemsKeyword::Center)
            .then_some(taffy::AlignSelf::STRETCH)
    }

    /// Re-resolves those of `children` that stand by the style of the box laying them out: those sized by their content, those with a leading margin where the edge it lies on may have `moved`, and those centering what they draw where that changed.
    fn refit(&mut self, children: Vec<NodeId>, moved: bool) {
        let dependent: Vec<(NodeId, LayoutStyle)> = children
            .into_iter()
            .filter_map(|child| {
                let style = self.styles.get(&child)?;
                let realigned = style.logical.centers_in_its_height
                    && self.alignment_in_place(child, style) != self.tree.style(child).align_self;
                let led = moved && style.logical.leading_margin.is_some();
                (style.is_content_sized() || realigned || led).then(|| (child, style.clone()))
            })
            .collect();
        for (child, style) in dependent {
            let margin = self.tree.style(child).margin;
            self.push_resolved(child, &style);
            if style.logical.centers_in_its_height || self.tree.style(child).margin != margin {
                self.redirected.insert(child);
            }
        }
    }

    /// Lays out a flex item whose cross size is its content's at `flex-start` where it would stretch, as CSS has `stretch` fall back for any cross size that is not `auto`.
    fn fall_back_from_stretch(&self, node: NodeId, style: &mut taffy::Style) {
        let Some(parent) = self
            .tree
            .layout_parent(node)
            .and_then(|parent| self.style_of(parent))
        else {
            return;
        };
        if parent.display != taffy::Display::Flex {
            return;
        }
        let cross = match parent.flex_direction {
            taffy::FlexDirection::Row | taffy::FlexDirection::RowReverse => style.size.height,
            taffy::FlexDirection::Column | taffy::FlexDirection::ColumnReverse => style.size.width,
        };
        let alignment = style.align_self.unwrap_or(parent.align_items);
        // Taffy 0.17 already places such an item at the start, but still stretches it while measuring its flex basis, and an aspect ratio carries that stretch into the main axis.
        if cross.is_sizing_keyword()
            && matches!(
                alignment.keyword,
                taffy::AlignItemsKeyword::Stretch | taffy::AlignItemsKeyword::Normal
            )
        {
            style.align_self = Some(taffy::AlignItems::FLEX_START);
        }
    }

    /// Shared plumbing for every out-of-band mutator: mutate one field of the tracked style, push, re-track.
    fn mutate_style(&mut self, node: NodeId, f: impl FnOnce(&mut LayoutStyle)) {
        if !self.live.contains(&node) {
            return;
        }
        let mut style = self.current_style(node);
        f(&mut style);
        self.push_style(node, &style);
        self.track(node, style);
    }

    fn forget(&mut self, node: NodeId) {
        self.live.remove(&node);
        self.styles.remove(&node);
        self.directed.remove(&node);
        self.redirected.remove(&node);
        self.sticky.remove(&node);
        self.choosing_room.remove(&node);
        self.scroll_contents.remove(&node);
        self.declared_at.remove(&node);
        self.declared_at.retain(|_, site| *site != node);
        self.walks.remove(&node);
    }

    fn note_sticky(&mut self, node: NodeId, style: &LayoutStyle, direction: Direction) {
        match style.sticky_insets(direction, self.surface, self.grid) {
            Some(insets) => self.sticky.insert(node, insets),
            None => self.sticky.remove(&node),
        };
    }

    /// Adds a node with no children and no content of its own to measure, and returns its id.
    pub fn new_leaf(&mut self, style: LayoutStyle) -> Result<NodeId, LayoutError> {
        self.childless(style, Holds::Nothing)
    }

    /// Adds a scroll container, to be given what it scrolls with [`set_scroll_content`](Self::set_scroll_content), and returns its id.
    ///
    /// It is a block box whose overflow scrolls on both axes, as an `overflow: auto` element is in CSS: its content is laid out inside its padding, at the width that leaves and its own height, the host contributes the content's size and the padding wherever it is measured for its intrinsic size, and as a flex or grid item it may still shrink below that size.
    pub fn new_scroll(&mut self, style: LayoutStyle) -> Result<NodeId, LayoutError> {
        self.childless(style, Holds::Scrolled)
    }

    fn childless(&mut self, style: LayoutStyle, holds: Holds) -> Result<NodeId, LayoutError> {
        let style = style.accepted_by(holds)?;
        let node = self.tree.new_leaf(
            style.resolve(self.direction_of_new(&style), self.surface, self.grid),
            style.arrangement(),
        );
        self.note_sticky(node, &style, self.direction_of_new(&style));
        self.track(node, style);
        Ok(node)
    }

    /// Adds a leaf whose size comes from `measure`, such as text, and returns its id.
    pub fn new_measured_leaf(
        &mut self,
        style: LayoutStyle,
        measure: MeasureFn,
    ) -> Result<NodeId, LayoutError> {
        let style = style.accepted_by(Holds::Nothing)?;
        let node = self.tree.new_measured_leaf(
            style.resolve(self.direction_of_new(&style), self.surface, self.grid),
            style.arrangement(),
            measure,
        );
        self.note_sticky(node, &style, self.direction_of_new(&style));
        self.track(node, style);
        Ok(node)
    }

    /// Adds a node holding `children` in order, detaching each from any parent it had, and returns its id.
    pub fn new_container(
        &mut self,
        style: LayoutStyle,
        children: &[NodeId],
    ) -> Result<NodeId, LayoutError> {
        self.new_container_holding(Occupancy::Many, style, children)
    }

    /// [`new_container`](Self::new_container) for a node that is only ever given as many children as `occupancy` says, which refuses a style declaring what that leaves nothing to say of.
    pub fn new_container_holding(
        &mut self,
        occupancy: Occupancy,
        style: LayoutStyle,
        children: &[NodeId],
    ) -> Result<NodeId, LayoutError> {
        let style = style.accepted_by(Holds::Boxes(occupancy))?;
        for &child in children {
            self.leave_parent(child);
        }
        let node = self.tree.new_with_children(
            style.resolve(self.direction_of_new(&style), self.surface, self.grid),
            style.arrangement(),
            children,
        );
        self.note_sticky(node, &style, self.direction_of_new(&style));
        self.track(node, style);
        self.refit(self.tree.flow_children(node), true);
        self.redirect_children(node);
        Ok(node)
    }

    /// Replaces `node`'s declared style, carrying forward whatever the out-of-band mutators below set — a freshly-built `style` (e.g. from a `styled_by` closure reacting to an unrelated signal) has no way to know about them.
    ///
    /// Answers whether the style changed: a closure that re-runs for a signal its style does not depend on declares the same style again, and that lays out nothing anew.
    pub fn set_style(&mut self, node: NodeId, mut style: LayoutStyle) -> Result<bool, LayoutError> {
        self.alive(node)?;
        if let Some(previous) = self.styles.get(&node) {
            // The out-of-band answer only: a fresh style cannot know it was ever given, so it is carried forward. What the style says about being shown is left alone, since OR-ing the two made a node hidden once hidden forever.
            style.logical.display_override = style
                .logical
                .display_override
                .or(previous.logical.display_override);
            style.logical.holds = previous.logical.holds;
            style.logical.scroll_gutter = previous.logical.scroll_gutter;
            style.logical.min_height_override = style
                .logical
                .min_height_override
                .or(previous.logical.min_height_override);
            style.logical.height_share = previous.logical.height_share;
            style.logical.leading_margin = style
                .logical
                .leading_margin
                .or(previous.logical.leading_margin);
            style.logical.least_extent =
                style.logical.least_extent.or(previous.logical.least_extent);
            style.logical.direction = previous.logical.direction;
            if style.rooms == previous.rooms {
                style.settled_room = previous.settled_room;
            }
        }
        let holds = style.logical.holds;
        let style = style.accepted_by(holds)?;
        if self.styles.get(&node) == Some(&style) {
            return Ok(false);
        }
        self.push_style(node, &style);
        self.track(node, style);
        Ok(true)
    }

    /// Replaces `parent`'s children with `children`, in order. Used by reactive lists to insert, move, and drop item nodes as their source collection changes.
    ///
    /// Only the run of children between the first and the last that changed is touched, so a list of many rows that gains one costs no more than a list of few does.
    pub fn set_children(&mut self, parent: NodeId, children: &[NodeId]) -> Result<(), LayoutError> {
        self.alive(parent)?;
        let Some((replaced, arriving)) = changed_run(self.tree.children(parent), children) else {
            return Ok(());
        };
        let arriving = children[arriving].to_vec();
        for &child in &arriving {
            self.alive(child)?;
        }
        self.tree.replace_children(parent, replaced, &arriving);
        self.refit(self.tree.in_flow(&arriving), true);
        if self.tree.has_measure(parent) {
            self.redirected.extend(arriving.iter().copied());
        }
        self.redirect_each(arriving);
        Ok(())
    }

    /// Appends `child` to `parent`'s existing children (unlike [`set_children`](Self::set_children), which replaces them). Used to attach an overlay's out-of-flow content to the layout root without touching the root's other children.
    pub fn add_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), LayoutError> {
        self.alive(parent)?;
        self.alive(child)?;
        self.leave_parent(child);
        self.tree.add_child(parent, child);
        self.refit(self.tree.in_flow(&[child]), true);
        self.redirect(child);
        if self.tree.has_measure(parent) {
            self.redirected.insert(child);
        }
        Ok(())
    }

    /// Takes `child` out of the node that holds it, marking that node dirty, so adding it somewhere else moves it rather than leaving it in two child lists. A freed node, or one held by nothing, is left as it is.
    fn leave_parent(&mut self, child: NodeId) {
        if !self.live.contains(&child) {
            return;
        }
        if let Some(previous) = self.tree.parent(child) {
            self.tree.remove_child(previous, child);
        }
    }

    /// Detaches `child` from `parent` (does not free it — call [`remove`](Self::remove) afterwards to release the node).
    pub fn remove_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), LayoutError> {
        self.alive(parent)?;
        self.alive(child)?;
        self.tree.remove_child(parent, child);
        Ok(())
    }

    /// Gives the scroll container `host`, which [`new_scroll`](Self::new_scroll) made, the `content` it scrolls, as its only child. A walk stops at the content and reports it instead, since it is placed in a space of its own (see [`walk_in_view`](Self::walk_in_view)).
    pub fn set_scroll_content(&mut self, host: NodeId, content: NodeId) -> Result<(), LayoutError> {
        self.alive(host)?;
        self.alive(content)?;
        if self.current_style(host).logical.holds != Holds::Scrolled {
            return Err(LayoutError::Engine(format!(
                "node {host:?} is not a scroll container"
            )));
        }
        self.tree.mark_scroll_content(content);
        let held = 0..self.tree.children(host).len();
        self.tree.replace_children(host, held, &[content]);
        self.scroll_contents.insert(content);
        self.redirect(content);
        Ok(())
    }

    /// Keeps `width` beside the content of the scroll container `host` for its vertical bar: the content is laid out that much narrower, and its box stays the host's.
    pub fn set_scroll_gutter(&mut self, host: NodeId, width: f32) {
        self.mutate_style(host, |style| style.logical.scroll_gutter = width);
    }

    /// Whether `node` is the content of a scroll container, laid out inside it but walked as a root of its own.
    pub fn is_scroll_content(&self, node: NodeId) -> bool {
        self.scroll_contents.contains(&node)
    }

    /// The node's style, or `None` once it has been freed — the read-side twin of [`alive`](Self::alive).
    fn style_of(&self, node: NodeId) -> Option<&taffy::Style> {
        if !self.live.contains(&node) {
            return None;
        }
        Some(self.tree.style(node))
    }

    /// An error, rather than a panic, for a node that has been freed.
    ///
    /// Every mutator goes through this because a widget can legitimately outlive its node: a `Segment` holds the widget so a re-render mid-dispatch can still flatten it, so an effect registered with the widget may fire once after the list that held it dropped the node. Taffy indexes its slot map directly and would panic on that id — and these all return `Result` already, so the honest answer to "attach a node that is gone" is the error the signature promises. The read-only queries take the same view (`is_size_auto` and friends already fall back rather than fail).
    fn alive(&self, node: NodeId) -> Result<(), LayoutError> {
        if self.live.contains(&node) {
            Ok(())
        } else {
            Err(LayoutError::Engine(format!(
                "node {node:?} no longer exists"
            )))
        }
    }

    /// Frees a node (and its measure context) from the tree. The caller must have already detached it from its parent (via [`set_children`](Self::set_children)); a removed node id must not be used again.
    ///
    /// **Freeing one twice is a no-op, not a crash.** Two owners can reach the same node without seeing each other — a `ReactiveList` reconciling away a row it no longer has, and the row's own owner being disposed — and both are right to free what they held. Taffy panics on a key it has already handed back (`invalid SlotMap key`), so the second free took the process down with it.
    pub fn remove(&mut self, node: NodeId) {
        if self.alive(node).is_err() {
            return;
        }
        self.forget(node);
        self.tree.remove(node);
    }

    /// The nodes `node` currently holds, in order; empty once it has been freed.
    pub fn children(&self, node: NodeId) -> Vec<NodeId> {
        if self.alive(node).is_err() {
            return Vec::new();
        }
        self.tree.children(node).to_vec()
    }

    /// Whether `node` is still held by this engine.
    pub fn is_alive(&self, node: NodeId) -> bool {
        self.live.contains(&node)
    }

    /// How many nodes this engine holds.
    pub fn node_count(&self) -> usize {
        self.live.len()
    }

    /// Marks `node` and its ancestors stale, so the next [`compute_layout`](Self::compute_layout) lays them out again.
    pub fn mark_dirty(&mut self, node: NodeId) -> Result<(), LayoutError> {
        self.alive(node)?;
        self.tree.mark_dirty(node);
        Ok(())
    }

    /// Marks every leaf that sizes itself by measuring its content stale, for when what measures it has started answering differently — a face arrived, so text that was measured in a fallback measures in the face now.
    pub fn mark_measured_dirty(&mut self) {
        let measured: Vec<NodeId> = self
            .live
            .iter()
            .copied()
            .filter(|&node| self.tree.has_measure(node))
            .collect();
        for node in measured {
            self.tree.mark_dirty(node);
        }
    }

    /// Whether the node's `width`/`height` are `auto`.
    pub fn is_size_auto(&self, node: NodeId) -> (bool, bool) {
        match self.style_of(node) {
            Some(s) => (s.size.width.is_auto(), s.size.height.is_auto()),
            None => (false, false),
        }
    }

    /// Sets the node's width to a definite length, or back to `auto` when `None`.
    pub fn set_width(&mut self, node: NodeId, width: Option<f32>) {
        self.mutate_style(node, |style| style.set_definite_width(width));
    }

    /// Sets the node's height to a definite length, or back to `auto` when `None`.
    pub fn set_height(&mut self, node: NodeId, height: Option<f32>) {
        self.mutate_style(node, |style| style.set_definite_height(height));
    }

    /// Sets the node's minimum height to a definite length, or clears it (`auto`) when `None`. Lets a content-measured leaf (e.g. a code editor's text area) fill a viewport it would otherwise underflow.
    pub fn set_min_height(&mut self, node: NodeId, height: Option<f32>) {
        self.mutate_style(node, |style| {
            style.logical.min_height_override = height;
        });
    }

    /// Lays `node` out at `fraction` of the height it would take, everything it holds laid out whole inside it, or as tall as it takes again with `None`: a box opening or shutting over a few frames.
    pub fn set_height_share(&mut self, node: NodeId, fraction: Option<f32>) {
        self.mutate_style(node, |style| {
            style.logical.height_share = fraction.map(|fraction| fraction.clamp(0.0, 1.0));
        });
    }

    /// The share of its height [`set_height_share`](Self::set_height_share) last laid `node` out at, `None` for a node as tall as it takes.
    pub fn height_share(&self, node: NodeId) -> Option<f32> {
        self.styles
            .get(&node)
            .and_then(|style| style.logical.height_share)
    }

    /// Whether layout kept room for the top and for the bottom of the frame of `node`: always but on a surface of whole cells, for a [`bordered`](LayoutStyle::bordered) box framed at its sides alone or ruled on other edges. What is drawn on an edge with no room strikes through the lines the box holds.
    pub fn frames_rows(&self, node: NodeId) -> (bool, bool) {
        let bordered = self
            .styles
            .get(&node)
            .is_some_and(|style| style.logical.bordered.is_some());
        let Some(style) = self
            .style_of(node)
            .filter(|_| bordered && !self.grid.is_unit())
        else {
            return (true, true);
        };
        let roomy = |border, padding| length_of(border) + length_of(padding) >= self.grid.y();
        (
            roomy(style.border.top, style.padding.top),
            roomy(style.border.bottom, style.padding.bottom),
        )
    }

    /// Whether the node sticks to the edges of the view it is seen through: what stacks it above the boxes beside it, as a document stacks a `position: sticky` box.
    pub fn is_sticky(&self, node: NodeId) -> bool {
        self.sticky.contains_key(&node)
    }

    /// Whether `node` takes no part in layout, as a loop or a branch does, its children laid out by the box above it: hidden or not.
    pub fn is_contents(&self, node: NodeId) -> bool {
        self.is_alive(node) && self.tree.is_contents(node)
    }

    /// How high `node` stacks among the boxes beside it: one that takes no part in layout as what it stands for does.
    pub fn stacking_level(&self, node: NodeId) -> StackingLevel {
        if self.is_sticky(node) {
            return StackingLevel::Stuck;
        }
        if !self.is_alive(node) || !self.tree.passes_through(node) {
            return StackingLevel::Flow;
        }
        let standing = self.tree.children(node).iter().copied();
        let mut levels = standing
            .filter(|&child| !self.tree.stands_nowhere(child))
            .map(|child| self.stacking_level(child));
        match levels.next() {
            Some(first) if levels.all(|level| level == first) => first,
            Some(_) => StackingLevel::Mixed,
            None => StackingLevel::Flow,
        }
    }

    /// Sets how far the box laying the node out moves its leading edge on that box's main axis (`top` for a column; for a row, whichever horizontal edge the row is laid out from): `px` added to the margin the node declares there, the other edges untouched. The edge follows that box as its style changes or the node moves to another. A transparent `for … gap:N` uses this to space its items by a gap without a container of its own, each item carrying the gap as a margin instead, and a joined box to overlap its controls' frames, each keeping the clearance it declares.
    pub fn set_leading_margin(&mut self, node: NodeId, px: f32) {
        self.mutate_style(node, |style| {
            style.logical.leading_margin = Some(px);
        });
    }

    /// Keeps the node at least `px` long along a row, or a column where `is_row` is `false`, over whatever shorter minimum it declares: a joined box keeps each control it holds long enough to point at beside what its neighbors cover of it.
    pub fn set_least_extent(&mut self, node: NodeId, is_row: bool, px: f32) {
        self.mutate_style(node, |style| {
            style.logical.least_extent = Some((is_row, px));
        });
    }

    /// Whether this node is itself out of layout flow. Says nothing about its ancestors — [`walk`](Self::walk) carries that down as it descends, and a caller asking about one node has to climb for itself.
    pub fn is_display_none(&self, node: NodeId) -> bool {
        self.style_of(node)
            .map(|s| s.display == taffy::Display::None)
            .unwrap_or(false)
    }

    /// Toggles a node in or out of layout flow. A hidden node (`Display::None`) takes no space and lays out none of its subtree; a visible node returns to whichever `display` it declared. Used for responsive show/hide (e.g. collapsing a sidebar on narrow windows).
    pub fn set_display(&mut self, node: NodeId, visible: bool) {
        self.mutate_style(node, |style| {
            style.logical.display_override = Some(visible);
        });
    }

    /// Lays out the tree under `root` in the room given, in logical pixels, and leaves each node's box for [`layout`](Self::layout) to read.
    pub fn compute_layout(
        &mut self,
        root: NodeId,
        available_width: AvailableSpace,
        available_height: AvailableSpace,
    ) -> Result<(), LayoutError> {
        self.alive(root)?;
        self.reopen_rooms();
        self.compute(root, available_width, available_height);
        while self.settle_rooms() {
            self.compute(root, available_width, available_height);
        }
        Ok(())
    }

    /// Lets each node with a choice of rooms that has to be laid out again ask for its size anew, in the least box covering both.
    fn reopen_rooms(&mut self) {
        let reopened: Vec<NodeId> = self
            .choosing_room
            .iter()
            .copied()
            .filter(|&node| self.tree.is_dirty(node) && self.settled_room(node).is_some())
            .collect();
        for node in reopened {
            self.lay_out_in(node, None);
        }
    }

    /// Caps each node that turned out to fit neither of its rooms to the one it takes, answering whether any has to be laid out again for it.
    fn settle_rooms(&mut self) -> bool {
        let capped: Vec<(NodeId, Size)> = self
            .choosing_room
            .iter()
            .filter_map(|&node| {
                let laid_out = !self.tree.is_dirty(node) && self.settled_room(node).is_none();
                let rooms = self.styles.get(&node)?.rooms.filter(|_| laid_out)?;
                let size = self.tree.layout(node).size;
                let room = rooms.capping(Size::new(size.width, size.height))?;
                Some((node, room))
            })
            .collect();
        for &(node, room) in &capped {
            self.lay_out_in(node, Some(room));
        }
        !capped.is_empty()
    }

    fn settled_room(&self, node: NodeId) -> Option<Size> {
        self.styles.get(&node)?.settled_room
    }

    fn lay_out_in(&mut self, node: NodeId, room: Option<Size>) {
        self.mutate_style(node, |style| style.settled_room = room);
        self.redirected.insert(node);
    }

    fn compute(
        &mut self,
        root: NodeId,
        available_width: AvailableSpace,
        available_height: AvailableSpace,
    ) {
        self.tree.compute(
            root,
            taffy::geometry::Size {
                width: available_width,
                height: available_height,
            },
            |mut inputs, context, style, held| {
                // A box narrower than its own padding hands what it stretches less than no room, which no box is laid out in.
                inputs.known_dimensions =
                    (inputs.known_dimensions).map(|side| side.map(|px| px.max(0.0)));
                let containing_width = inputs.parent_size.width;
                let placing = inputs.run_mode == taffy::RunMode::PerformLayout;
                // Taffy 0.17 measures a flex item across its parent's axis in the room the parent offers, even when its width is its content's own.
                let unwrapped = style.size.width == taffy::Dimension::max_content();
                let top = style
                    .padding
                    .top
                    .resolve_or_zero(containing_width, |_, _| 0.0)
                    + style
                        .border
                        .top
                        .resolve_or_zero(containing_width, |_, _| 0.0);
                let bottom = style
                    .padding
                    .bottom
                    .resolve_or_zero(containing_width, |_, _| 0.0)
                    + style
                        .border
                        .bottom
                        .resolve_or_zero(containing_width, |_, _| 0.0);
                let height = inputs
                    .known_dimensions
                    .height
                    .filter(|_| placing)
                    .map(|height| (height - top - bottom).max(0.0));
                let mut answer = Measured::default();
                let mut output = taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |known, available| {
                        let Some(measure) = context else {
                            return taffy::geometry::Size::ZERO;
                        };
                        let width = match (known.width, unwrapped) {
                            (Some(width), _) => AvailableSpace::Definite(width),
                            (None, true) => AvailableSpace::MaxContent,
                            (None, false) => available.width,
                        };
                        answer = measure(MeasureInput {
                            width,
                            containing_width,
                            placing,
                            height,
                            held,
                        });
                        taffy::geometry::Size {
                            width: known.width.unwrap_or(answer.width),
                            height: known.height.unwrap_or(answer.height),
                        }
                    },
                );
                output.baselines.first = answer.baseline.map(|baseline| top + baseline);
                (output, answer.placed)
            },
        );
    }

    /// The content box a leaf that measures itself was laid out to, or `None` for any other node: what a document has to be told, since it cannot measure what such a leaf draws.
    pub fn measured_content(&self, node: NodeId) -> Option<Size> {
        self.alive(node).ok()?;
        if !self.tree.has_measure(node) {
            return None;
        }
        let layout = self.tree.layout(node);
        let (padding, border) = (layout.padding, layout.border);
        Some(Size::new(
            (layout.size.width - padding.left - padding.right - border.left - border.right)
                .max(0.0),
            (layout.size.height - padding.top - padding.bottom - border.top - border.bottom)
                .max(0.0),
        ))
    }

    /// Whether `node` needs laying out again; `false` for a node that is gone.
    pub fn is_dirty(&self, node: NodeId) -> bool {
        self.live.contains(&node) && self.tree.is_dirty(node)
    }

    /// The box layout gave `node` as of the last [`compute_layout`](Self::compute_layout): its origin relative to its parent, and its size, in logical pixels.
    pub fn layout(&self, node: NodeId) -> Result<geometry_core::Rect, LayoutError> {
        self.alive(node)?;
        let layout = self.tree.layout(node);
        let laid = self.laid_out_box(node, layout);
        Ok(geometry_core::Rect::new(
            layout.location.x + laid.x,
            layout.location.y,
            laid.width,
            laid.height,
        ))
    }

    /// The box layout gave `node`, measured from where it was laid out, except for a scroll container's content, which covers everything it holds, each child in the flow with its margin and the padding after it, on the side its host scrolls toward: a block box fills its host's width however far its children run past it, so a line that does not wrap would otherwise leave nothing to scroll to. Under a host read right to left, that side is the left, where a line's end runs out, so the box starts left of where it was laid out.
    fn laid_out_box(&self, node: NodeId, layout: &taffy::Layout) -> geometry_core::Rect {
        if !self.scroll_contents.contains(&node) {
            return geometry_core::Rect::new(0.0, 0.0, layout.size.width, layout.size.height);
        }
        let leftward = self
            .tree
            .parent(node)
            .is_some_and(|host| self.tree.style(host).direction == taffy::Direction::Rtl);
        let mut left = 0.0f32;
        let mut right = layout.size.width;
        let mut bottom = layout.size.height;
        for &child in self.tree.children(node) {
            if self.scroll_contents.contains(&child) || self.tree.stands_nowhere(child) {
                continue;
            }
            let at = self.tree.layout(child);
            let around = if self.tree.style(child).position == taffy::Position::Absolute {
                taffy::Rect::zero()
            } else {
                at.margin + layout.padding
            };
            let reach = self.tree.reach(child);
            if leftward {
                left = left
                    .min(at.location.x - around.left)
                    .min(at.location.x + reach.left);
            } else {
                right = right
                    .max(at.location.x + at.size.width + around.right)
                    .max(at.location.x + reach.right);
            }
            bottom = bottom
                .max(at.location.y + at.size.height + around.bottom)
                .max(at.location.y + reach.bottom);
        }
        geometry_core::Rect::new(left, 0.0, right - left, bottom)
    }

    /// The size `node` was laid out at before its edges were rounded to whole pixels, which takes up to a pixel off a box sized by what it holds, and makes the same box a pixel taller or shorter from one place to the next, since where it ends depends on where it starts.
    pub fn unrounded_size(&self, node: NodeId) -> Result<Size, LayoutError> {
        self.alive(node)?;
        let size = self.tree.unrounded_layout(node).size;
        Ok(Size::new(size.width, size.height))
    }

    /// The padding, margin, border and gap layout resolved for `node`, as of the last [`compute_layout`](Self::compute_layout).
    ///
    /// Read from what taffy computed rather than from the declared style, so a logical edge is already on its physical side, a percentage is already pixels, and a leading margin placed by the parent is included. A percentage gap is taken against the box's content area, as CSS does.
    pub fn box_model(&self, node: NodeId) -> Result<geometry_core::BoxModel, LayoutError> {
        use taffy::ResolveOrZero;

        self.alive(node)?;
        let layout = self.tree.layout(node);
        let style = self.tree.style(node);
        let insets = |rect: taffy::Rect<f32>| {
            geometry_core::Insets::new(rect.top, rect.right, rect.bottom, rect.left)
        };
        let content = Size::new(
            (layout.size.width
                - layout.padding.left
                - layout.padding.right
                - layout.border.left
                - layout.border.right)
                .max(0.0),
            (layout.size.height
                - layout.padding.top
                - layout.padding.bottom
                - layout.border.top
                - layout.border.bottom)
                .max(0.0),
        );
        let no_calc = |_: taffy::CalcHandle, _: f32| 0.0;
        Ok(geometry_core::BoxModel {
            padding: insets(layout.padding),
            margin: insets(layout.margin),
            border: insets(layout.border),
            gap: Size::new(
                style
                    .gap
                    .width
                    .resolve_or_zero(Some(content.width), no_calc),
                style
                    .gap
                    .height
                    .resolve_or_zero(Some(content.height), no_calc),
            ),
        })
    }

    /// Every node under `root`, top-down, at the root-relative rect layout gave it; `f` returns whether to descend. Sticky nodes are left where layout put them — see [`walk_in_view`](Self::walk_in_view). A scroll container's content is not walked: it is a root of its own.
    pub fn walk<F>(&self, root: NodeId, f: &mut F) -> Result<(), LayoutError>
    where
        F: FnMut(NodeId, geometry_core::Rect) -> bool,
    {
        self.alive(root)?;
        self.visit(
            self.root_visit(root)?,
            None,
            f,
            &mut Walked::default(),
            None,
        )
    }

    /// [`walk`](Self::walk), with every sticky node displaced for `view` — the root-relative rect the tree is seen through, such as a scroll viewport's visible window over its content — and its subtree displaced with it.
    ///
    /// Returns the outermost sticky nodes it met, so that when only the view moves [`walk_anchor`](Self::walk_anchor) can place their subtrees again without walking the rest of the tree, which does not move. A layout root is never sticky itself: it has no containing block to stick within.
    ///
    /// Also returns the content of every shown scroll container it passed, for the caller to walk as a root of its own: that content is placed in the space its scroll offset indexes into, which starts at the container's own top-left corner while nothing is scrolled, and stands there inside the container's padding.
    pub fn walk_in_view<F>(
        &self,
        root: NodeId,
        view: geometry_core::Rect,
        f: &mut F,
    ) -> Result<Walked, LayoutError>
    where
        F: FnMut(NodeId, geometry_core::Rect) -> bool,
    {
        self.alive(root)?;
        let view = self.sticking_view(root, view);
        let mut walked = Walked::default();
        self.visit(self.root_visit(root)?, Some(view), f, &mut walked, None)?;
        Ok(walked)
    }

    /// [`walk_in_view`](Self::walk_in_view) for a caller that keeps what each walk of `root` reported, such as the signals a layout is published through: reaches only what moved since the last time `root` was walked this way, every node the first time, and every sticky node when `view` changed since.
    ///
    /// A subtree is passed over when no layout pass since moved anything in it, its root is not sticky, and it is placed from where it was placed before: everything in it would come out where it did. The anchors it returns are still every outermost sticky node under `root`, those found in what it passed over included.
    pub fn walk_moved<F>(
        &mut self,
        root: NodeId,
        view: geometry_core::Rect,
        f: &mut F,
    ) -> Result<Walked, LayoutError>
    where
        F: FnMut(NodeId, geometry_core::Rect) -> bool,
    {
        self.alive(root)?;
        let view = self.sticking_view(root, view);
        self.walks_made += 1;
        let walk = self.walks_made;
        let last = self.walks.remove(&root);
        let toward_sticky: Option<FxHashSet<NodeId>> =
            last.as_ref().filter(|last| last.view != view).map(|last| {
                last.anchors
                    .iter()
                    .filter(|anchor| self.is_alive(anchor.node))
                    .flat_map(|anchor| self.climb(anchor.node, root))
                    .collect()
            });
        let placing = Placing {
            since: last.as_ref().map(|last| last.pass),
            walk,
            toward_sticky: toward_sticky.as_ref(),
        };
        let mut walked = Walked::default();
        self.visit(
            self.root_visit(root)?,
            Some(view),
            f,
            &mut walked,
            Some(placing),
        )?;
        if let Some(last) = last {
            let passed_over: Vec<StickyAnchor> = last
                .anchors
                .into_iter()
                .filter(|anchor| self.still_anchors(anchor, root, walk))
                .collect();
            walked.anchors.extend(passed_over);
        }
        self.walks.insert(
            root,
            RootWalk {
                pass: self.tree.rounding_passes(),
                view,
                anchors: walked.anchors.clone(),
            },
        );
        Ok(walked)
    }

    /// `node` and the nodes above it, up to but not including `root`.
    fn climb(&self, node: NodeId, root: NodeId) -> Vec<NodeId> {
        let mut path = Vec::new();
        let mut at = Some(node);
        while let Some(node) = at.filter(|&node| node != root) {
            path.push(node);
            at = self.tree.parent(node);
        }
        path
    }

    /// Whether `anchor`, found by an earlier walk of `root` and not reached by walk `walk`, is still an outermost sticky node under `root`: in a subtree that walk passed over, and so where it was.
    fn still_anchors(&self, anchor: &StickyAnchor, root: NodeId, walk: u64) -> bool {
        if !self.is_sticky(anchor.node) || self.tree.placed_in(anchor.node) == walk {
            return false;
        }
        let mut at = anchor.node;
        loop {
            let Some(parent) = self.tree.parent(at) else {
                return false;
            };
            if parent == root {
                return true;
            }
            if self.is_sticky(parent) || self.scroll_contents.contains(&parent) {
                return false;
            }
            at = parent;
        }
    }

    /// The rect `root` is at when walked as a root: where layout put it, or, for a scroll container's content, its own box inside the container's padding, which starts left of there where its host scrolls toward the left.
    pub fn root_rect(&self, root: NodeId) -> Result<geometry_core::Rect, LayoutError> {
        self.alive(root)?;
        if self.is_scroll_content(root) {
            let laid = self.laid_out_box(root, self.tree.layout(root));
            let (x, y) = self.scroll_start(root);
            return Ok(geometry_core::Rect::new(
                laid.x + x,
                laid.y + y,
                laid.width,
                laid.height,
            ));
        }
        self.layout(root)
    }

    /// All that the scroll container showing `content` scrolls, in the space its scroll offset indexes into: the content with the container's padding around it on every edge, which scrolls with it as the padding of an overflow box does in CSS. An error for a node that is no scroll container's content.
    pub fn scroll_extent(&self, content: NodeId) -> Result<geometry_core::Rect, LayoutError> {
        self.alive(content)?;
        if !self.is_scroll_content(content) {
            return Err(LayoutError::Engine(format!(
                "node {content:?} is not the content of a scroll container"
            )));
        }
        let shown = self.root_rect(content)?;
        let around = self.scroll_padding(content);
        Ok(geometry_core::Rect::new(
            shown.x - around.left,
            shown.y - around.top,
            around.left + shown.width + around.right,
            around.top + shown.height + around.bottom,
        ))
    }

    /// Whether `content`, a scroll container's, holds something that runs past its own box, as a line that does not wrap does: a document scrolls to where that ends, leaving out the padding layout keeps after it.
    pub fn runs_past_its_box(&self, content: NodeId) -> Result<bool, LayoutError> {
        let shown = self.root_rect(content)?;
        let laid = self.tree.layout(content).size;
        Ok(shown.width > laid.width || shown.height > laid.height)
    }

    /// The padding the scroll container showing `content` keeps around it; none for a node that is no scroll container's content.
    fn scroll_padding(&self, content: NodeId) -> taffy::Rect<f32> {
        self.tree
            .parent(content)
            .filter(|_| self.is_scroll_content(content))
            .map_or(taffy::Rect::zero(), |host| self.tree.layout(host).padding)
    }

    /// Where the box of `content`, a scroll container's, starts in the space its scroll offset indexes into: inside the container's padding, against the edge its host is read from, so one wider than the host runs on toward the edge the host is read to.
    fn scroll_start(&self, content: NodeId) -> (f32, f32) {
        let around = self.scroll_padding(content);
        let host = self
            .tree
            .parent(content)
            .filter(|&host| self.tree.style(host).direction == taffy::Direction::Rtl);
        let past = host.map_or(0.0, |host| {
            let host = self.tree.layout(host);
            let room = host.size.width - host.scrollbar_size.width - around.left - around.right;
            room - self.tree.layout(content).size.width
        });
        (around.left + past, around.top)
    }

    /// What the sticky nodes under `root` stick to the edges of while it is seen through `view`: the view, inside the padding of the scroll container showing `root`, as a document has it.
    fn sticking_view(&self, root: NodeId, view: geometry_core::Rect) -> geometry_core::Rect {
        let around = self.scroll_padding(root);
        geometry_core::Rect::new(
            view.x + around.left,
            view.y + around.top,
            (view.width - around.left - around.right).max(0.0),
            (view.height - around.top - around.bottom).max(0.0),
        )
    }

    fn root_visit(&self, root: NodeId) -> Result<Visit, LayoutError> {
        let mut visit = Visit::root(root);
        if self.is_scroll_content(root) {
            let location = self.tree.layout(root).location;
            let (x, y) = self.scroll_start(root);
            visit.origin = (x - location.x, y - location.y);
        }
        Ok(visit)
    }

    /// Places the subtree `anchor` names under `root` for a new `view`, as [`walk_in_view`](Self::walk_in_view) would have, and returns how far it displaced each sticky node in it. Only valid while the layout it came from is: a relayout can move what stands above the anchor.
    pub fn walk_anchor<F>(
        &self,
        root: NodeId,
        anchor: &StickyAnchor,
        view: geometry_core::Rect,
        f: &mut F,
    ) -> Result<Vec<Displaced>, LayoutError>
    where
        F: FnMut(NodeId, geometry_core::Rect) -> bool,
    {
        self.alive(anchor.node)?;
        let view = self.sticking_view(root, view);
        let first = Visit {
            node: anchor.node,
            origin: anchor.origin,
            container: Some(anchor.container),
            hidden: false,
            inside_sticky: false,
        };
        let mut walked = Walked::default();
        self.visit(first, Some(view), f, &mut walked, None)?;
        Ok(walked.displaced)
    }

    fn visit<F>(
        &self,
        first: Visit,
        view: Option<geometry_core::Rect>,
        f: &mut F,
        walked: &mut Walked,
        placing: Option<Placing<'_>>,
    ) -> Result<(), LayoutError>
    where
        F: FnMut(NodeId, geometry_core::Rect) -> bool,
    {
        let mut stack = Vec::with_capacity(64);
        stack.push(first);

        while let Some(visit) = stack.pop() {
            let layout = self.tree.layout(visit.node);
            let hidden =
                visit.hidden || self.tree.style(visit.node).display == taffy::Display::None;
            let (lead, w, h) = if hidden {
                (0.0, 0.0, 0.0)
            } else {
                let laid = self.laid_out_box(visit.node, layout);
                (laid.x, laid.width, laid.height)
            };
            let mut x = visit.origin.0 + layout.location.x;
            let mut y = visit.origin.1 + layout.location.y;

            let sticky = match (view, visit.container, self.sticky.get(&visit.node)) {
                (Some(view), Some(container), Some(insets)) if !hidden => {
                    Some((view, container, insets))
                }
                _ => None,
            };
            if let Some(placing) = placing {
                self.tree.note_placed(
                    visit.node,
                    PlacedFrom {
                        origin: visit.origin,
                        hidden: visit.hidden,
                        sticky: sticky.is_some(),
                    },
                    placing.walk,
                );
            }
            if let Some((view, container, insets)) = sticky {
                if !visit.inside_sticky {
                    walked.anchors.push(StickyAnchor {
                        node: visit.node,
                        origin: visit.origin,
                        container,
                    });
                }
                let (dx, dy) = crate::sticky::displacement(
                    insets,
                    geometry_core::Rect::new(x + lead, y, w, h),
                    layout.margin,
                    container,
                    view,
                );
                walked.displaced.push(Displaced {
                    node: visit.node,
                    by: (dx, dy),
                });
                x += dx;
                y += dy;
            }

            if f(visit.node, geometry_core::Rect::new(x + lead, y, w, h)) {
                let inset_x = layout.border.left + layout.padding.left;
                let inset_y = layout.border.top + layout.padding.top;
                let content = geometry_core::Rect::new(
                    x + lead + inset_x,
                    y + inset_y,
                    (w - inset_x - layout.border.right - layout.padding.right).max(0.0),
                    (h - inset_y - layout.border.bottom - layout.padding.bottom).max(0.0),
                );
                let base = stack.len();
                for &child in self.tree.children(visit.node) {
                    if self.scroll_contents.contains(&child) {
                        if !hidden {
                            walked.scroll_contents.push(child);
                        }
                        continue;
                    }
                    let from = PlacedFrom {
                        origin: (x, y),
                        hidden,
                        sticky: false,
                    };
                    let beneath_sticky = visit.inside_sticky || sticky.is_some();
                    if placing
                        .is_some_and(|placing| self.unmoved(child, from, beneath_sticky, placing))
                    {
                        continue;
                    }
                    stack.push(Visit {
                        node: child,
                        origin: (x, y),
                        container: Some(content),
                        hidden,
                        inside_sticky: beneath_sticky,
                    });
                }
                stack[base..].reverse();
            }
        }
        Ok(())
    }

    /// Whether a walk placing as `placing` says can pass over `node`, placed from `from`: nothing in it moved since the last such walk, it is placed from where it was, it neither is nor was sticky, and, when the view moved, it neither holds nor is held by a sticky node: those move with the view however still the rest stands.
    fn unmoved(
        &self,
        node: NodeId,
        from: PlacedFrom,
        beneath_sticky: bool,
        placing: Placing<'_>,
    ) -> bool {
        let view_moved = placing.toward_sticky.is_some();
        placing
            .since
            .is_some_and(|since| self.tree.moved_in(node) <= since)
            && self.tree.placed_from(node) == Some(from)
            && !self.is_sticky(node)
            && !(view_moved && beneath_sticky)
            && !placing
                .toward_sticky
                .is_some_and(|toward| toward.contains(&node))
    }
}

/// What a walk that keeps its last placements needs: the rounding pass of the last walk of the same root, if there was one, this walk's number, which it stamps every node it reaches with, and, when the view moved since, the nodes on the way to the sticky ones that walk found, which it cannot pass over any more than what is under a sticky node.
#[derive(Clone, Copy)]
struct Placing<'a> {
    since: Option<u64>,
    walk: u64,
    toward_sticky: Option<&'a FxHashSet<NodeId>>,
}

/// What the last [`walk_moved`](LayoutEngine::walk_moved) of a root left to compare the next one with.
struct RootWalk {
    /// The rounding pass it walked after.
    pass: u64,
    view: geometry_core::Rect,
    /// Every outermost sticky node under the root, as of that walk.
    anchors: Vec<StickyAnchor>,
}

/// One node a walk has still to reach, with what it has worked out above it.
struct Visit {
    node: NodeId,
    /// Where the parent's border box ended up, which the node's layout location is relative to.
    origin: (f32, f32),
    /// The parent's content box: a sticky node's containing block. `None` at a layout root.
    container: Option<geometry_core::Rect>,
    /// Taffy stops laying out the subtree under a `display:none` ancestor, leaving stale layouts, so widgets drawing at fixed coordinates would still paint. The whole subtree is forced to a zero size instead.
    hidden: bool,
    /// Under a sticky node, whose displacement this node already carries.
    inside_sticky: bool,
}

impl Visit {
    fn root(node: NodeId) -> Self {
        Self {
            node,
            origin: (0.0, 0.0),
            container: None,
            hidden: false,
            inside_sticky: false,
        }
    }
}

/// What [`LayoutEngine::walk_in_view`] met that its caller has more to do with.
#[derive(Debug, Default)]
pub struct Walked {
    /// The outermost sticky nodes, to place again when only the view moves.
    pub anchors: Vec<StickyAnchor>,
    /// The content of every shown scroll container, each to be walked as a root of its own.
    pub scroll_contents: Vec<NodeId>,
    /// Every sticky node met, with how far it was moved from where layout put it.
    pub displaced: Vec<Displaced>,
}

/// How far a walk moved a sticky node from its place in the flow: what takes a box stuck to the edge of a view back to where it sits among its siblings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Displaced {
    /// The sticky node.
    pub node: NodeId,
    /// `(dx, dy)`, in the tree's own coordinates.
    pub by: (f32, f32),
}

/// How high a box stacks among those beside it, the lowest first: see [`LayoutEngine::stacking_level`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StackingLevel {
    /// Where the order it is given in puts it.
    Flow,
    /// Above those: it takes no part in layout, as a loop or a branch does, and some of the boxes it stands for stick.
    Mixed,
    /// Above every other: it sticks, or every box it stands for does.
    Stuck,
}

/// A sticky node no other sticky node contains, with what a walk had worked out above it: enough to place its subtree again for another view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StickyAnchor {
    node: NodeId,
    origin: (f32, f32),
    container: geometry_core::Rect,
}

impl StickyAnchor {
    /// The sticky node itself.
    pub fn node(&self) -> NodeId {
        self.node
    }
}

impl Default for LayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// The run of `before` that `after` replaces and the run of `after` that replaces it, what comes ahead of each and what follows it being the same in both; `None` where nothing changed.
pub fn changed_run(before: &[NodeId], after: &[NodeId]) -> Option<(Range<usize>, Range<usize>)> {
    if before == after {
        return None;
    }
    let ahead = before
        .iter()
        .zip(after)
        .take_while(|(old, new)| old == new)
        .count();
    let behind = before[ahead..]
        .iter()
        .rev()
        .zip(after[ahead..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    Some((ahead..before.len() - behind, ahead..after.len() - behind))
}

/// The physical edge the boxes a box lays out lead from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LeadingEdge {
    Top,
    Left,
    Right,
}

impl LeadingEdge {
    fn of(host: &taffy::Style) -> Self {
        let rtl = host.direction == taffy::Direction::Rtl;
        let right = match host.flex_direction {
            _ if host.display == taffy::Display::Block => return Self::Top,
            taffy::FlexDirection::Column | taffy::FlexDirection::ColumnReverse => {
                return Self::Top;
            }
            taffy::FlexDirection::Row => rtl,
            taffy::FlexDirection::RowReverse => !rtl,
        };
        match right {
            true => Self::Right,
            false => Self::Left,
        }
    }
}

#[cfg(test)]
#[path = "engine.test.rs"]
mod tests;

#[cfg(test)]
#[path = "engine.idle.test.rs"]
mod idle_tests;

#[cfg(test)]
#[path = "engine.sticky.test.rs"]
mod sticky_tests;

#[cfg(test)]
#[path = "engine.direction.test.rs"]
mod direction_tests;

#[cfg(test)]
#[path = "engine.scroll.test.rs"]
mod scroll_tests;

#[cfg(test)]
#[path = "engine.grid.test.rs"]
mod grid_tests;

#[cfg(test)]
#[path = "engine.content.test.rs"]
mod content_tests;

#[cfg(test)]
#[path = "engine.centering.test.rs"]
mod centering_tests;

#[cfg(test)]
#[path = "engine.contents.test.rs"]
mod contents_tests;

#[cfg(test)]
#[path = "engine.even_columns.test.rs"]
mod even_columns_tests;

#[cfg(test)]
#[path = "engine.holding.test.rs"]
mod holding_tests;

#[cfg(test)]
#[path = "engine.rooms.test.rs"]
mod rooms_tests;

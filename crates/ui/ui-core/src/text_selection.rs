//! Selectable text: a box or a text marked [`selectable`](Selectable::selectable) is one block whose text a person selects with the pointer, a finger and the keyboard, across the spans of a paragraph and from one paragraph to the next, and copies.
//!
//! A surface holds one selection, as a document does: a new one anywhere replaces it, and a primary press anywhere but on the text of a block lets it go. The band behind what is selected is the theme's [`selection`](theme_core::ThemeTokens::selection). The text of a control inside a block is the control's and takes no part, nor does a field's, which selects its own.
//!
//! A document selects and copies its text itself: there a block's element is only marked ([`renderer_core::Element::selectable`]) and the document's own selection does the rest, so nothing here ever holds one.

use std::ops::Range;
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::NodeId;
use layout_reactive::RelayoutHook;
use platform_core::{Key, ModifiersState, NamedKey, TextWay, keyboard_convention};
use reactive_core::{ReadSignal, RwSignal, signal};
use renderer_core::{Span, TextLine, TextStyle};
use rustc_hash::{FxHashMap, FxHashSet};
use ui_tree::EventResult;

use crate::cap_band::CapBandCache;
use crate::caret_keys::{CaretKey, Reach};
use crate::layout_item::LayoutItem;
use crate::text_edit::{
    Granularity, floor_boundary, line_at, next_boundary, next_word_end, prev_boundary,
    prev_word_start, word_at,
};

reactive_core::surface_local! {
    /// Per surface: node ids are minted per surface, and each surface holds a selection of its own.
    slot SELECTIONS: Selections = Selections::default();
    access with_selections, with_selections_ref;
    context TextSelectionContext;
}

#[derive(Default)]
struct Selections {
    blocks: FxHashMap<NodeId, u64>,
    holders: FxHashMap<NodeId, u64>,
    paragraphs: FxHashMap<NodeId, (u64, Rc<Paragraph>)>,
    selected: Option<Selected>,
    banded: Vec<NodeId>,
    /// Keeps the bands on the paragraphs the selection covers as layout moves, brings and takes them, while one is held.
    follows: Option<RelayoutHook>,
    pressed: bool,
    made: u64,
}

/// Forgets every block and paragraph, for a tree being replaced wholesale.
pub(crate) fn reset() {
    // The count goes on, so a cleanup the replaced tree runs later cannot match what the next one registers.
    with_selections(|s| {
        *s = Selections {
            made: s.made,
            ..Selections::default()
        }
    });
}

/// Marks `node` in the registry `of` picks until the owner building it is gone.
fn mark(node: NodeId, of: fn(&mut Selections) -> &mut FxHashMap<NodeId, u64>) {
    let generation = with_selections(|s| {
        s.made += 1;
        let generation = s.made;
        of(s).insert(node, generation);
        generation
    });
    reactive_core::on_cleanup(move || {
        with_selections(|s| {
            let marks = of(s);
            if marks.get(&node) == Some(&generation) {
                marks.remove(&node);
            }
        });
    });
}

/// Makes the text of a box, and of everything inside it, one block a person can select and copy. Every widget with a layout node takes it.
pub trait Selectable: LayoutItem + Sized {
    /// Lets the text of this box and of everything inside it be selected and copied as one block: dragged across with the mouse from one paragraph to the next, a word taken by a double-click and a paragraph by a triple-click, a word by a finger held on it, and, once something is selected, stretched with Shift and the caret keys, all of the block taken with the primary modifier and A, and copied with the primary modifier and C. A block inside another is part of it. The text of a control inside the block stays the control's.
    fn selectable(self) -> Self {
        mark(self.layout_node(), |s| &mut s.blocks);
        self
    }
}

impl<T: LayoutItem> Selectable for T {}

/// Whether `node` itself was marked [`selectable`](Selectable::selectable): what a document marks its element by.
pub(crate) fn is_marked(node: NodeId) -> bool {
    with_selections_ref(|s| s.blocks.contains_key(&node))
}

/// Says the box `node` answers a finger held on it itself, as a long press or a request for its context menu, so a finger held on text inside it selects nothing.
pub(crate) fn answers_long_press(node: NodeId) {
    mark(node, |s| &mut s.holders);
}

/// A text leaf as the selection reads it: what it says, where it is laid out, and what of it is selected now.
pub(crate) struct Paragraph {
    node: NodeId,
    rect: ReadSignal<Rect>,
    content: Rc<dyn Fn() -> String>,
    spans: Option<Rc<dyn Fn() -> Vec<Span>>>,
    style: Rc<dyn Fn() -> TextStyle>,
    cap_band: CapBandCache,
    band: RwSignal<Option<Band>>,
}

/// What of a paragraph is selected: from a byte of it to another, or on through whatever it says last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Band {
    from: usize,
    to: Option<usize>,
}

impl Band {
    /// The bytes of `text` it covers, held to where its letters begin and end.
    fn over(self, text: &str) -> Range<usize> {
        let from = floor_boundary(text, self.from);
        let to = self.to.map_or(text.len(), |to| floor_boundary(text, to));
        from..to.max(from)
    }
}

impl Paragraph {
    /// The paragraph a text leaf on `node`, laid out at `rect`, draws: `content` with `spans` over it in `style`.
    pub(crate) fn new(
        node: NodeId,
        rect: ReadSignal<Rect>,
        content: Rc<dyn Fn() -> String>,
        spans: Option<Rc<dyn Fn() -> Vec<Span>>>,
        style: Rc<dyn Fn() -> TextStyle>,
    ) -> Rc<Self> {
        Rc::new(Self {
            node,
            rect,
            content,
            spans,
            style,
            cap_band: CapBandCache::default(),
            band: signal(None),
        })
    }

    pub(crate) fn text(&self) -> String {
        (self.content)()
    }

    pub(crate) fn spans(&self) -> Option<Vec<Span>> {
        self.spans.as_ref().map(|spans| spans())
    }

    pub(crate) fn has_spans(&self) -> bool {
        self.spans.is_some()
    }

    pub(crate) fn style(&self) -> TextStyle {
        (self.style)()
    }

    /// The leaf's box, as wide as layout made it before rounding its edges to whole pixels wherever that took some off: a line measured to fit is drawn unbroken, overhanging the rounded box by less than a pixel.
    pub(crate) fn set_in(&self) -> Rect {
        let r = self.rect.get();
        if r.width <= 0.0 {
            return r;
        }
        let unrounded = layout_reactive::use_unrounded_width(self.node).unwrap_or(r.width);
        Rect {
            width: r.width.max(unrounded),
            ..r
        }
    }

    /// Where the text sits inside a box `r`, as `(top, height)`: its whole line box drawn, its spans and the room their readings take included, with the cap band of its style centered in the box (see [`CapBandCache::top_in`]).
    pub(crate) fn placed(
        &self,
        r: Rect,
        text: &str,
        spans: Option<&[Span]>,
        style: &TextStyle,
    ) -> (f32, f32) {
        let (_, text_height) = crate::text_metrics::measure_text(text, spans, r.width, style);
        (
            self.cap_band.top_in(r.height, text_height, style),
            text_height,
        )
    }

    /// What of `text`, what the paragraph says, is selected now, subscribing the caller.
    pub(crate) fn selected_in(&self, text: &str) -> Option<Range<usize>> {
        let range = self.band.get()?.over(text);
        (!range.is_empty()).then_some(range)
    }

    fn laid(&self) -> Laid {
        let r = self.set_in();
        let text = self.text();
        let spans = self.spans();
        let style = self.style();
        let (top, height) = self.placed(r, &text, spans.as_deref(), &style);
        Laid::new(text, spans, style, r.width, (r.x, r.y + top), height)
    }
}

/// One paragraph laid out as it is drawn, with its first line's top-left corner at `origin`.
pub(crate) struct Laid {
    text: String,
    spans: Option<Vec<Span>>,
    style: TextStyle,
    width: f32,
    lines: Vec<TextLine>,
    origin: (f32, f32),
    row_h: f32,
}

/// Where a press lands in a paragraph: the offset nearest it, and the start of the cluster under it, whose word a double-click takes.
#[derive(Clone, Copy, Debug)]
struct Hit {
    at: usize,
    under: usize,
}

impl Laid {
    /// `text` with `spans` over it in `style`, broken into lines at `width` and drawn `height` tall from `origin`.
    pub(crate) fn new(
        text: String,
        spans: Option<Vec<Span>>,
        style: TextStyle,
        width: f32,
        origin: (f32, f32),
        height: f32,
    ) -> Self {
        let lines = crate::text_metrics::laid_lines(&text, spans.as_deref(), width, &style);
        let row_h = height / lines.len().max(1) as f32;
        Self {
            text,
            spans,
            style,
            width,
            lines,
            origin,
            row_h,
        }
    }

    fn row_at(&self, x: f32, y: f32) -> usize {
        let under = crate::text_metrics::text_index_at(
            &self.text,
            self.spans.as_deref(),
            self.width,
            &self.style,
            (x - self.origin.0, y - self.origin.1),
        );
        if let Some(under) = under {
            return self.row_of(under);
        }
        let row = ((y - self.origin.1) / self.row_h.max(f32::EPSILON)).floor();
        (row.max(0.0) as usize).min(self.lines.len().saturating_sub(1))
    }

    fn hit(&self, x: f32, y: f32) -> Hit {
        let Some(line) = self.lines.get(self.row_at(x, y)) else {
            return Hit { at: 0, under: 0 };
        };
        let x = x - self.origin.0;
        let Some(cluster) = line
            .clusters
            .iter()
            .find(|cluster| x < cluster.x + cluster.width)
            .or(line.clusters.last())
        else {
            return Hit {
                at: line.range.start,
                under: line.range.start,
            };
        };
        let on_left_half = x < cluster.x + cluster.width / 2.0;
        let at = match on_left_half != cluster.is_rtl() {
            true => cluster.bytes.start,
            false => cluster.bytes.end,
        };
        Hit {
            at: floor_boundary(&self.text, at),
            under: cluster.bytes.start,
        }
    }

    fn row_of(&self, at: usize) -> usize {
        self.lines
            .iter()
            .rposition(|line| line.range.start <= at)
            .unwrap_or(0)
    }

    fn x_of(&self, at: usize) -> f32 {
        let Some(line) = self.lines.get(self.row_of(at)) else {
            return self.origin.0;
        };
        let x = line
            .clusters
            .iter()
            .find_map(|cluster| {
                (cluster.bytes.start == at)
                    .then(|| cluster.leading_x())
                    .or_else(|| (cluster.bytes.end == at).then(|| cluster.trailing_x()))
            })
            .unwrap_or(line.start_x);
        self.origin.0 + x
    }

    fn rtl_at(&self, at: usize) -> bool {
        self.lines.get(self.row_of(at)).is_some_and(|line| line.rtl)
    }

    fn row_middle(&self, row: usize) -> f32 {
        self.origin.1 + (row as f32 + 0.5) * self.row_h
    }

    /// The rects the band behind `range` covers, one for each stretch of a line it holds, where a right-to-left run inside a line splits it.
    pub(crate) fn bands(&self, range: Range<usize>) -> Vec<Rect> {
        let mut bands = Vec::new();
        for (row, line) in self.lines.iter().enumerate() {
            let top = self.origin.1 + row as f32 * self.row_h;
            let mut run: Option<(f32, f32)> = None;
            let mut close = |run: &mut Option<(f32, f32)>| {
                if let Some((left, right)) = run.take() {
                    bands.push(Rect::new(
                        self.origin.0 + left,
                        top,
                        right - left,
                        self.row_h,
                    ));
                }
            };
            for cluster in &line.clusters {
                let inside = cluster.bytes.start < range.end && cluster.bytes.end > range.start;
                match (inside, run.as_mut()) {
                    (true, Some((_, right))) => *right = cluster.x + cluster.width,
                    (true, None) => run = Some((cluster.x, cluster.x + cluster.width)),
                    (false, _) => close(&mut run),
                }
            }
            close(&mut run);
        }
        bands
    }
}

/// A place in a block's text: a paragraph, and a byte of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    paragraph: NodeId,
    at: usize,
}

impl Spot {
    fn start_of(paragraph: NodeId) -> Self {
        Self { paragraph, at: 0 }
    }

    fn end_of(paragraph: &Paragraph) -> Self {
        Self {
            paragraph: paragraph.node,
            at: paragraph.text().len(),
        }
    }
}

/// The selection a surface holds: the block it is in, where it started and where it reaches now.
#[derive(Clone)]
struct Selected {
    block: NodeId,
    /// The block's paragraphs as they were last read, which places one that left among those still there. Read again by [`standing`] before anything is decided by it.
    order: Rc<[NodeId]>,
    anchor: Spot,
    focus: Spot,
    /// The run the press that made it took, which a drag from there never gives up.
    origin: (Spot, Spot),
    /// The x a run of vertical moves keeps to.
    goal_x: Option<f32>,
}

fn paragraph(node: NodeId) -> Option<Rc<Paragraph>> {
    with_selections_ref(|s| s.paragraphs.get(&node).map(|(_, p)| Rc::clone(p)))
}

/// Registers the paragraph a text leaf draws, so a block it is in selects it; withdrawn with the owner that registered it.
pub(crate) fn register(paragraph: &Rc<Paragraph>) {
    let node = paragraph.node;
    let paragraph = Rc::clone(paragraph);
    let generation = with_selections(|s| {
        s.made += 1;
        s.paragraphs.insert(node, (s.made, paragraph));
        s.made
    });
    reactive_core::on_cleanup(move || {
        with_selections(|s| {
            if s.paragraphs
                .get(&node)
                .is_some_and(|(g, _)| *g == generation)
            {
                s.paragraphs.remove(&node);
            }
        });
    });
}

/// The block `node` is selected in: the outermost box at or above it marked selectable, with no control between them. `controls` is every control on the surface, read by the caller once for many paragraphs. A paragraph inside a box set among another's words has none: it is selected, and copied, as part of that one.
fn block_of(node: NodeId, controls: &FxHashSet<NodeId>) -> Option<NodeId> {
    let lineage: Vec<NodeId> = crate::input_region::lineage(node).collect();
    if with_selections_ref(|s| lineage[1..].iter().any(|at| s.paragraphs.contains_key(at))) {
        return None;
    }
    let outermost =
        with_selections_ref(|s| lineage.iter().rposition(|at| s.blocks.contains_key(at)))?;
    lineage[..=outermost]
        .iter()
        .all(|at| !controls.contains(at))
        .then_some(lineage[outermost])
}

fn controls() -> FxHashSet<NodeId> {
    crate::focus::control_nodes().into_iter().collect()
}

/// The paragraphs `block` selects, in the order a reader meets them: every registered one it holds that is shown and inside no control.
fn order_of(block: NodeId) -> Rc<[NodeId]> {
    if crate::input_region::peek_hidden(block) {
        return Rc::from([]);
    }
    paragraphs_in(block, &controls()).into()
}

/// The outermost paragraphs `root` is or holds that are shown and inside no control, in the order a reader meets them. `controls` is every control on the surface.
fn paragraphs_in(root: NodeId, controls: &FxHashSet<NodeId>) -> Vec<NodeId> {
    let mut found = Vec::new();
    crate::input_region::visit_inside(root, |node| {
        if controls.contains(&node) || layout_reactive::peek_display_none(node) {
            return false;
        }
        let is_paragraph = with_selections_ref(|s| s.paragraphs.contains_key(&node));
        if is_paragraph {
            found.push(node);
        }
        !is_paragraph
    });
    found
}

fn index_of(order: &[NodeId], spot: Spot) -> usize {
    order
        .iter()
        .position(|&node| node == spot.paragraph)
        .unwrap_or(0)
}

/// `a` and `b`, the one read first first.
fn ordered(order: &[NodeId], a: Spot, b: Spot) -> (Spot, Spot) {
    match (index_of(order, a), a.at) <= (index_of(order, b), b.at) {
        true => (a, b),
        false => (b, a),
    }
}

/// The surface's selection over its block's paragraphs as they stand now, or `None` with none held or none of what it reached left. An end in a paragraph that left stands at the nearest edge of the one beside it, toward the other end.
fn standing() -> Option<Selected> {
    let held = with_selections_ref(|s| s.selected.clone())?;
    let now = order_of(held.block);
    let (anchor, focus) = resettled(&held.order, &now, (held.anchor, held.focus))?;
    let origin = resettled(&held.order, &now, held.origin)?;
    Some(Selected {
        order: now,
        anchor,
        focus,
        origin,
        ..held
    })
}

/// The two ends of a stretch of the paragraphs `was` lists, where they stand among those `now` does: one whose paragraph is gone moves inward, to the edge of the nearest that is still there, and both to one place where nothing between them is.
fn resettled(was: &[NodeId], now: &[NodeId], (a, b): (Spot, Spot)) -> Option<(Spot, Spot)> {
    let stands = |spot: Spot| now.contains(&spot.paragraph);
    if stands(a) && stands(b) {
        return Some((a, b));
    }
    let (start, end) = ordered(was, a, b);
    let left = |node: &&NodeId| now.contains(node);
    let low = match stands(start) {
        true => Some(start),
        false => was[index_of(was, start)..]
            .iter()
            .find(left)
            .map(|&node| Spot::start_of(node)),
    };
    let high = match stands(end) {
        true => Some(end),
        false => was[..index_of(was, end)]
            .iter()
            .rev()
            .find(left)
            .and_then(|&node| paragraph(node))
            .map(|paragraph| Spot::end_of(&paragraph)),
    };
    let (low, high) = match (low, high) {
        (Some(low), Some(high)) if ordered(now, low, high).0 == low => (low, high),
        (_, Some(only)) | (Some(only), None) => (only, only),
        (None, None) => return None,
    };
    Some(match start == a {
        true => (low, high),
        false => (high, low),
    })
}

/// What of each paragraph `selected` takes, from its start to its end in reading order.
fn bands_of(selected: &Selected) -> Vec<(Rc<Paragraph>, Band)> {
    let (start, end) = ordered(&selected.order, selected.anchor, selected.focus);
    let (first, last) = (
        index_of(&selected.order, start),
        index_of(&selected.order, end),
    );
    (first..=last)
        .filter_map(|index| {
            let band = Band {
                from: if index == first { start.at } else { 0 },
                to: (index == last).then_some(end.at),
            };
            Some((paragraph(*selected.order.get(index)?)?, band))
        })
        .collect()
}

/// Holds `selected` as the surface's selection, giving each paragraph its band.
fn hold(selected: Option<Selected>) {
    let mut bands = selected.as_ref().map(bands_of).unwrap_or_default();
    bands.retain(|(_, band)| band.to != Some(band.from));
    let banded: FxHashSet<NodeId> = bands.iter().map(|(paragraph, _)| paragraph.node).collect();
    let follows = match (&selected, with_selections(|s| s.follows.take())) {
        (Some(_), None) => Some(follow_layout()),
        (Some(_), follows) => follows,
        (None, _) => None,
    };
    let before = with_selections(|s| {
        s.selected = selected;
        s.follows = follows;
        std::mem::replace(&mut s.banded, banded.iter().copied().collect())
    });
    reactive_core::batch(|| {
        for node in before.into_iter().filter(|node| !banded.contains(node)) {
            if let Some(paragraph) = paragraph(node) {
                paragraph.band.set_if_changed(None);
            }
        }
        for (paragraph, band) in bands {
            paragraph.band.set_if_changed(Some(band));
        }
    });
}

/// Holds the selection again over the paragraphs as they stand after each layout pass, until the hook is dropped: one that arrived among those selected is drawn selected, and an end whose paragraph left is found another place while its neighbors are still known.
fn follow_layout() -> RelayoutHook {
    let seen = std::cell::Cell::new(layout_reactive::layout_passes());
    layout_reactive::on_relayout(move || {
        let passes = layout_reactive::layout_passes();
        if seen.replace(passes) != passes {
            hold(standing());
        }
    })
}

/// Lets the surface's selection go.
pub(crate) fn clear() {
    if with_selections_ref(|s| s.selected.is_some()) {
        hold(None);
    }
}

/// Runs `dispatch` over a primary press and lets the surface's selection go unless the press landed on the text of a block, which made a selection of its own.
pub(crate) fn pressing<R>(dispatch: impl FnOnce() -> R) -> R {
    with_selections(|s| s.pressed = false);
    let answer = dispatch();
    if !with_selections(|s| std::mem::take(&mut s.pressed)) {
        clear();
    }
    answer
}

/// The block `paragraph` is selected in and its paragraphs in reading order, or `None` where it is in none or is inside a control of one.
fn block_holding(paragraph: &Paragraph) -> Option<(NodeId, Rc<[NodeId]>)> {
    let block = block_of(paragraph.node, &controls())?;
    let order = order_of(block);
    order.contains(&paragraph.node).then_some((block, order))
}

/// Whether `paragraph` is text a block selects, which the pointer shows the text cursor over.
pub(crate) fn selects(paragraph: &Paragraph) -> bool {
    !ui_tree::element_capture() && block_of(paragraph.node, &controls()).is_some()
}

/// Whether a finger held on `paragraph` selects a word: it is text a block selects, and no box at or above it answers a finger held on it itself.
pub(crate) fn takes_long_press(paragraph: &Paragraph) -> bool {
    let lineage: Vec<NodeId> = crate::input_region::lineage(paragraph.node).collect();
    selects(paragraph)
        && with_selections_ref(|s| !lineage.iter().any(|at| s.holders.contains_key(at)))
}

fn run_at(text: &str, hit: Hit, granularity: Granularity) -> Range<usize> {
    match granularity {
        Granularity::Cluster => hit.at..hit.at,
        Granularity::Word => word_at(text, hit.under),
        Granularity::Line => line_at(text, hit.under),
    }
}

/// A primary press at `(x, y)`, in the space `paragraph`'s leaf is laid out in: selects the run `granularity` takes there, or with `extending` stretches the selection the block holds to it. Answers whether a block selects the paragraph, so a drag from there goes on stretching it ([`drag_to`]).
pub(crate) fn press(
    paragraph: &Paragraph,
    x: f32,
    y: f32,
    granularity: Granularity,
    extending: bool,
) -> bool {
    if ui_tree::element_capture() {
        return false;
    }
    let Some((block, order)) = block_holding(paragraph) else {
        return false;
    };
    let laid = paragraph.laid();
    let hit = laid.hit(x, y);
    let node = paragraph.node;
    let held = standing().filter(|held| held.block == block);
    let (anchor, focus, origin) = match (extending && granularity == Granularity::Cluster, held) {
        (true, Some(held)) => {
            let focus = Spot {
                paragraph: node,
                at: hit.at,
            };
            (held.anchor, focus, (held.anchor, held.anchor))
        }
        _ => {
            let run = run_at(&laid.text, hit, granularity);
            let low = Spot {
                paragraph: node,
                at: run.start,
            };
            let high = Spot {
                paragraph: node,
                at: run.end,
            };
            (low, high, (low, high))
        }
    };
    hold(Some(Selected {
        block,
        order,
        anchor,
        focus,
        origin,
        goal_x: None,
    }));
    with_selections(|s| s.pressed = true);
    true
}

/// The pointer moved while the press that made the selection is held: the selection runs from what the press took to where the pointer is now, a whole word or paragraph at a time where `granularity`, what the press took, is one.
pub(crate) fn drag_to(granularity: Granularity) {
    let Some((sx, sy)) = crate::pointer::pointer_position() else {
        return;
    };
    let Some(mut held) = standing() else {
        return;
    };
    let Some((low, high)) = run_under(&held.order, sx, sy, granularity) else {
        return;
    };
    let (start, end) = held.origin;
    let (anchor, focus) = match ordered(&held.order, low, start) {
        (first, _) if first == low && low != start => (end, low),
        _ => (start, ordered(&held.order, high, end).1),
    };
    held.anchor = anchor;
    held.focus = focus;
    held.goal_x = None;
    hold(Some(held));
}

/// The paragraph of `order` nearest the surface point `(sx, sy)`, with the edges of the run `granularity` takes there: the start of a paragraph the point is above, the end of the last one past them all.
fn run_under(order: &[NodeId], sx: f32, sy: f32, granularity: Granularity) -> Option<(Spot, Spot)> {
    let placed: Vec<(Rc<Paragraph>, Rect)> = order
        .iter()
        .filter_map(|&node| {
            let paragraph = paragraph(node)?;
            let on_surface = on_surface(&paragraph)?;
            Some((paragraph, on_surface))
        })
        .collect();
    let within = placed
        .iter()
        .find(|(_, rect)| rect.contains(sx, sy))
        .or_else(|| placed.iter().find(|(_, rect)| sy < rect.y + rect.height));
    let Some((paragraph, rect)) = within else {
        let (last, _) = placed.last()?;
        let end = Spot::end_of(last);
        return Some((end, end));
    };
    let node = paragraph.node;
    if sy < rect.y {
        let start = Spot::start_of(node);
        return Some((start, start));
    }
    let laid = paragraph.laid();
    let r = paragraph.set_in();
    let hit = laid.hit(r.x + (sx - rect.x), r.y + (sy - rect.y));
    let run = run_at(&laid.text, hit, granularity);
    Some((
        Spot {
            paragraph: node,
            at: run.start,
        },
        Spot {
            paragraph: node,
            at: run.end,
        },
    ))
}

/// Where `paragraph`'s leaf is drawn on the surface.
fn on_surface(paragraph: &Paragraph) -> Option<Rect> {
    let r = paragraph.set_in();
    crate::input_region::surface_rect(paragraph.node, Rect::new(0.0, 0.0, r.width, r.height))
}

/// What is selected on the surface, the paragraphs joined by line breaks, each as it was written: what a copy takes. `None` with nothing selected.
pub(crate) fn selected_text() -> Option<String> {
    let held = standing()?;
    let controls = controls();
    let pieces: Vec<String> = bands_of(&held)
        .into_iter()
        .map(|(paragraph, band)| copied(&paragraph, band.over(&paragraph.text()), &controls))
        .collect();
    let text = pieces.join("\n");
    (!text.is_empty()).then_some(text)
}

/// What a copy takes of `range` of `paragraph`: its text as written, with each box set among its words that the range takes whole copied as the words it shows, or as nothing where it shows none or is a control, as a document copies what of an inline element a selection may take. `controls` is every control on the surface.
fn copied(paragraph: &Paragraph, range: Range<usize>, controls: &FxHashSet<NodeId>) -> String {
    let text = paragraph.text();
    let Some(spans) = paragraph.spans() else {
        return text[range].to_string();
    };
    let boxes = layout_reactive::children(paragraph.node);
    let mut out = String::new();
    let mut from = range.start;
    let held = spans.iter().filter(|span| span.inline.is_some());
    for (span, held) in held.zip(boxes) {
        let (start, end) = (span.range.start as usize, span.range.end as usize);
        if start < range.start || end > range.end {
            continue;
        }
        out.push_str(&text[from..start]);
        out.push_str(&shown_in(held, controls));
        from = end;
    }
    out.push_str(&text[from..range.end]);
    out
}

/// The words box `held` shows: each paragraph inside it and in no control, the box itself included, copied whole in the order a reader meets them, joined by spaces.
fn shown_in(held: NodeId, controls: &FxHashSet<NodeId>) -> String {
    paragraphs_in(held, controls)
        .into_iter()
        .filter_map(paragraph)
        .map(|paragraph| {
            let whole = 0..paragraph.text().len();
            copied(&paragraph, whole, controls)
        })
        .filter(|words| !words.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A key nothing on the surface took: the primary modifier with C copies what is selected and with A selects all of the block the selection or the focused control is in, and Shift with a caret key stretches the selection as it would move a field's caret. Every other key is left alone, and so is every key while nothing is selected.
pub(crate) fn key(key: &Key, mods: &ModifiersState) -> EventResult {
    if ui_tree::element_capture() {
        return EventResult::Ignored;
    }
    let convention = keyboard_convention();
    let letter = match key {
        Key::Char(c) if *mods == convention.primary() => Some(*c),
        _ => None,
    };
    match letter.map(|c| c.to_ascii_lowercase()) {
        Some('c') => match selected_text() {
            Some(text) => {
                services_core::set_clipboard_text(&text);
                EventResult::Handled
            }
            None => EventResult::Ignored,
        },
        Some('a') => select_all(),
        _ if mods.is_shift => match CaretKey::of(key, mods, convention) {
            Some(CaretKey::Move(reach, way)) => stretch(key, reach, way),
            _ => EventResult::Ignored,
        },
        _ => EventResult::Ignored,
    }
}

fn select_all() -> EventResult {
    let block = with_selections_ref(|s| s.selected.as_ref().map(|held| held.block)).or_else(|| {
        let focused = crate::focus::current().and_then(crate::focus::node_of)?;
        let lineage: Vec<NodeId> = crate::input_region::lineage(focused).collect();
        with_selections_ref(|s| {
            lineage
                .iter()
                .rev()
                .find(|at| s.blocks.contains_key(at))
                .copied()
        })
    });
    let Some(block) = block else {
        return EventResult::Ignored;
    };
    let order = order_of(block);
    let (Some(&first), Some(last)) = (order.first(), order.last().copied().and_then(paragraph))
    else {
        return EventResult::Ignored;
    };
    let (anchor, focus) = (Spot::start_of(first), Spot::end_of(&last));
    hold(Some(Selected {
        block,
        order,
        anchor,
        focus,
        origin: (anchor, focus),
        goal_x: None,
    }));
    EventResult::Handled
}

/// Moves the selection's focus as a caret key pressed with Shift moves a field's caret, from one paragraph into the next at their ends.
fn stretch(key: &Key, reach: Reach, way: TextWay) -> EventResult {
    let Some(mut held) = standing() else {
        return EventResult::Ignored;
    };
    let Some(here) = paragraph(held.focus.paragraph) else {
        return EventResult::Ignored;
    };
    let laid = here.laid();
    let at = floor_boundary(&laid.text, held.focus.at);
    let sideways = matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight));
    let way = match (sideways && laid.rtl_at(at), way) {
        (true, TextWay::Back) => TextWay::On,
        (true, TextWay::On) => TextWay::Back,
        (false, way) => way,
    };
    let index = index_of(&held.order, held.focus);
    let neighbor = |way: TextWay| {
        match way {
            TextWay::On => index.checked_add(1),
            TextWay::Back => index.checked_sub(1),
        }
        .and_then(|at| held.order.get(at).copied())
        .and_then(paragraph)
    };
    let into_neighbor = |way: TextWay, step: fn(&str) -> usize| {
        neighbor(way).map(|next| Spot {
            paragraph: next.node,
            at: step(&next.text()),
        })
    };
    let here_at = |at: usize| Spot {
        paragraph: here.node,
        at,
    };
    let len = laid.text.len();
    let goal_x = held.goal_x.take();
    let moved = match (reach, way) {
        (Reach::Cluster, TextWay::On) if at < len => Some(here_at(next_boundary(&laid.text, at))),
        (Reach::Cluster, TextWay::On) => into_neighbor(way, |_| 0),
        (Reach::Cluster, TextWay::Back) if at > 0 => Some(here_at(prev_boundary(&laid.text, at))),
        (Reach::Cluster, TextWay::Back) => into_neighbor(way, str::len),
        (Reach::Word, TextWay::On) if at < len => Some(here_at(next_word_end(&laid.text, at))),
        (Reach::Word, TextWay::On) => into_neighbor(way, |text| next_word_end(text, 0)),
        (Reach::Word, TextWay::Back) if at > 0 => Some(here_at(prev_word_start(&laid.text, at))),
        (Reach::Word, TextWay::Back) => {
            into_neighbor(way, |text| prev_word_start(text, text.len()))
        }
        (Reach::RowEdge, way) => laid.lines.get(laid.row_of(at)).map(|line| match way {
            TextWay::Back => here_at(line.range.start),
            TextWay::On => here_at(line.range.end),
        }),
        (Reach::TextEdge, TextWay::Back) => held.order.first().copied().map(Spot::start_of),
        (Reach::TextEdge, TextWay::On) => held
            .order
            .last()
            .copied()
            .and_then(paragraph)
            .map(|last| Spot::end_of(&last)),
        (Reach::Row, way) => {
            let x = goal_x.unwrap_or_else(|| surface_x(&here, laid.x_of(at)));
            held.goal_x = Some(x);
            row_step(&here, &laid, at, way, x, neighbor(way))
        }
    };
    if let Some(focus) = moved {
        held.focus = focus;
        hold(Some(held));
    }
    EventResult::Handled
}

/// The surface x of `x`, in the space `paragraph`'s leaf is laid out in.
fn surface_x(paragraph: &Paragraph, x: f32) -> f32 {
    let r = paragraph.set_in();
    on_surface(paragraph).map_or(x, |drawn| drawn.x + (x - r.x))
}

/// The spot one row `way` from `at` in `here`, nearest the surface x `x`: on the next row of the paragraph, or past its last row on the nearest row of `beyond`, the paragraph beside it.
fn row_step(
    here: &Paragraph,
    laid: &Laid,
    at: usize,
    way: TextWay,
    x: f32,
    beyond: Option<Rc<Paragraph>>,
) -> Option<Spot> {
    let land = |paragraph: &Paragraph, laid: &Laid, row: usize| {
        let r = paragraph.set_in();
        let local_x = on_surface(paragraph).map_or(x, |drawn| r.x + (x - drawn.x));
        Spot {
            paragraph: paragraph.node,
            at: laid.hit(local_x, laid.row_middle(row)).at,
        }
    };
    let row = laid.row_of(at);
    let within = match way {
        TextWay::On => (row + 1 < laid.lines.len()).then_some(row + 1),
        TextWay::Back => row.checked_sub(1),
    };
    if let Some(row) = within {
        return Some(land(here, laid, row));
    }
    let next = beyond?;
    let next_laid = next.laid();
    let row = match way {
        TextWay::On => 0,
        TextWay::Back => next_laid.lines.len().saturating_sub(1),
    };
    Some(land(&next, &next_laid, row))
}

#[cfg(test)]
#[path = "text_selection.test.rs"]
mod tests;

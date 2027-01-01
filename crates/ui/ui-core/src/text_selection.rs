//! Selectable text: a box or a text marked [`selectable`](Selectable::selectable) is one block whose text a person selects with the pointer, a finger and the keyboard, across the spans of a paragraph and from one paragraph to the next, and copies.
//!
//! A surface holds one selection, as a document does: a new one anywhere replaces it, and a primary press anywhere but on the text of a block lets it go. The band behind what is selected is the theme's [`selection`](theme_core::ThemeTokens::selection). The text of a control inside a block is the control's and takes no part, nor does a field's, which selects its own.
//!
//! The rows of a windowed list are part of the block whether they are built or not, once the list says what each copies ([`VirtualRows::copies`](crate::VirtualRows::copies)): the row an end of the selection is in stays built, and a row between the two gives its words without being built.
//!
//! A document selects its text itself: there a block's element is only marked ([`renderer_core::Element::selectable`]), and what the person selected is reported and held here ([`follow_document`]) with no band drawn for it, so the rows it ends in stay built and a copy takes the words it takes everywhere else.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use layout_core::NodeId;
use layout_reactive::RelayoutHook;
use platform_core::{
    Destination, DocumentSelection, Event, Key, KeyPress, NamedKey, PointerSource, TextPlace,
    TextWay, keyboard_convention,
};
use reactive_core::{
    OwnerId, ReadSignal, RwSignal, current_owner, in_surface_world, memo, signal, without_state,
};
use renderer_core::{Color, HeadingLevel, Role, Selecting, Span, TextCluster, TextLine, TextStyle};
use rustc_hash::{FxHashMap, FxHashSet};
use services_core::{ClipboardContent, FormattedRun};
use ui_tree::EventResult;

use crate::annotation::IntoWords;
use crate::cap_band::CapBandCache;
use crate::caret_keys::{CaretKey, Reach};
use crate::edge_scroll::{EdgeScroll, ScrollEdge};
use crate::input_region::document_position;
use crate::layout_item::LayoutItem;
use crate::text_edit::{
    Granularity, floor_boundary, line_at, next_boundary, next_word_end, prev_boundary,
    prev_word_start, word_at,
};
use crate::virtual_list::{Keys, Rows};

mod formatted;
mod runs;

use runs::runs_of;

reactive_core::surface_local! {
    /// Per surface: node ids are minted per surface, and each surface holds a selection of its own.
    slot SELECTIONS: Selections = Selections::default();
    access with_selections, with_selections_ref;
    context TextSelectionContext;
}

/// What is said of nodes, each with which saying it is, so the cleanup of one leaves a later one of the same node alone.
type Marks<T> = FxHashMap<NodeId, (u64, T)>;

/// What a box is of the structure of the text in it, which decides how its words are joined to those beside them and what they are in a formatted copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Heading(HeadingLevel),
    List,
    Item,
    Table,
    Row,
    ColumnHeader,
    Cell,
}

impl Shape {
    fn of(role: &Role) -> Option<Self> {
        Some(match role {
            Role::Heading(level) => Self::Heading(*level),
            Role::List => Self::List,
            Role::ListItem => Self::Item,
            Role::Table | Role::Grid | Role::TreeGrid => Self::Table,
            Role::Row | Role::TreeRow => Self::Row,
            Role::ColumnHeader => Self::ColumnHeader,
            Role::Cell | Role::GridCell | Role::RowHeader => Self::Cell,
            _ => return None,
        })
    }

    fn is_cell(self) -> bool {
        matches!(self, Self::Cell | Self::ColumnHeader)
    }
}

/// What the words of a box are in the formatted version of a copy, where the box's role does not say it ([`Selectable::copied_as`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopiedAs {
    /// Lines of code: each of its paragraphs is one, and its spaces are kept.
    Code,
    /// What somebody else said.
    Quote,
    /// A list whose items are numbered.
    NumberedList {
        /// The number of its first item, taken or not.
        first: u64,
    },
    /// Words that go somewhere, for a box that [copies](Selectable::copies) them.
    Link(Destination),
}

type ReadCopiedAs = Rc<dyn Fn() -> Option<CopiedAs>>;

#[derive(Default)]
struct Selections {
    /// What each box marked [`selectable`](Selectable::selectable) says of the text in it.
    marks: Marks<Mark>,
    holders: Marks<()>,
    paragraphs: Marks<Rc<Paragraph>>,
    /// The boxes that [copy](Selectable::copies) words of their own, each as a paragraph of one character that stands for all it holds.
    stand_ins: Marks<Rc<Paragraph>>,
    shapes: Marks<Shape>,
    copied_as: Marks<ReadCopiedAs>,
    /// The windowed lists there are, by the box of each.
    lists: Marks<Rc<RowList>>,
    selected: Option<Selected>,
    has_any: HasAny,
    banded: Vec<Rc<Paragraph>>,
    /// Keeps the bands on the paragraphs the selection covers as layout moves, brings and takes them, while one is held.
    follows: Option<RelayoutHook>,
    pressed: bool,
    /// A finger that may be tapping: lifted where it landed it lets the selection go, and moved away it scrolled and leaves it.
    tapping: Option<Tapping>,
    made: u64,
}

/// Whether anything is selected, which goes on being the same signal when the tree is replaced, for a reader outside it.
#[derive(Clone, Copy)]
struct HasAny(RwSignal<bool>);

impl Default for HasAny {
    fn default() -> Self {
        Self(in_surface_world(|| signal(false)))
    }
}

/// Whether text of a block marked [`selectable`](Selectable::selectable) is selected on the active surface, so there is something to copy. Reactive, and heard only as it starts and as it ends, not as the selection stretches: what a window that takes no keyboard reads to ask for it while a person may copy. A field's own selection is not counted, as the field [has the keyboard](crate::focus) while it has one.
pub fn use_text_selected() -> bool {
    with_selections_ref(|s| s.has_any.0).get()
}

/// Where a finger that has neither moved nor selected landed, and the block whose text it landed on.
#[derive(Clone, Copy)]
struct Tapping {
    at: (f32, f32),
    on: Option<NodeId>,
}

/// What a box marked [`selectable`](Selectable::selectable) says of its text, and the owner it was built under, whose theme and language what is drawn over the block follows.
#[derive(Clone)]
struct Mark {
    selects: Rc<dyn Fn() -> bool>,
    owner: Option<OwnerId>,
}

/// Forgets every block and paragraph, for a tree being replaced wholesale.
pub(crate) fn reset() {
    // The count goes on, so a cleanup the replaced tree runs later cannot match what the next one registers.
    let has_any = with_selections(|s| {
        *s = Selections {
            made: s.made,
            has_any: s.has_any,
            ..Selections::default()
        };
        s.has_any.0
    });
    has_any.set_if_changed(false);
}

/// Says `said` of `node` in the registry `of` picks until the owner building it is gone.
fn mark<T: 'static>(node: NodeId, said: T, of: fn(&mut Selections) -> &mut Marks<T>) {
    let generation = with_selections(|s| {
        s.made += 1;
        let generation = s.made;
        of(s).insert(node, (generation, said));
        generation
    });
    reactive_core::on_cleanup(move || {
        with_selections(|s| {
            let marks = of(s);
            if marks.get(&node).is_some_and(|(g, _)| *g == generation) {
                marks.remove(&node);
            }
        });
    });
}

/// Says what of the text of a box, and of everything inside it, a person can select and copy. Every widget with a layout node takes it.
pub trait Selectable: LayoutItem + Sized {
    /// Lets the text of this box and of everything inside it be selected and copied as one block while `selects` reads true: dragged across with the mouse from one paragraph to the next, a word taken by a double-click and a paragraph by a triple-click, a word by a finger held on it, and, once something is selected, stretched with Shift and the caret keys, all of the block taken with the primary modifier and A, and copied with the primary modifier and C. A block inside another is part of it. The text of a control inside the block stays the control's.
    ///
    /// A stroke that selects some of it, or lets go of what was selected in it, presses and drags no box around it, and a mouse drags none by it; a click that selects nothing is still the box's.
    ///
    /// While `selects` reads false, the text is left out of the block around: passed over by a selection that runs across it, in no copy, with no text cursor over it, as the numbers beside the lines of code are. The nearest box that says either wins.
    fn selectable(self, selects: impl Fn() -> bool + 'static) -> Self {
        let selects: Rc<dyn Fn() -> bool> = Rc::new(selects);
        let said = Mark {
            selects: Rc::clone(&selects),
            owner: current_owner(),
        };
        mark(self.layout_node(), said, |s| &mut s.marks);
        if without_state(|| selects()).is_none() {
            let is_first = Cell::new(true);
            reactive_core::effect(move || {
                selects();
                if !is_first.replace(false) {
                    reactive_core::after_settle(|| hold(standing()));
                }
            });
        }
        self
    }

    /// What this box copies in place of what it shows, taken whole or not at all by a selection of the block it is in: the name a mention stands for, the words of a picture. A control that says it is copied too, where one that does not is passed over. While `words` reads `None` the box copies what it shows.
    fn copies<W: IntoWords>(self, words: impl Fn() -> W + 'static) -> Self {
        let node = self.layout_node();
        let words: Rc<dyn Fn() -> Option<Arc<str>>> = Rc::new(move || words().into_words());
        mark(node, Paragraph::standing_in(node, words), |s| {
            &mut s.stand_ins
        });
        self
    }

    /// What the words of this box are in the formatted version of a copy, for a box whose role does not say it: a block of code, a quote, a numbered list. A heading, a list, a table and their parts are what their [roles](crate::Accessible::a11y_role) say, and a link goes where it goes. `None` says nothing. It is asked as a copy is made, and the plain text is the same whatever it answers.
    fn copied_as<A: Into<Option<CopiedAs>>>(self, what: impl Fn() -> A + 'static) -> Self {
        let what: ReadCopiedAs = Rc::new(move || what().into());
        mark(self.layout_node(), what, |s| &mut s.copied_as);
        self
    }
}

impl<T: LayoutItem> Selectable for T {}

/// What a document is told of the text of `node`: what the box itself says of it, subscribing the caller.
pub(crate) fn selecting_of(node: NodeId) -> Selecting {
    if stand_in(node).is_some() && is_selected_at(node) {
        return Selecting::Whole;
    }
    match mark_of(node).map(|mark| (mark.selects)()) {
        Some(true) => Selecting::Text,
        Some(false) => Selecting::Nothing,
        None => Selecting::Inherited,
    }
}

fn mark_of(node: NodeId) -> Option<Mark> {
    with_selections_ref(|s| s.marks.get(&node).map(|(_, mark)| mark.clone()))
}

fn starts_block(node: NodeId) -> bool {
    mark_of(node).is_some_and(|mark| (mark.selects)())
}

/// Whether the text of `node` is text a block selects, as the nearest box at or above it that says so says.
fn is_selected_at(node: NodeId) -> bool {
    crate::input_region::lineage(node)
        .find_map(mark_of)
        .is_some_and(|mark| (mark.selects)())
}

/// Notes what `node`, given `role`, is of the structure of the text in it: the cells of a row are copied on one line, a tab between them.
pub(crate) fn given_role(node: NodeId, role: &Role) {
    if let Some(shape) = Shape::of(role) {
        mark(node, shape, |s| &mut s.shapes);
    }
}

fn shape_of(node: NodeId) -> Option<Shape> {
    let given = with_selections_ref(|s| s.shapes.get(&node).map(|(_, shape)| *shape));
    given.or_else(|| Shape::of(crate::annotation::peek(node)?.role.as_ref()?))
}

fn copied_as(node: NodeId) -> Option<CopiedAs> {
    let read = with_selections_ref(|s| Some(Rc::clone(&s.copied_as.get(&node)?.1)))?;
    read()
}

fn is_cell(node: NodeId) -> bool {
    shape_of(node).is_some_and(Shape::is_cell)
}

/// Says the box `node` answers a finger held on it itself, as a long press or a request for its context menu, so a finger held on text inside it selects nothing.
pub(crate) fn answers_long_press(node: NodeId) {
    mark(node, (), |s| &mut s.holders);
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
    /// What a copy takes of it, for one that stands for a box taken whole.
    copies: Option<Rc<dyn Fn() -> Option<Arc<str>>>>,
}

/// What a box taken whole says in a selection, which starts before it or ends after it.
const WHOLE: &str = "\u{FFFC}";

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
            copies: None,
        })
    }

    /// The paragraph standing for the box `node`, which copies `words`.
    fn standing_in(node: NodeId, words: Rc<dyn Fn() -> Option<Arc<str>>>) -> Rc<Self> {
        Rc::new(Self {
            node,
            rect: layout_reactive::layout_signal(node)
                .unwrap_or_else(|| signal(Rect::default()).read_only()),
            content: Rc::new(|| WHOLE.to_string()),
            spans: None,
            style: Rc::new(|| TextStyle::new(1.0, Color::TRANSPARENT)),
            cap_band: CapBandCache::default(),
            band: signal(None),
            copies: Some(words),
        })
    }

    fn is_whole(&self) -> bool {
        self.copies.is_some()
    }

    /// What it copies in place of what it shows, where it says so.
    fn said(&self) -> Option<Arc<str>> {
        self.copies.as_ref()?()
    }

    fn whole(&self) -> (Spot, Spot) {
        (Spot::start_of(self), Spot::end_of(self))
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

    /// Where the words of its link `nth` are drawn, a rect for each stretch of a line they take, in the space the paragraph is laid out in.
    pub(crate) fn link_rects(&self, nth: usize) -> Vec<Rect> {
        let words = self
            .spans()
            .and_then(|spans| crate::text_links::words_of_link(&spans, nth));
        words.map_or_else(Vec::new, |words| self.laid().bands(words))
    }

    fn laid(&self) -> Laid {
        let r = self.set_in();
        let text = self.text();
        if self.is_whole() {
            return Laid::whole(text, r);
        }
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

    /// `text`, one character that stands for all a box holds, as one line that fills `r`.
    fn whole(text: String, r: Rect) -> Self {
        let line = TextLine {
            range: 0..text.len(),
            rtl: false,
            start_x: 0.0,
            clusters: vec![TextCluster {
                bytes: 0..text.len(),
                x: 0.0,
                width: r.width,
                level: 0,
            }],
        };
        Self {
            text,
            spans: None,
            style: TextStyle::new(1.0, Color::TRANSPARENT),
            width: r.width,
            lines: vec![line],
            origin: (r.x, r.y),
            row_h: r.height,
        }
    }

    fn row_at(&self, x: f32, y: f32) -> usize {
        if self.lines.len() == 1 {
            return 0;
        }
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

    fn row_top(&self, row: usize) -> f32 {
        self.origin.1 + row as f32 * self.row_h
    }

    fn row_middle(&self, row: usize) -> f32 {
        self.row_top(row) + 0.5 * self.row_h
    }

    /// Where a selection's `edge` at `at` is drawn: the x beside the letter it takes there, the row that letter is on, and whether the letter runs right to left.
    fn edge_at(&self, at: usize, edge: Edge) -> (f32, usize, bool) {
        let of = |cluster: &TextCluster| match edge {
            Edge::Start => (cluster.bytes.start == at).then(|| cluster.leading_x()),
            Edge::End => (cluster.bytes.end == at).then(|| cluster.trailing_x()),
        };
        let rows = self.lines.iter().enumerate();
        let taken = rows.flat_map(|(row, line)| line.clusters.iter().map(move |at| (row, at)));
        taken
            .filter_map(|(row, cluster)| Some((of(cluster)?, row, cluster.is_rtl())))
            .map(|(x, row, is_rtl)| (self.origin.0 + x, row, is_rtl))
            .next()
            .unwrap_or_else(|| (self.x_of(at), self.row_of(at), self.rtl_at(at)))
    }

    /// The rects the band behind `range` covers, one for each stretch of a line it holds, where a right-to-left run inside a line splits it.
    pub(crate) fn bands(&self, range: Range<usize>) -> Vec<Rect> {
        let mut bands = Vec::new();
        for (row, line) in self.lines.iter().enumerate() {
            let top = self.row_top(row);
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

/// Something of a block that a selection starts, ends or goes on at: a paragraph, or a row of a windowed list that is not built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Paragraph(NodeId),
    Row { list: NodeId, key: u64 },
}

/// One end of a paragraph, of a row, of a whole block or of what is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Start,
    End,
}

/// A place in a block's text: a paragraph and a byte of it, or an edge of a row that is not built, whose paragraphs nothing knows yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    In { paragraph: NodeId, at: usize },
    Row { list: NodeId, key: u64, edge: Edge },
}

impl Spot {
    fn at(edge: Edge, stop: Stop) -> Self {
        match (stop, edge) {
            (Stop::Row { list, key }, edge) => Self::Row { list, key, edge },
            (Stop::Paragraph(paragraph), Edge::Start) => Self::In { paragraph, at: 0 },
            (Stop::Paragraph(node), Edge::End) => Self::In {
                paragraph: node,
                at: paragraph(node).map_or(0, |paragraph| paragraph.text().len()),
            },
        }
    }

    fn start_of(paragraph: &Paragraph) -> Self {
        Self::at(Edge::Start, Stop::Paragraph(paragraph.node))
    }

    fn end_of(paragraph: &Paragraph) -> Self {
        Self::at(Edge::End, Stop::Paragraph(paragraph.node))
    }
}

/// Where a [`Spot`] falls among all a block holds: the part of it, the row of that part, and the place in the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    part: usize,
    row: usize,
    within: Within,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Within {
    Start,
    /// A byte of one of the row's paragraphs, by the paragraph's place among them.
    Text {
        paragraph: usize,
        at: usize,
    },
    End,
}

/// A windowed list among the text of a block, with what a copy takes of its rows and which of them hold an end of the selection.
struct RowList {
    rows: Rc<Rows>,
    ends: RwSignal<Vec<u64>>,
}

/// Makes the rows of the list on `node` part of the block it is in whether they are built or not, and keeps built those a selection ends in.
pub(crate) fn register_rows(node: NodeId, rows: &Rc<Rows>) {
    let ends = signal(Vec::new());
    rows.keep(memo(move || ends.get()));
    let list = Rc::new(RowList {
        rows: Rc::clone(rows),
        ends,
    });
    mark(node, list, |s| &mut s.lists);
}

fn list_at(node: NodeId) -> Option<Rc<RowList>> {
    with_selections_ref(|s| Some(Rc::clone(&s.lists.get(&node)?.1)))
}

/// A built row of a windowed list, and the paragraphs in it a block selects.
struct BuiltRow {
    at: usize,
    node: NodeId,
    paragraphs: Vec<NodeId>,
}

/// The rows of a windowed list as a block holds them.
struct Listed {
    list: NodeId,
    keys: Rc<Keys>,
    built: Vec<BuiltRow>,
    /// Whether the list says what its rows copy, so one that is not built is still part of the block.
    copies: bool,
}

impl Listed {
    /// Where `row`, a row of part `part`, starts and ends: at its first word and past its last where it is built.
    fn reach_of(&self, part: usize, row: usize) -> (Place, Place) {
        let at = |within| Place { part, row, within };
        let paragraphs = self.paragraphs_of(row);
        let Some(last) = paragraphs.last().and_then(|&node| paragraph(node)) else {
            return (at(Within::Start), at(Within::End));
        };
        let last = Within::Text {
            paragraph: paragraphs.len() - 1,
            at: last.text().len(),
        };
        let first = Within::Text {
            paragraph: 0,
            at: 0,
        };
        (at(first), at(last))
    }

    fn read(node: NodeId, list: &RowList, controls: &FxHashSet<NodeId>) -> Self {
        let built = list.rows.built_in_order();
        Self {
            list: node,
            keys: list.rows.keys(),
            built: built
                .into_iter()
                .map(|(at, node)| BuiltRow {
                    at,
                    node,
                    paragraphs: paragraphs_in(node, controls),
                })
                .collect(),
            copies: list.rows.says_copies() && is_selected_at(node),
        }
    }

    fn paragraphs_of(&self, row: usize) -> &[NodeId] {
        let built = self.built.iter().find(|built| built.at == row);
        built.map_or(&[], |built| &built.paragraphs)
    }

    /// What `row` offers a selection to stop at: its paragraphs, or itself where it has none built.
    fn stops_of(&self, row: usize) -> Vec<Stop> {
        let paragraphs = self.paragraphs_of(row);
        match paragraphs.is_empty() && self.copies {
            true => vec![self.stop_at(row)],
            false => paragraphs.iter().copied().map(Stop::Paragraph).collect(),
        }
    }

    fn stop_at(&self, row: usize) -> Stop {
        Stop::Row {
            list: self.list,
            key: self.keys.order()[row],
        }
    }

    /// The nearest stop from `row` on toward the block's `edge` that is not the way it was come from: the first at or after it for a start, the last at or before it for an end.
    fn nearest(&self, row: usize, edge: Edge) -> Option<Stop> {
        let count = self.keys.order().len();
        match edge {
            Edge::Start => (row..count).find_map(|at| self.stops_of(at).first().copied()),
            Edge::End => (0..count.min(row + 1))
                .rev()
                .find_map(|at| self.stops_of(at).last().copied()),
        }
    }

    /// The nearest stop to `node`, a box inside the list, on the side of it a selection with its `edge` there covers. `covers` says whether a box is on that side.
    fn nearest_to(
        &self,
        node: NodeId,
        edge: Edge,
        covers: impl Fn(NodeId) -> bool,
    ) -> Option<Stop> {
        let within = |row: &&BuiltRow| crate::input_region::is_inside(node, row.node);
        if let Some(row) = self.built.iter().find(within) {
            let mut inside = row.paragraphs.iter().copied().filter(|&at| covers(at));
            let nearest = match edge {
                Edge::Start => inside.next(),
                Edge::End => inside.next_back(),
            };
            return match (nearest, edge) {
                (Some(paragraph), _) => Some(Stop::Paragraph(paragraph)),
                (None, Edge::Start) => self.nearest(row.at + 1, edge),
                (None, Edge::End) => self.nearest(row.at.checked_sub(1)?, edge),
            };
        }
        let mut passed = self.built.iter().filter(|row| !covers(row.node));
        match edge {
            Edge::Start => self.nearest(passed.next_back().map_or(0, |row| row.at + 1), edge),
            Edge::End => {
                let past = passed.next().map_or(self.keys.order().len(), |row| row.at);
                self.nearest(past.checked_sub(1)?, edge)
            }
        }
    }
}

enum Part {
    Paragraph(NodeId),
    Rows(Listed),
}

/// What a block selects, in the order a reader meets it, read when something is decided by it and kept only to place what left among what is still there.
struct Order(Vec<Part>);

impl Order {
    /// What `block` holds now that is shown, is not left out of it and is inside no control of it. The whole surface a document selects across holds every block, those a control holds among them.
    fn of(block: NodeId) -> Self {
        let mut parts = Vec::new();
        if crate::input_region::peek_hidden(block) {
            return Self(parts);
        }
        let is_in_a_block = |&at: &NodeId| crate::input_region::lineage(at).any(starts_block);
        let controls = controls().into_iter().filter(is_in_a_block).collect();
        crate::input_region::visit_inside(block, |node| match met_at(node, &controls) {
            Met::PassedOver => false,
            Met::Paragraph => {
                parts.push(Part::Paragraph(node));
                false
            }
            Met::Box => match list_at(node) {
                Some(list) => {
                    parts.push(Part::Rows(Listed::read(node, &list, &controls)));
                    false
                }
                None => true,
            },
        });
        Self(parts)
    }

    /// Each paragraph there is, with the place its text starts at.
    fn paragraphs(&self) -> impl Iterator<Item = (Place, NodeId)> {
        self.0.iter().enumerate().flat_map(|(part, held)| {
            let rows: Vec<(usize, &[NodeId])> = match held {
                Part::Paragraph(node) => vec![(0, std::slice::from_ref(node))],
                Part::Rows(listed) => listed
                    .built
                    .iter()
                    .map(|row| (row.at, &*row.paragraphs))
                    .collect(),
            };
            rows.into_iter().flat_map(move |(row, nodes)| {
                nodes.iter().enumerate().map(move |(paragraph, &node)| {
                    let within = Within::Text { paragraph, at: 0 };
                    (Place { part, row, within }, node)
                })
            })
        })
    }

    fn place_of(&self, spot: Spot) -> Option<Place> {
        match spot {
            Spot::In {
                paragraph: node,
                at,
            } => {
                let (place, _) = self.paragraphs().find(|&(_, held)| held == node)?;
                let Within::Text { paragraph, .. } = place.within else {
                    return None;
                };
                Some(Place {
                    within: Within::Text { paragraph, at },
                    ..place
                })
            }
            Spot::Row { list, key, edge } => {
                let (part, listed) = self.lists().find(|(_, listed)| listed.list == list)?;
                let within = match edge {
                    Edge::Start => Within::Start,
                    Edge::End => Within::End,
                };
                let row = listed.keys.place(key).filter(|_| listed.copies)?;
                Some(Place { part, row, within })
            }
        }
    }

    fn lists(&self) -> impl Iterator<Item = (usize, &Listed)> {
        let parts = self.0.iter().enumerate();
        parts.filter_map(|(at, part)| match part {
            Part::Paragraph(_) => None,
            Part::Rows(listed) => Some((at, listed)),
        })
    }

    fn holds(&self, paragraph: NodeId) -> bool {
        self.paragraphs().any(|(_, node)| node == paragraph)
    }

    /// `a` and `b`, the one read first first.
    fn ordered(&self, a: Spot, b: Spot) -> (Spot, Spot) {
        match self.place_of(a) <= self.place_of(b) {
            true => (a, b),
            false => (b, a),
        }
    }

    /// The first thing the block selects for a start, the last for an end.
    fn outermost(&self, edge: Edge) -> Option<Spot> {
        let of = |part: &Part| match part {
            Part::Paragraph(node) => Some(Stop::Paragraph(*node)),
            Part::Rows(listed) => {
                let row = match edge {
                    Edge::Start => 0,
                    Edge::End => listed.keys.order().len().checked_sub(1)?,
                };
                listed.nearest(row, edge)
            }
        };
        let stop = match edge {
            Edge::Start => self.0.iter().find_map(of),
            Edge::End => self.0.iter().rev().find_map(of),
        };
        Some(Spot::at(edge, stop?))
    }

    /// Every stop there is, where it starts.
    fn stops(&self) -> Vec<(Place, Stop)> {
        let mut stops = Vec::new();
        for (part, held) in self.0.iter().enumerate() {
            match held {
                Part::Paragraph(node) => {
                    let within = Within::Text {
                        paragraph: 0,
                        at: 0,
                    };
                    let place = Place {
                        part,
                        row: 0,
                        within,
                    };
                    stops.push((place, Stop::Paragraph(*node)));
                }
                Part::Rows(listed) => {
                    let mut built = listed.built.iter().peekable();
                    for row in 0..listed.keys.order().len() {
                        let paragraphs = built
                            .next_if(|built| built.at == row)
                            .map_or(&[][..], |built| &built.paragraphs);
                        if paragraphs.is_empty() && listed.copies {
                            let within = Within::Start;
                            stops.push((Place { part, row, within }, listed.stop_at(row)));
                        }
                        stops.extend(paragraphs.iter().enumerate().map(|(paragraph, &node)| {
                            let within = Within::Text { paragraph, at: 0 };
                            (Place { part, row, within }, Stop::Paragraph(node))
                        }));
                    }
                }
            }
        }
        stops
    }

    /// What stands in `now` of `stop`, one of this order starting at `place`: itself, or the row it was in where nothing else of that row is left built.
    fn left_of(&self, place: Place, stop: Stop, now: &Order) -> Option<Stop> {
        let row = match stop {
            Stop::Paragraph(node) if now.holds(node) => return Some(stop),
            Stop::Paragraph(_) => {
                let Part::Rows(listed) = &self.0[place.part] else {
                    return None;
                };
                let mut beside = listed.paragraphs_of(place.row).iter();
                if beside.any(|&node| now.holds(node)) {
                    return None;
                }
                listed.stop_at(place.row)
            }
            Stop::Row { .. } => stop,
        };
        now.place_of(Spot::at(Edge::Start, row)).map(|_| row)
    }

    /// The stop beside the one `spot` is in.
    fn beside(&self, spot: Spot, way: TextWay) -> Option<Stop> {
        let stops = self.stops();
        let at = stops.iter().position(|(_, stop)| match (stop, spot) {
            (Stop::Paragraph(node), Spot::In { paragraph, .. }) => *node == paragraph,
            (
                Stop::Row { key, list },
                Spot::Row {
                    key: k, list: l, ..
                },
            ) => *key == k && *list == l,
            _ => false,
        })?;
        let beside = match way {
            TextWay::On => at + 1,
            TextWay::Back => at.checked_sub(1)?,
        };
        stops.get(beside).map(|(_, stop)| *stop)
    }

    /// `spot` in the paragraphs of its row, where it is an edge of a row that is built by now.
    fn built(&self, spot: Spot) -> Spot {
        let Spot::Row { list, key, edge } = spot else {
            return spot;
        };
        let listed = self.lists().find(|(_, listed)| listed.list == list);
        let row = listed.and_then(|(_, listed)| Some((listed, listed.keys.place(key)?)));
        let paragraphs = row.map_or(&[][..], |(listed, row)| listed.paragraphs_of(row));
        let nearest = match edge {
            Edge::Start => paragraphs.first(),
            Edge::End => paragraphs.last(),
        };
        nearest.map_or(spot, |&node| Spot::at(edge, Stop::Paragraph(node)))
    }

    /// The keys of the rows of `list` that have to stay built while `selected` is held: those an end of it is in, and the ones beside its focus, which a caret key moves into.
    fn rows_held(&self, selected: &Selected, list: NodeId) -> Vec<u64> {
        let Some((part, listed)) = self.lists().find(|(_, listed)| listed.list == list) else {
            return Vec::new();
        };
        let row_of = |spot: Spot| {
            let place = self.place_of(spot).filter(|place| place.part == part)?;
            Some(place.row)
        };
        let built = |spot: &Spot| matches!(spot, Spot::In { .. });
        let (start, end) = selected.origin;
        let ends = [selected.anchor, start, end];
        let focus = match selected.awaiting {
            Some(_) => row_of(selected.focus),
            None => Some(selected.focus).filter(built).and_then(row_of),
        };
        let beside = focus.into_iter().flat_map(crate::virtual_list::beside);
        let rows: BTreeSet<usize> = ends
            .into_iter()
            .filter(|spot| built(spot))
            .filter_map(row_of)
            .chain(beside)
            .collect();
        let keys = rows
            .into_iter()
            .filter_map(|row| listed.keys.order().get(row));
        keys.copied().collect()
    }

    /// Where an end of a selection a document holds is in the block: at `place`, or at the nearest thing the block selects on the side the selection covers.
    fn spot_at(&self, place: TextPlace, edge: Edge) -> Option<Spot> {
        let node = NodeId::from(place.box_id.0);
        let lineage: Vec<NodeId> = crate::input_region::lineage(node).collect();
        if let Some(at) = lineage.iter().position(|&at| self.holds(at)) {
            let inside = at.checked_sub(1).map(|inside| lineage[inside]);
            return Some(spot_in(&*paragraph(lineage[at])?, inside, place.byte, edge));
        }
        let position = document_position(node);
        let covers = |at: NodeId| {
            let other = document_position(at);
            match edge {
                Edge::Start => other >= position,
                Edge::End => other < position || other.path.starts_with(&position.path),
            }
        };
        let of = |part: &Part| match part {
            Part::Paragraph(node) => covers(*node).then_some(Stop::Paragraph(*node)),
            Part::Rows(listed) if lineage.contains(&listed.list) => {
                listed.nearest_to(node, edge, covers)
            }
            Part::Rows(listed) if covers(listed.list) => {
                let last = listed.keys.order().len().checked_sub(1)?;
                listed.nearest(if edge == Edge::Start { 0 } else { last }, edge)
            }
            Part::Rows(_) => None,
        };
        let stop = match edge {
            Edge::Start => self.0.iter().find_map(of),
            Edge::End => self.0.iter().rev().find_map(of),
        };
        Some(Spot::at(edge, stop?))
    }
}

/// The place in `paragraph` of an end of a selection a document holds: at `byte` of it, or on the side of `inside`, a box set among its words, that the selection covers. All of a paragraph that stands for a box taken whole is covered.
fn spot_in(paragraph: &Paragraph, inside: Option<NodeId>, byte: Option<usize>, edge: Edge) -> Spot {
    let held = inside.and_then(|inside| {
        let boxes = layout_reactive::children(paragraph.node);
        let nth = boxes.iter().position(|&at| at == inside)?;
        let spans = paragraph.spans()?;
        let span = spans.iter().filter(|span| span.inline.is_some()).nth(nth)?;
        Some(match edge {
            Edge::Start => span.range.start as usize,
            Edge::End => span.range.end as usize,
        })
    });
    match held.or(byte.filter(|_| inside.is_none())) {
        Some(at) if !paragraph.is_whole() => Spot::In {
            paragraph: paragraph.node,
            at,
        },
        _ => Spot::at(edge, Stop::Paragraph(paragraph.node)),
    }
}

/// The selection a surface holds: the block it is in, where it started and where it reaches now.
#[derive(Clone)]
pub(crate) struct Selected {
    block: NodeId,
    /// What the block held as it was last read, which places what left among what is still there. Read again by [`standing`] before anything is decided by it.
    order: Rc<Order>,
    anchor: Spot,
    focus: Spot,
    /// The run the press that made it took, which a drag from there never gives up.
    origin: (Spot, Spot),
    /// The x a run of vertical moves keeps to.
    goal_x: Option<f32>,
    /// A move of the focus out of a row that is not built, made once it is.
    awaiting: Option<Move>,
    /// Whether a finger made it, which works it with [handles](crate::selection_handles) where a mouse and a keyboard need none.
    by_finger: bool,
}

/// A move a caret key makes: `key` reaching `reach` to the side `way`.
#[derive(Clone)]
struct Move {
    key: Key,
    reach: Reach,
    way: TextWay,
}

fn paragraph(node: NodeId) -> Option<Rc<Paragraph>> {
    stand_in(node).or_else(|| with_selections_ref(|s| Some(Rc::clone(&s.paragraphs.get(&node)?.1))))
}

/// The paragraph standing for the box `node`, while it says what it copies.
fn stand_in(node: NodeId) -> Option<Rc<Paragraph>> {
    let standing = with_selections_ref(|s| Some(Rc::clone(&s.stand_ins.get(&node)?.1)))?;
    standing.said()?;
    Some(standing)
}

/// Registers the paragraph a text leaf draws, so a block it is in selects it; withdrawn with the owner that registered it.
pub(crate) fn register(paragraph: &Rc<Paragraph>) {
    mark(paragraph.node, Rc::clone(paragraph), |s| &mut s.paragraphs);
}

/// The block `node` is selected in: the outermost box at or above it marked selectable, with no control between them. `controls` is every control on the surface, read by the caller once for many paragraphs. A paragraph inside a box set among another's words has none, nor has one inside a box that copies words of its own: it is selected, and copied, as part of that one.
fn block_of(node: NodeId, controls: &FxHashSet<NodeId>) -> Option<NodeId> {
    let lineage: Vec<NodeId> = crate::input_region::lineage(node).collect();
    if lineage[1..].iter().any(|at| paragraph(*at).is_some()) || !is_selected_at(node) {
        return None;
    }
    let outermost = lineage.iter().rposition(|&at| starts_block(at))?;
    let own = usize::from(stand_in(node).is_some());
    lineage[..=outermost]
        .iter()
        .skip(own)
        .all(|at| !controls.contains(at))
        .then_some(lineage[outermost])
}

/// What a press on `paragraph` lands on: the paragraph itself, or the box around it that copies words of its own, unless a control inside that box takes the press.
fn landed_on(paragraph: &Paragraph, controls: &FxHashSet<NodeId>) -> Option<Rc<Paragraph>> {
    let lineage: Vec<NodeId> = crate::input_region::lineage(paragraph.node).collect();
    let Some(around) = lineage.iter().rposition(|&at| stand_in(at).is_some()) else {
        return self::paragraph(paragraph.node);
    };
    match lineage[..=around].iter().any(|at| controls.contains(at)) {
        true => None,
        false => stand_in(lineage[around]),
    }
}

fn controls() -> FxHashSet<NodeId> {
    crate::focus::control_nodes().into_iter().collect()
}

/// What a walk of a block meets at a box.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Met {
    /// A control, a box that is not shown, or a paragraph left out of the block, passed over with all it holds.
    PassedOver,
    /// A paragraph the block selects, or a box that copies words of its own.
    Paragraph,
    Box,
}

fn met_at(node: NodeId, controls: &FxHashSet<NodeId>) -> Met {
    let is_whole = stand_in(node).is_some();
    if (controls.contains(&node) && !is_whole) || layout_reactive::peek_display_none(node) {
        return Met::PassedOver;
    }
    match is_whole || paragraph(node).is_some() {
        true if is_selected_at(node) => Met::Paragraph,
        true => Met::PassedOver,
        false => Met::Box,
    }
}

/// The outermost paragraphs `root` is or holds that are shown, are not left out of the block around and are inside no control, in the order a reader meets them, a box that copies words of its own among them. `controls` is every control on the surface.
fn paragraphs_in(root: NodeId, controls: &FxHashSet<NodeId>) -> Vec<NodeId> {
    let mut found = Vec::new();
    crate::input_region::visit_inside(root, |node| {
        let met = met_at(node, controls);
        if met == Met::Paragraph {
            found.push(node);
        }
        met == Met::Box
    });
    found
}

/// The surface's selection over its block as that stands now, or `None` with none held or none of what it reached left. An end in something that left stands at the nearest edge of what is beside it, toward the other end.
fn standing() -> Option<Selected> {
    let held = with_selections_ref(|s| s.selected.clone())?;
    let now = Order::of(held.block);
    let (anchor, focus) = resettled(&held.order, &now, (held.anchor, held.focus))?;
    let (start, end) = resettled(&held.order, &now, held.origin)?;
    Some(Selected {
        anchor: now.built(anchor),
        focus: now.built(focus),
        origin: (now.built(start), now.built(end)),
        order: Rc::new(now),
        ..held
    })
}

/// The two ends of a stretch of what `was` lists, where they stand in what `now` does: one in something that is gone moves inward, to the edge of the nearest that is still there, and both to one place where nothing between them is.
fn resettled(was: &Order, now: &Order, (a, b): (Spot, Spot)) -> Option<(Spot, Spot)> {
    let stands = |spot: Spot| now.place_of(spot).is_some();
    if stands(a) && stands(b) {
        return Some((a, b));
    }
    let (start, end) = was.ordered(a, b);
    let stops = was.stops();
    let left = |&(place, stop): &(Place, Stop)| was.left_of(place, stop, now);
    let low = match stands(start) {
        true => Some(start),
        false => {
            let from = was.place_of(start)?;
            let after = stops.iter().filter(|(place, _)| *place >= from);
            after.filter_map(left).next()
        }
        .map(|stop| Spot::at(Edge::Start, stop)),
    };
    let high = match stands(end) {
        true => Some(end),
        false => {
            let from = was.place_of(end)?;
            let before = stops.iter().rev().filter(|(place, _)| *place <= from);
            before.filter_map(left).next()
        }
        .map(|stop| Spot::at(Edge::End, stop)),
    };
    let (low, high) = match (low, high) {
        (Some(low), Some(high)) if now.place_of(low) <= now.place_of(high) => (low, high),
        (_, Some(only)) | (Some(only), None) => (only, only),
        (None, None) => return None,
    };
    Some(match start == a {
        true => (low, high),
        false => (high, low),
    })
}

/// What of a block's text a selection takes: a stretch of a paragraph, or a row of a windowed list whole.
enum Taken {
    Stretch(Rc<Paragraph>, Band),
    Row { list: NodeId, key: u64 },
}

/// What of each paragraph `selected` takes, from its start to its end in reading order.
fn bands_of(selected: &Selected) -> Vec<(Rc<Paragraph>, Band)> {
    selected
        .order
        .paragraphs()
        .filter_map(|(place, node)| Some((paragraph(node)?, selected.band_of(place, node)?)))
        .collect()
}

/// The block a finger selected in and what of it, for what is drawn over it.
#[derive(Clone, Copy)]
pub(crate) struct Handled {
    pub(crate) block: NodeId,
    /// The owner the block was built under.
    pub(crate) owner: OwnerId,
    pub(crate) ends: (Spot, Spot),
}

impl Selected {
    fn ends(&self) -> (Spot, Spot) {
        self.order.ordered(self.anchor, self.focus)
    }

    /// Whether anything is selected, where a click leaves only the place it landed.
    fn takes_any(&self) -> bool {
        self.order.place_of(self.anchor) != self.order.place_of(self.focus)
    }

    /// Whether some of what is selected is text of `block`: a document selects across every block at once.
    fn takes_any_of(&self, block: NodeId) -> bool {
        let is_inside = |spot: Spot| {
            let (Spot::In {
                paragraph: node, ..
            }
            | Spot::Row { list: node, .. }) = spot;
            crate::input_region::is_inside(node, block)
        };
        self.takes_any() && (is_inside(self.anchor) || is_inside(self.focus))
    }

    /// What it hands the handles, or `None` where it has none: nothing is selected, a finger did not make it, or a document draws it.
    fn handled(&self) -> Option<Handled> {
        let ends = self.ends();
        let has_handles = self.by_finger && ends.0 != ends.1 && !crate::conventions::selects_text();
        let owner = mark_of(self.block)?.owner?;
        has_handles.then_some(Handled {
            block: self.block,
            owner,
            ends,
        })
    }

    /// What it takes of the paragraph on `node`, whose text starts at `place`, or `None` for one outside it.
    fn band_of(&self, place: Place, node: NodeId) -> Option<Band> {
        let (start, end) = self.ends();
        let (from, to) = (self.order.place_of(start)?, self.order.place_of(end)?);
        let at_in = |spot: Spot| match spot {
            Spot::In { paragraph, at } if paragraph == node => Some(at),
            _ => None,
        };
        let is_inside = (at_in(start).is_some() || place > from) && place <= to;
        is_inside.then(|| Band {
            from: at_in(start).unwrap_or(0),
            to: at_in(end),
        })
    }

    /// Everything it takes, in reading order: of a list that says what its rows copy, each row it covers from its first word to its last as that row, built or not.
    fn taken(&self) -> Vec<Taken> {
        let bands = self.order.paragraphs().filter_map(|(place, node)| {
            Some((place, paragraph(node)?, self.band_of(place, node)?))
        });
        let mut bands: Vec<(Place, Rc<Paragraph>, Band)> = bands.collect();
        let (start, end) = self.ends();
        let (Some(start), Some(end)) = (self.order.place_of(start), self.order.place_of(end))
        else {
            return Vec::new();
        };
        if start == end {
            return Vec::new();
        }
        let mut taken: Vec<(Place, Taken)> = Vec::new();
        for (part, listed) in self.order.lists().filter(|(_, listed)| listed.copies) {
            for (row, &key) in listed.keys.order().iter().enumerate() {
                let (first, last) = listed.reach_of(part, row);
                if first < start || last > end {
                    continue;
                }
                bands.retain(|(place, ..)| (place.part, place.row) != (part, row));
                let list = listed.list;
                taken.push((first, Taken::Row { list, key }));
            }
        }
        let stretches = bands.into_iter();
        taken.extend(stretches.map(|(place, node, band)| (place, Taken::Stretch(node, band))));
        taken.sort_by_key(|(place, _)| *place);
        taken.into_iter().map(|(_, taken)| taken).collect()
    }
}

/// The paragraphs drawn in the box `node`, itself included.
fn drawn_in(node: NodeId) -> Vec<Rc<Paragraph>> {
    let mut drawn = Vec::new();
    crate::input_region::visit_inside(node, |at| {
        drawn.extend(with_selections_ref(|s| {
            Some(Rc::clone(&s.paragraphs.get(&at)?.1))
        }));
        true
    });
    drawn
}

/// Holds `selected` as the surface's selection, giving each paragraph its band, unless a document draws it, and keeping the rows it ends in built.
fn hold(selected: Option<Selected>) {
    let lists: Vec<_> = with_selections_ref(|s| {
        let lists = s.lists.iter();
        lists
            .map(|(node, (_, list))| (*node, Rc::clone(list)))
            .collect()
    });
    let kept: Vec<_> = lists
        .into_iter()
        .map(|(node, list)| {
            let held = selected.as_ref();
            let rows = held.map(|held| held.order.rows_held(held, node));
            (list, rows.unwrap_or_default())
        })
        .collect();
    let mut bands = match crate::conventions::selects_text() {
        true => Vec::new(),
        false => selected.as_ref().map(bands_of).unwrap_or_default(),
    };
    bands.retain(|(_, band)| band.to != Some(band.from));
    let shown_whole: Vec<_> = bands
        .iter()
        .filter(|(paragraph, _)| paragraph.is_whole())
        .flat_map(|(paragraph, _)| drawn_in(paragraph.node))
        .map(|paragraph| (paragraph, Band { from: 0, to: None }))
        .collect();
    bands.extend(shown_whole);
    let banded: FxHashSet<*const Paragraph> = bands
        .iter()
        .map(|(paragraph, _)| Rc::as_ptr(paragraph))
        .collect();
    let handled = selected.as_ref().and_then(Selected::handled);
    let follows = match (&selected, with_selections(|s| s.follows.take())) {
        (Some(_), None) => Some(follow_layout()),
        (Some(_), follows) => follows,
        (None, _) => None,
    };
    let takes_any = selected.as_ref().is_some_and(Selected::takes_any);
    let has_any = with_selections_ref(|s| s.has_any.0);
    let before = with_selections(|s| {
        s.selected = selected;
        s.follows = follows;
        let now = bands.iter().map(|(paragraph, _)| Rc::clone(paragraph));
        std::mem::replace(&mut s.banded, now.collect())
    });
    reactive_core::batch(|| {
        has_any.set_if_changed(takes_any);
        for paragraph in before {
            if !banded.contains(&Rc::as_ptr(&paragraph)) && paragraph.band.is_alive() {
                paragraph.band.set_if_changed(None);
            }
        }
        for (paragraph, band) in bands {
            paragraph.band.set_if_changed(Some(band));
        }
        for (list, rows) in kept {
            if list.ends.is_alive() {
                list.ends.set_if_changed(rows);
            }
        }
    });
    crate::selection_handles::follow(handled);
}

/// Holds the selection again over the paragraphs as they stand after each layout pass, until the hook is dropped: one that arrived among those selected is drawn selected, and an end whose paragraph left is found another place while its neighbors are still known.
fn follow_layout() -> RelayoutHook {
    let seen = Cell::new(layout_reactive::layout_passes());
    layout_reactive::on_relayout(move || {
        let passes = layout_reactive::layout_passes();
        if seen.replace(passes) != passes {
            hold(standing());
            if let Some(awaiting) = with_selections(|s| s.selected.as_mut()?.awaiting.take()) {
                stretch(awaiting);
            }
        }
    })
}

/// Lets the surface's selection go.
pub(crate) fn clear() {
    if with_selections_ref(|s| s.selected.is_some()) {
        hold(None);
    }
}

/// Runs `dispatch` over a primary press at `at` and lets the surface's selection go unless the press landed on the text of a block, which made a selection of its own, or a document holds it and says itself when it goes. A finger has not said yet whether it taps, scrolls or selects: it lets go as it [lifts](tap).
pub(crate) fn pressing<R>(
    source: &PointerSource,
    at: (f32, f32),
    dispatch: impl FnOnce() -> R,
) -> R {
    with_selections(|s| {
        s.pressed = false;
        s.tapping = match source {
            PointerSource::Mouse => None,
            PointerSource::Touch { .. } => Some(Tapping { at, on: None }),
        };
    });
    let answer = dispatch();
    let landed = with_selections(|s| std::mem::take(&mut s.pressed));
    if *source == PointerSource::Mouse && !landed {
        let_go();
    }
    answer
}

/// Said by a control that acts on what is selected as it is pressed, so the press does not let the selection go before Copy in the menu it opens has copied it.
pub(crate) fn keep() {
    with_selections(|s| {
        s.pressed = true;
        s.tapping = None;
    });
}

/// Lets the surface's selection go, unless a document holds it, which says itself when it goes.
fn let_go() {
    if !crate::conventions::selects_text() {
        clear();
    }
}

/// Hears a finger that has selected nothing move or lift: one that lifts where it landed was a tap, which lets the selection go, and does nothing else where what it lets go of is in the text it landed on; one that moved away was not.
pub(crate) fn tap(event: &Event) {
    match event {
        Event::PointerMoved { x, y, .. } => {
            let at = (*x as f32, *y as f32);
            with_selections(|s| {
                s.tapping = s.tapping.filter(|Tapping { at: from, .. }| {
                    (at.0 - from.0).hypot(at.1 - from.1) <= platform_core::TAP_SLOP
                });
            });
        }
        Event::PointerReleased { .. } => {
            let Some(tapping) = with_selections(|s| s.tapping.take()) else {
                return;
            };
            if tapping.on.is_some_and(selects_in) {
                crate::press::text_takes_stroke();
            }
            let_go();
        }
        _ => {}
    }
}

/// What a press on `paragraph` lands on, the block that is selected in and what the block holds, or `None` where it is in none or is inside a control of one.
fn block_holding(paragraph: &Paragraph) -> Option<(Rc<Paragraph>, NodeId, Rc<Order>)> {
    let controls = controls();
    let landed = landed_on(paragraph, &controls)?;
    let block = block_of(landed.node, &controls)?;
    let order = Order::of(block);
    order
        .holds(landed.node)
        .then(|| (landed, block, Rc::new(order)))
}

/// The block that selects `paragraph`, or the box around it that copies words of its own.
fn block_around(paragraph: &Paragraph) -> Option<NodeId> {
    let controls = controls();
    block_of(landed_on(paragraph, &controls)?.node, &controls)
}

/// Whether some of the text of `block` is selected now.
fn selects_in(block: NodeId) -> bool {
    standing().is_some_and(|held| held.takes_any_of(block))
}

/// Whether `paragraph` is text a block selects, which the pointer shows the text cursor over.
pub(crate) fn selects(paragraph: &Paragraph) -> bool {
    !crate::conventions::selects_text() && block_around(paragraph).is_some()
}

/// A finger landing on `paragraph`, which selects nothing yet: held it selects the word there ([`hold_word`], or the document by itself), and lifted at once it is a [`tap`].
pub(crate) fn touch(paragraph: &Paragraph) {
    let Some(block) = block_around(paragraph) else {
        return;
    };
    crate::press::stroke_landed_on_text();
    with_selections(|s| {
        if let Some(tapping) = &mut s.tapping {
            tapping.on = Some(block);
        }
    });
}

/// Whether a finger held on `paragraph` selects a word: it is text a block selects, and no box at or above it answers a finger held on it itself.
pub(crate) fn takes_long_press(paragraph: &Paragraph) -> bool {
    let lineage: Vec<NodeId> = crate::input_region::lineage(paragraph.node).collect();
    selects(paragraph)
        && with_selections_ref(|s| !lineage.iter().any(|at| s.holders.contains_key(at)))
}

/// The run `granularity` takes of `paragraph` at `point`, in the space its leaf is laid out in.
fn run_on(paragraph: &Paragraph, (x, y): (f32, f32), granularity: Granularity) -> (Spot, Spot) {
    let laid = paragraph.laid();
    let run = run_at(&laid.text, laid.hit(x, y), granularity);
    let spot = |at| Spot::In {
        paragraph: paragraph.node,
        at,
    };
    (spot(run.start), spot(run.end))
}

fn run_at(text: &str, hit: Hit, granularity: Granularity) -> Range<usize> {
    match granularity {
        Granularity::Cluster => hit.at..hit.at,
        Granularity::Word => word_at(text, hit.under),
        Granularity::Line => line_at(text, hit.under),
    }
}

/// A primary press at `(x, y)`, in the space `paragraph`'s leaf is laid out in: selects the run `granularity` takes there, or with `extending` stretches the selection the block holds to it. Answers whether a block selects the paragraph, so a stroke from there is no drag of a box around and goes on stretching what it selected ([`Dragging`]). The stroke is the text's from here where the press selects something, or lets go of something selected in the same block. A document makes the selection itself.
pub(crate) fn press(
    paragraph: &Paragraph,
    x: f32,
    y: f32,
    granularity: Granularity,
    extending: bool,
) -> bool {
    let Some((landed, block, order)) = block_holding(paragraph) else {
        return false;
    };
    crate::press::stroke_landed_on_text();
    let extending = extending && granularity == Granularity::Cluster;
    let (low, high) = match landed.is_whole() {
        true => landed.whole(),
        false => run_on(&landed, (x, y), granularity),
    };
    let held = standing().filter(|held| extending && held.block == block);
    let (anchor, focus, origin) = match held {
        Some(held) => {
            let focus = match order.ordered(low, held.anchor).0 == low {
                true => low,
                false => high,
            };
            (held.anchor, focus, (held.anchor, held.anchor))
        }
        None => (low, high, (low, high)),
    };
    let selected = Selected {
        block,
        order,
        anchor,
        focus,
        origin,
        goal_x: None,
        awaiting: None,
        by_finger: false,
    };
    if selected.takes_any() || selects_in(block) {
        crate::press::text_takes_stroke();
    }
    if !crate::conventions::selects_text() {
        hold(Some(selected));
        with_selections(|s| s.pressed = true);
    }
    true
}

/// A finger held at `(x, y)`, in the space `paragraph`'s leaf is laid out in: selects the word there, worked from then on with handles.
pub(crate) fn hold_word(paragraph: &Paragraph, x: f32, y: f32) {
    if !press(paragraph, x, y, Granularity::Word, false) {
        return;
    }
    with_selections(|s| s.tapping = None);
    hold(
        with_selections_ref(|s| s.selected.clone()).map(|held| Selected {
            by_finger: true,
            ..held
        }),
    );
}

/// The press of a mouse that made the selection, held: the selection follows the pointer, and what holds the text scrolls while the pointer is past its edge.
pub(crate) struct Dragging {
    granularity: Granularity,
    at: Rc<Cell<(f32, f32)>>,
    scroll: Rc<EdgeScroll>,
}

impl Dragging {
    /// `granularity` is what the press took, which the drag goes on by.
    pub(crate) fn new(granularity: Granularity) -> Self {
        let at = Rc::new(Cell::new((0.0, 0.0)));
        let pointed = Rc::clone(&at);
        let scroll = EdgeScroll::new(
            ScrollEdge::Past,
            None,
            || moving_in().into_iter().collect(),
            move || drag_to(pointed.get(), granularity),
        );
        Self {
            granularity,
            at,
            scroll,
        }
    }

    /// The pointer moved.
    pub(crate) fn follow(&self) {
        let Some(at) = crate::pointer::pointer_position() else {
            return;
        };
        self.at.set(at);
        drag_to(at, self.granularity);
        self.scroll.follow(at);
    }
}

/// Runs the selection from what the press that made it took to the surface point `(sx, sy)`, a whole word or paragraph at a time where `granularity` is one.
fn drag_to((sx, sy): (f32, f32), granularity: Granularity) {
    let Some(mut held) = standing() else {
        return;
    };
    let Some((low, high)) = run_under(&held.order, sx, sy, granularity) else {
        return;
    };
    let (start, end) = held.origin;
    let (anchor, focus) = match held.order.ordered(low, start) {
        (first, _) if first == low && low != start => (end, low),
        _ => (start, held.order.ordered(high, end).1),
    };
    held.anchor = anchor;
    held.focus = focus;
    held.goal_x = None;
    held.awaiting = None;
    if held.takes_any() {
        crate::press::text_takes_stroke();
    }
    hold(Some(held));
}

/// Takes the selection by its `edge`, which [`stretch_to`] then moves while the other stays, answering what was selected so [`put_back`] may undo it.
pub(crate) fn take_edge(edge: Edge) -> Option<Selected> {
    let held = standing()?;
    let (start, end) = held.ends();
    let (anchor, focus) = match edge {
        Edge::Start => (end, start),
        Edge::End => (start, end),
    };
    hold(Some(Selected {
        anchor,
        focus,
        origin: (anchor, anchor),
        goal_x: None,
        awaiting: None,
        ..held.clone()
    }));
    Some(held)
}

/// Moves the edge [taken](take_edge) to the letter nearest the surface point `(x, y)`, past the other edge too, but never onto it: something is always left selected.
pub(crate) fn stretch_to((x, y): (f32, f32)) {
    let Some(mut held) = standing() else {
        return;
    };
    let Some((low, high)) = run_under(&held.order, x, y, Granularity::Cluster) else {
        return;
    };
    held.focus = match held.order.ordered(low, held.anchor).0 == low {
        true => low,
        false => high,
    };
    if held.order.place_of(held.focus) != held.order.place_of(held.anchor) {
        hold(Some(held));
    }
}

/// Selects again what `held` did, as that stands now.
pub(crate) fn put_back(held: Selected) {
    with_selections(|s| s.selected = Some(held));
    hold(standing());
}

/// The paragraph the edge that moves is in.
pub(crate) fn moving_in() -> Option<NodeId> {
    with_selections_ref(|s| match s.selected.as_ref()?.focus {
        Spot::In { paragraph, .. } => Some(paragraph),
        Spot::Row { list, .. } => Some(list),
    })
}

/// Where one edge of a selection is drawn on the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EdgeLine {
    /// The top and the foot of the row it is on, beside the letter it takes there.
    pub(crate) top: (f32, f32),
    pub(crate) foot: (f32, f32),
    /// Whether what is selected lies to its left.
    pub(crate) closes: bool,
    /// Whether the scroll areas around leave it in view.
    pub(crate) in_view: bool,
}

/// Where the selection's `edge`, at `spot`, is drawn, read reactively: the caller runs again as its paragraph changes, is laid out anew or scrolls. `None` in a row that is not built.
pub(crate) fn use_edge_line(spot: Spot, edge: Edge) -> Option<EdgeLine> {
    let Spot::In {
        paragraph: node,
        at,
    } = spot
    else {
        return None;
    };
    for viewport in crate::scroll_viewports_of(node) {
        let (x, y) = viewport.offset();
        let _ = (x.get(), y.get());
        let _ = layout_reactive::layout_signal(viewport.area()).map(|rect| rect.get());
    }
    let laid = paragraph(node)?.laid();
    let (x, row, is_rtl) = laid.edge_at(floor_boundary(&laid.text, at), edge);
    let top = laid.row_top(row);
    let closes = (edge == Edge::End) != is_rtl;
    let inside = match closes {
        true => x - 0.5,
        false => x + 0.5,
    };
    let on_surface = |x, y| crate::input_region::to_surface(node, (x, y));
    let middle = on_surface(inside, laid.row_middle(row));
    Some(EdgeLine {
        top: on_surface(x, top),
        foot: on_surface(x, top + laid.row_h),
        closes,
        in_view: crate::input_region::from_surface(node, middle, true).is_some(),
    })
}

/// The paragraph `order` holds nearest the surface point `(sx, sy)`, with the edges of the run `granularity` takes there: the start of a paragraph the point is above, the end of the last one past them all.
fn run_under(order: &Order, sx: f32, sy: f32, granularity: Granularity) -> Option<(Spot, Spot)> {
    let placed: Vec<(Rc<Paragraph>, Rect)> = order
        .paragraphs()
        .filter_map(|(_, node)| {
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
    if sy < rect.y {
        let start = Spot::start_of(paragraph);
        return Some((start, start));
    }
    if paragraph.is_whole() {
        return Some(paragraph.whole());
    }
    let r = paragraph.set_in();
    let point = (r.x + (sx - rect.x), r.y + (sy - rect.y));
    Some(run_on(paragraph, point, granularity))
}

/// Where `paragraph`'s leaf is drawn on the surface.
fn on_surface(paragraph: &Paragraph) -> Option<Rect> {
    let r = paragraph.set_in();
    crate::input_region::surface_rect(paragraph.node, Rect::new(0.0, 0.0, r.width, r.height))
}

/// What a copy takes of one thing the selection covers.
enum Piece {
    /// The words it takes of a paragraph, and whether that is all of them.
    Stretch {
        paragraph: Rc<Paragraph>,
        runs: Vec<FormattedRun>,
        is_whole: bool,
    },
    /// A row of the windowed list on `list`, as the list says it copies.
    Row {
        list: NodeId,
        key: u64,
        content: ClipboardContent,
    },
}

/// What a copy takes of `held`, in reading order. A row its list says nothing of is left out.
fn pieces_of(held: &Selected) -> Vec<Piece> {
    let controls = controls();
    let mut said: FxHashMap<NodeId, FxHashMap<u64, ClipboardContent>> = FxHashMap::default();
    let taken = held.taken().into_iter();
    taken
        .filter_map(|taken| match taken {
            Taken::Stretch(paragraph, band) => {
                let text = paragraph.text();
                let range = band.over(&text);
                let is_whole = range == (0..text.len());
                Some(Piece::Stretch {
                    runs: runs_of(&paragraph, range, &controls),
                    paragraph,
                    is_whole,
                })
            }
            Taken::Row { list, key } => {
                let rows = said.entry(list).or_insert_with(|| {
                    list_at(list).map_or_else(FxHashMap::default, |list| list.rows.copied())
                });
                let content = rows.remove(&key)?;
                Some(Piece::Row { list, key, content })
            }
        })
        .collect()
}

/// The plain text of `pieces`, each paragraph as it was written and a box or a row that copies words of its own as those. Cells side by side in a row are joined by a tab, the paragraphs of one cell by a space and all others by a line break, so a table pastes into a sheet.
fn plain(pieces: &[Piece]) -> String {
    let mut out = String::new();
    let mut last: Option<Option<InRow>> = None;
    for piece in pieces {
        let here = match piece {
            Piece::Stretch { paragraph, .. } => {
                let beside = last.as_ref().and_then(Option::as_ref);
                InRow::of(paragraph.node, beside)
            }
            Piece::Row { .. } => None,
        };
        if let Some(last) = &last {
            out.push_str(&joint(last.as_ref(), here.as_ref()));
        }
        match piece {
            Piece::Stretch { runs, .. } => out.extend(runs.iter().map(|run| &*run.words)),
            Piece::Row { content, .. } => out.push_str(&content.text),
        }
        last = Some(here);
    }
    out
}

/// What is selected on the surface as a copy takes it, in plain text and with what its words are; `None` with nothing selected.
fn selected_content() -> Option<ClipboardContent> {
    let pieces = pieces_of(&standing()?);
    let text = plain(&pieces);
    let formatted = formatted::formatted(&pieces);
    (!text.is_empty()).then_some(ClipboardContent { text, formatted })
}

/// Puts what is selected on the clipboard, answering whether anything is.
pub(crate) fn copy() -> bool {
    let Some(selected) = selected_content() else {
        return false;
    };
    services_core::copy_to_clipboard(selected);
    true
}

/// Holds what a document selected by itself, or lets the selection go with none, answering whether anything changed hands. A document selects across every block on the surface, so all of them are taken as one. What it selects while a stroke that began on text is under way, that stroke selected.
pub(crate) fn follow_document(selection: Option<DocumentSelection>) -> bool {
    let selected = selection.and_then(|DocumentSelection { start, end }| {
        let block = document_position(NodeId::from(start.box_id.0)).root;
        let order = Order::of(block);
        let start = order.spot_at(start, Edge::Start)?;
        let end = order.spot_at(end, Edge::End)?;
        (order.place_of(start) <= order.place_of(end)).then(|| Selected {
            block,
            order: Rc::new(order),
            anchor: start,
            focus: end,
            origin: (start, end),
            goal_x: None,
            awaiting: None,
            by_finger: false,
        })
    });
    let held = with_selections_ref(|s| s.selected.as_ref().map(|held| (held.anchor, held.focus)));
    let now = selected
        .as_ref()
        .map(|selected| (selected.anchor, selected.focus));
    if now != held && selected.as_ref().is_some_and(Selected::takes_any) {
        crate::press::text_takes_stroke();
    }
    let changes = held.is_some() || selected.is_some();
    if changes {
        hold(selected);
    }
    changes
}

/// Where a paragraph stands in a table: its row, the cells of the row a copy takes, and which of them it is in.
struct InRow {
    row: NodeId,
    cells: Rc<[NodeId]>,
    at: usize,
}

impl InRow {
    /// Where `node` stands, `beside` being where the paragraph before it does; `None` outside every row.
    fn of(node: NodeId, beside: Option<&InRow>) -> Option<Self> {
        let mut above = crate::input_region::lineage(node);
        let cell = above.find(|&at| is_cell(at))?;
        let row = above.find(|&at| shape_of(at) == Some(Shape::Row))?;
        let cells = match beside.filter(|beside| beside.row == row) {
            Some(beside) => Rc::clone(&beside.cells),
            None => cells_of(row),
        };
        let at = cells.iter().position(|&at| at == cell)?;
        Some(Self { row, cells, at })
    }
}

/// The cells of `row` that are shown and not left out of the block around, in reading order.
fn cells_of(row: NodeId) -> Rc<[NodeId]> {
    let mut cells = Vec::new();
    crate::input_region::visit_inside(row, |node| {
        if layout_reactive::peek_display_none(node) {
            return false;
        }
        let is_cell = is_cell(node);
        if is_cell && is_selected_at(node) {
            cells.push(node);
        }
        !is_cell
    });
    cells.into()
}

/// What stands between the words of two paragraphs one after the other: a tab for each cell from one to the other, those with no words of their own included, so every word stays in its column.
fn joint(before: Option<&InRow>, after: Option<&InRow>) -> String {
    let tabs = |count: usize| "\t".repeat(count);
    match (before, after) {
        (Some(before), Some(after)) if before.row == after.row => match after.at - before.at {
            0 => " ".to_string(),
            apart => tabs(apart),
        },
        _ => {
            let left = before.map_or(0, |before| before.cells.len() - 1 - before.at);
            let skipped = after.map_or(0, |after| after.at);
            format!("{}\n{}", tabs(left), tabs(skipped))
        }
    }
}

/// A key nothing on the surface took: the primary modifier with C copies what is selected and with A selects all of the block the selection or the focused control is in, and Shift with a caret key stretches the selection as it would move a field's caret. Every other key is left alone, and so is every key while nothing is selected.
pub(crate) fn key(press: &KeyPress) -> EventResult {
    if crate::conventions::selects_text() {
        return EventResult::Ignored;
    }
    let KeyPress {
        key,
        modifiers: mods,
        ..
    } = press;
    match crate::keyboard::letter_with_primary(press, &['a', 'c']) {
        Some('c') => match copy() {
            true => EventResult::Handled,
            false => EventResult::Ignored,
        },
        Some('a') => select_all(),
        _ if mods.is_shift => match CaretKey::of(key, mods, keyboard_convention()) {
            Some(CaretKey::Move(reach, way)) => stretch(Move {
                key: key.clone(),
                reach,
                way,
            }),
            _ => EventResult::Ignored,
        },
        _ => EventResult::Ignored,
    }
}

/// Whether [`select_all`] has a block to select all of with the keyboard on `control`, read reactively; never where a document selects its own text.
pub(crate) fn use_selects_all(control: Option<crate::focus::FocusId>) -> bool {
    let starts_one = || {
        let node = control.and_then(crate::focus::node_of);
        node.is_some_and(|node| {
            crate::focus::use_way_from(node)
                .into_iter()
                .any(starts_block)
        })
    };
    !crate::conventions::selects_text() && (use_text_selected() || starts_one())
}

/// Selects all of the block the selection is in, or that the control holding the keyboard is in where nothing is selected.
pub(crate) fn select_all() -> EventResult {
    let block = with_selections_ref(|s| s.selected.as_ref().map(|held| held.block)).or_else(|| {
        let focused = crate::focus::current().and_then(crate::focus::node_of)?;
        let lineage: Vec<NodeId> = crate::input_region::lineage(focused).collect();
        lineage.into_iter().rev().find(|&at| starts_block(at))
    });
    let Some(block) = block else {
        return EventResult::Ignored;
    };
    let order = Order::of(block);
    let (Some(anchor), Some(focus)) = (order.outermost(Edge::Start), order.outermost(Edge::End))
    else {
        return EventResult::Ignored;
    };
    hold(Some(Selected {
        block,
        order: Rc::new(order),
        anchor,
        focus,
        origin: (anchor, focus),
        goal_x: None,
        awaiting: None,
        by_finger: with_selections_ref(|s| s.selected.as_ref().is_some_and(|held| held.by_finger)),
    }));
    EventResult::Handled
}

/// Moves the selection's focus as a caret key pressed with Shift moves a field's caret, from one paragraph into the next at their ends. A focus in a row that is not built has the row built first, and moves once it is.
fn stretch(by: Move) -> EventResult {
    let Some(mut held) = standing() else {
        return EventResult::Ignored;
    };
    let Spot::In {
        paragraph: node,
        at,
    } = held.focus
    else {
        held.awaiting = Some(by);
        hold(Some(held));
        return EventResult::Handled;
    };
    let Some(here) = paragraph(node) else {
        return EventResult::Ignored;
    };
    let Move { key, reach, way } = by;
    let laid = here.laid();
    let at = floor_boundary(&laid.text, at);
    let sideways = matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight));
    let way = match (sideways && laid.rtl_at(at), way) {
        (true, TextWay::Back) => TextWay::On,
        (true, TextWay::On) => TextWay::Back,
        (false, way) => way,
    };
    let into_neighbor = |way: TextWay, step: fn(&str) -> usize| {
        let stop = held.order.beside(held.focus, way)?;
        Some(match stop {
            Stop::Paragraph(node) => Spot::In {
                paragraph: node,
                at: step(&paragraph(node)?.text()),
            },
            Stop::Row { .. } => Spot::at(entered_by(way), stop),
        })
    };
    let here_at = |at: usize| Spot::In {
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
        (Reach::TextEdge, TextWay::Back) => held.order.outermost(Edge::Start),
        (Reach::TextEdge, TextWay::On) => held.order.outermost(Edge::End),
        (Reach::Row, way) => {
            let x = goal_x.unwrap_or_else(|| surface_x(&here, laid.x_of(at)));
            held.goal_x = Some(x);
            row_step(&here, &laid, at, way, x, held.order.beside(held.focus, way))
        }
    };
    if let Some(focus) = moved {
        held.focus = focus;
        hold(Some(held));
    }
    EventResult::Handled
}

/// The edge a selection stretched `way` reaches first of what it goes into.
fn entered_by(way: TextWay) -> Edge {
    match way {
        TextWay::On => Edge::Start,
        TextWay::Back => Edge::End,
    }
}

/// The surface x of `x`, in the space `paragraph`'s leaf is laid out in.
fn surface_x(paragraph: &Paragraph, x: f32) -> f32 {
    let r = paragraph.set_in();
    on_surface(paragraph).map_or(x, |drawn| drawn.x + (x - r.x))
}

/// The spot one row `way` from `at` in `here`, nearest the surface x `x`: on the next row of the paragraph, or past its last row on the nearest row of `beyond`, what is beside it.
fn row_step(
    here: &Paragraph,
    laid: &Laid,
    at: usize,
    way: TextWay,
    x: f32,
    beyond: Option<Stop>,
) -> Option<Spot> {
    let land = |paragraph: &Paragraph, laid: &Laid, row: usize| {
        let r = paragraph.set_in();
        let local_x = on_surface(paragraph).map_or(x, |drawn| r.x + (x - drawn.x));
        Spot::In {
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
    let beyond = beyond?;
    let Stop::Paragraph(next) = beyond else {
        return Some(Spot::at(entered_by(way), beyond));
    };
    let next = paragraph(next)?;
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

#[cfg(test)]
#[path = "text_selection.rows.test.rs"]
mod rows_tests;

#[cfg(test)]
#[path = "text_selection.formatted.test.rs"]
mod formatted_tests;

#[cfg(test)]
#[path = "text_selection.stroke.test.rs"]
mod stroke_tests;

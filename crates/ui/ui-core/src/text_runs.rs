//! The runs of a paragraph written as several: text, boxes set among it, and groups of both that come and go with what they read.

use std::cell::{Cell, OnceCell, RefCell};
use std::hash::Hash;
use std::rc::Rc;

use layout_core::{LayoutError, NodeId};
use platform_core::{Destination, IntoDestination};
use reactive_core::{OwnerId, ReadSignal, RowSource, RwSignal, effect, signal, without_state};
use renderer_core::{Color, Declared, InlineBox, Span};

use crate::disposal::retire;
use crate::keyed_values::{KeyedValues, RowItem};
use crate::layout_item::{BuildPass, Child, LayoutItem, TrackedChildren, box_item, make_child};
use crate::markup::{
    MarkupCall, MarkupCallKeys, MarkupEach, MarkupFlow, MarkupNode, MarkupPositional,
};
use crate::row_keys::{Occurrences, hash_key, index_by_key};
use crate::serial::Serial;

/// One run of a paragraph built with [`Text::runs`](crate::Text::runs): its string, what it declares over the paragraph's style, the ground it is drawn on, where it links, and the reading set above it; a box set among the words in its place; or a group of runs that follows a list.
pub struct TextRun(Said);

enum Said {
    Run(Run),
    Box(Run, Box<dyn LayoutItem>),
    Group(Box<dyn FnOnce(&Rc<Runs>) -> Rc<Group>>),
}

struct Run {
    content: Rc<dyn Fn() -> String>,
    over: Option<Rc<dyn Fn() -> Declared>>,
    fill: Option<Rc<dyn Fn() -> Option<Color>>>,
    link: Option<Rc<dyn Fn() -> Option<Destination>>>,
    prefetch: Option<Rc<dyn Fn() -> bool>>,
    ruby: Option<Rc<dyn Fn() -> Option<String>>>,
}

impl Run {
    fn new(content: impl Fn() -> String + 'static) -> Self {
        Self {
            content: Rc::new(content),
            over: None,
            fill: None,
            link: None,
            prefetch: None,
            ruby: None,
        }
    }

    fn is_plain(&self) -> bool {
        self.over.is_none() && self.fill.is_none() && self.link.is_none() && self.ruby.is_none()
    }

    fn declared(&self) -> Declared {
        self.over.as_ref().map(|over| over()).unwrap_or_default()
    }
}

impl TextRun {
    /// A run of text read from `content` each time it is drawn.
    pub fn new(content: impl Fn() -> String + 'static) -> Self {
        Self(Said::Run(Run::new(content)))
    }

    /// A box set among the paragraph's words in place of a run of text, as one unit no line breaks inside: it stands on its line's baseline, by the first line of text inside it or else by its bottom edge, and moves to the next line whole where it does not fit, alone or with the word before it as it [says](crate::InlineItem::kept_with_word). It keeps its own behaviour, so a control in it is pressed, hovered and focused as anywhere else. A reader meets it where it stands in the sentence and the keyboard reaches it there in Tab order; a selection steps over it as one character and copies the words it [says](crate::Selectable::copies) or shows in its place, or nothing for a control or a box that does neither. What [`declaring`](Self::declaring) says of the run sizes the line around the box as the run's text would; a ground, a link or a reading has nothing to go on and is not used.
    pub fn holding(item: impl LayoutItem + 'static) -> Self {
        let stand_in = Run::new(|| renderer_core::OBJECT_REPLACEMENT.to_string());
        Self(Said::Box(stand_in, box_item(item)))
    }

    /// The runs of a list, where they stand among the others: `source` reads its items, `key` gives each its identity, and `build` makes the runs of one from a signal of the item now under its key. The citations of an answer that arrive while it is written, a name that is a link once it is known.
    ///
    /// The paragraph stays one text through it: an item whose key stays keeps the boxes it built, their nodes and what they hold, an open hover card or a focused control, and its runs follow what it now carries; one that arrives is built where it stands among the others, and one that is gone leaves with its boxes at once. A run built this way may be a list in turn. What [`declaring`](Self::declaring), [`fill`](Self::fill), [`to`](Self::to) and [`ruby`](Self::ruby) say has no run of its own to go on here and is not used.
    pub fn each<Item, Key>(
        source: impl RowSource<Item>,
        key: impl Fn(&Item) -> Key + 'static,
        build: impl Fn(ReadSignal<Item>) -> Result<Vec<TextRun>, LayoutError> + 'static,
    ) -> Self
    where
        Item: RowItem,
        Key: Hash + 'static,
    {
        Self::keyed(source, move |item, _| hash_key(&key(item)), build)
    }

    /// [`each`](Self::each) for items with no key: the runs at a position stay and follow whatever item is now there.
    pub fn each_positional<Item: RowItem>(
        source: impl RowSource<Item>,
        build: impl Fn(ReadSignal<Item>) -> Result<Vec<TextRun>, LayoutError> + 'static,
    ) -> Self {
        Self::keyed(source, |_, index| index as u64, build)
    }

    fn keyed<Item: RowItem>(
        source: impl RowSource<Item>,
        key: impl Fn(&Item, usize) -> u64 + 'static,
        build: impl Fn(ReadSignal<Item>) -> Result<Vec<TextRun>, LayoutError> + 'static,
    ) -> Self {
        let values = KeyedValues::new();
        let held = values.clone();
        Self::grouped(
            move || source.lend(|rows| rows.kept()),
            key,
            move |item: &Item, key| values.sync(item, key),
            move |item: &Item, key| build(held.hold(item.clone(), key)),
        )
    }

    fn grouped<Item: 'static>(
        source: impl Fn() -> Rc<Vec<Item>> + 'static,
        key: impl Fn(&Item, usize) -> u64 + 'static,
        sync: impl Fn(&Item, u64) + 'static,
        build: impl Fn(&Item, u64) -> Result<Vec<TextRun>, LayoutError> + 'static,
    ) -> Self {
        Self(Said::Group(Box::new(move |runs| {
            let group = Rc::new(Group {
                rows: RefCell::default(),
                changed: signal(0),
            });
            let (runs, followed) = (Rc::clone(runs), Rc::clone(&group));
            let serial = Serial::new();
            effect(move || {
                serial.run(source(), |items| {
                    followed.reconcile(&runs, &items, &key, &sync, &build);
                });
            });
            group
        })))
    }

    /// Restyles the run: what `over` declares wins over the paragraph's style for its stretch, re-read when what it reads changes.
    pub fn declaring(self, over: impl Fn() -> Declared + 'static) -> Self {
        self.amended(|run| run.over = Some(Rc::new(over)))
    }

    /// Draws the run on a ground of its own, re-read when what it reads changes, across the height of each line it takes: what was searched for, words set apart. A color, or an `Option` of one for a ground shown only sometimes.
    pub fn fill<C: Into<Option<Color>>>(self, fill: impl Fn() -> C + 'static) -> Self {
        self.amended(|run| run.fill = Some(Rc::new(move || fill().into())))
    }

    /// Makes the run a link, the way [`StyledContainer::to`](crate::StyledContainer::to) makes a box one: a route, an anchor or an external URI, or an `Option` of one for a link with nowhere to go right now.
    pub fn to<D: IntoDestination>(self, destination: impl Fn() -> D + 'static) -> Self {
        self.amended(|run| run.link = Some(Rc::new(move || destination().into_destination())))
    }

    /// Whether the page the run [links](Self::to) to is prepared as a person comes to it, as [`StyledContainer::prefetch`](crate::StyledContainer::prefetch) says of a box. It is unless this reads false.
    pub fn prefetch(self, prefetch: impl Fn() -> bool + 'static) -> Self {
        self.amended(|run| run.prefetch = Some(Rc::new(prefetch)))
    }

    /// Sets `reading` above the run, its ruby, re-read when what it reads changes: the run is its base and stays on one line, and a screen reader hears the base and then its reading. A string, or an `Option` of one for a reading shown only sometimes (see [`IntoRubyReading`]). The paragraph's [`RubyStyle`](renderer_core::RubyStyle) sizes it.
    pub fn ruby<R: IntoRubyReading>(self, reading: impl Fn() -> R + 'static) -> Self {
        self.amended(|run| run.ruby = Some(Rc::new(move || reading().into_ruby_reading())))
    }

    fn amended(mut self, amend: impl FnOnce(&mut Run)) -> Self {
        match &mut self.0 {
            Said::Run(run) | Said::Box(run, _) => amend(run),
            Said::Group(_) => {}
        }
        self
    }
}

/// What a run's reading is written as ([`TextRun::ruby`]): a string, or an `Option` of one, `None` setting no reading.
pub trait IntoRubyReading {
    /// The reading, or `None` for a run with none.
    fn into_ruby_reading(self) -> Option<String>;
}

impl IntoRubyReading for String {
    fn into_ruby_reading(self) -> Option<String> {
        Some(self)
    }
}

impl IntoRubyReading for &str {
    fn into_ruby_reading(self) -> Option<String> {
        Some(self.to_owned())
    }
}

impl<R: IntoRubyReading> IntoRubyReading for Option<R> {
    fn into_ruby_reading(self) -> Option<String> {
        self.and_then(IntoRubyReading::into_ruby_reading)
    }
}

/// A run of a paragraph once what it holds, if anything, is part of the paragraph's layout.
enum Piece {
    Run(Run),
    Box(Run, Child),
    Group(Rc<Group>),
}

/// The runs of a paragraph, as they stand now each time they are read.
pub(crate) struct Runs {
    pieces: OnceCell<Vec<Piece>>,
    node: Cell<Option<NodeId>>,
}

impl Runs {
    pub(crate) fn new(runs: Vec<TextRun>) -> Rc<Self> {
        let made = Rc::new(Self {
            pieces: OnceCell::new(),
            node: Cell::new(None),
        });
        let pieces = made.pieces_of(runs);
        made.pieces
            .set(pieces)
            .unwrap_or_else(|_| unreachable!("the runs were just made"));
        made
    }

    fn pieces_of(self: &Rc<Self>, runs: Vec<TextRun>) -> Vec<Piece> {
        runs.into_iter()
            .map(|run| match run.0 {
                Said::Run(run) => Piece::Run(run),
                Said::Box(run, item) => Piece::Box(run, make_child(item)),
                Said::Group(follow) => Piece::Group(follow(self)),
            })
            .collect()
    }

    /// Whether a box may ever stand among the runs.
    pub(crate) fn may_hold(&self) -> bool {
        self.pieces()
            .iter()
            .any(|piece| !matches!(piece, Piece::Run(_)))
    }

    fn pieces(&self) -> &[Piece] {
        self.pieces.get().map_or(&[], Vec::as_slice)
    }

    /// The boxes among the words, in reading order, subscribing the caller to their coming and going.
    pub(crate) fn boxes(&self) -> TrackedChildren {
        let mut boxes = Vec::new();
        visit(self.pieces(), &mut |_, held| boxes.extend(held.cloned()));
        boxes
    }

    /// Makes the boxes the children of the paragraph's `node`, now and each time some come or go.
    pub(crate) fn laid_in(&self, node: NodeId) -> Result<(), LayoutError> {
        self.node.set(Some(node));
        self.place()
    }

    fn place(&self) -> Result<(), LayoutError> {
        let Some(node) = self.node.get() else {
            return Ok(());
        };
        let nodes: Vec<NodeId> = self.boxes().iter().map(Child::node).collect();
        crate::context::set_children(node, &nodes)
    }

    pub(crate) fn text(&self) -> String {
        let mut text = String::new();
        visit(self.pieces(), &mut |run, _| text.push_str(&(run.content)()));
        text
    }

    pub(crate) fn spans(&self) -> Vec<Span> {
        let mut at = 0u32;
        let mut spans = Vec::new();
        visit(self.pieces(), &mut |run, held| {
            let start = at;
            at += (run.content)().len() as u32;
            if let Some(held) = held {
                let span = Span::new(start..at, run.declared());
                spans.push(span.holding(InlineBox {
                    kept_with_word: crate::inline_item::stays_beside_words(held.node()),
                    ..InlineBox::default()
                }));
            } else if !run.is_plain() {
                let mut span = Span::new(start..at, run.declared());
                span.fill = run.fill.as_ref().and_then(|fill| fill());
                span.link = run.link.as_ref().and_then(|link| link());
                span.ruby = run.ruby.as_ref().and_then(|ruby| ruby()).map(Into::into);
                spans.push(span);
            }
        });
        spans
    }

    /// Whether the page the span at `index` of [`spans`](Self::spans) links to is prepared ahead.
    pub(crate) fn prefetches(&self, index: usize) -> bool {
        let mut prefetches = Vec::new();
        visit(self.pieces(), &mut |run, held| {
            if held.is_some() || !run.is_plain() {
                prefetches.push(run.prefetch.clone());
            }
        });
        let prefetch = prefetches.into_iter().nth(index).flatten();
        prefetch.is_none_or(|prefetch| prefetch())
    }
}

/// Hands `see` each run of `pieces` that stands now with the box it holds, if any, subscribing the caller to the groups among them.
fn visit(pieces: &[Piece], see: &mut impl FnMut(&Run, Option<&Child>)) {
    for piece in pieces {
        match piece {
            Piece::Run(run) => see(run, None),
            Piece::Box(run, held) => see(run, Some(held)),
            Piece::Group(group) => {
                group.changed.get();
                // Let go of before the runs are read, since reading one may bring the group up to date.
                let rows = group.rows.borrow().clone();
                for row in rows {
                    visit(&row.pieces, see);
                }
            }
        }
    }
}

/// Runs that follow a list, a row of them for each of its items.
struct Group {
    rows: RefCell<Vec<Rc<Row>>>,
    changed: RwSignal<u64>,
}

struct Row {
    key: u64,
    owner: OwnerId,
    pieces: Vec<Piece>,
}

impl Group {
    /// Brings the rows in line with `items`: a key that stays keeps its row, a new one is built, and one that is gone is let go once the paragraph no longer holds its boxes.
    fn reconcile<Item>(
        &self,
        runs: &Rc<Runs>,
        items: &[Item],
        key: impl Fn(&Item, usize) -> u64,
        sync: impl Fn(&Item, u64),
        build: impl Fn(&Item, u64) -> Result<Vec<TextRun>, LayoutError>,
    ) {
        let was = self.rows.borrow().clone();
        let was_keys: Vec<u64> = was.iter().map(|row| row.key).collect();
        let (mut old, strays) = index_by_key(was_keys.iter().copied(), was);
        let mut occurrences = Occurrences::new();
        let mut pass = BuildPass::start();
        let mut rows = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let key = occurrences.identify(key(item, index));
            sync(item, key);
            rows.push(old.remove(&key).unwrap_or_else(|| {
                let (pieces, owner) = pass
                    .build_owned(|| Ok(runs.pieces_of(build(item, key)?)))
                    .expect("the runs of a list item build");
                Rc::new(Row { key, owner, pieces })
            }));
        }
        pass.keep();
        if rows.iter().map(|row| row.key).eq(was_keys) {
            return;
        }
        self.rows.replace(rows);
        reactive_core::batch(|| {
            let _ = reactive_core::untrack(|| runs.place());
            self.changed.update(|changed| *changed += 1);
        });
        for row in old.into_values().chain(strays) {
            let mut nodes = Vec::new();
            reactive_core::untrack(|| {
                visit(&row.pieces, &mut |_, held| {
                    nodes.extend(held.map(Child::node))
                });
            });
            retire(Some(row.owner), nodes);
        }
    }
}

/// The runs of a paragraph as markup writes them: a `span` is a run, anything else a box, and what an `if`, a `match` or a `for` holds a group of both.
pub struct TextRuns(Vec<TextRun>);

impl TextRuns {
    /// Holds `run` after those already written.
    pub fn say(&mut self, run: TextRun) {
        self.0.push(run);
    }
}

/// The runs `write` writes, in order.
pub fn text_runs(
    write: impl FnOnce(&mut TextRuns) -> Result<(), LayoutError>,
) -> Result<Vec<TextRun>, LayoutError> {
    let mut runs = TextRuns(Vec::new());
    write(&mut runs)?;
    Ok(runs.0)
}

impl MarkupNode for TextRuns {
    fn node(&mut self, item: impl LayoutItem + 'static) {
        self.say(TextRun::holding(item));
    }

    fn nodes(&mut self, items: Vec<Box<dyn LayoutItem>>) {
        self.0.extend(items.into_iter().map(TextRun::holding));
    }
}

impl<P, I: LayoutItem + 'static> MarkupCall<P, I> for TextRuns {
    fn call(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<I, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.say(TextRun::holding(build(props)?));
        Ok(())
    }
}

impl<P, I: LayoutItem + 'static> MarkupCallKeys<P, I> for TextRuns {
    fn call_with_keys(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<I, LayoutError> + 'static,
        keys: impl Fn(Box<dyn LayoutItem>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.say(TextRun::holding(keys(box_item(build(props)?))?));
        Ok(())
    }
}

impl<Key: Hash + 'static> MarkupEach<Key> for TextRuns {
    type Row = Self;

    fn each<T: RowItem>(
        &mut self,
        source: impl RowSource<T>,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut Self, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        _gap: f32,
    ) -> Result<(), LayoutError> {
        self.say(TextRun::each(source, key, move |item| {
            text_runs(|runs| row(runs, item))
        }));
        Ok(())
    }
}

impl MarkupPositional for TextRuns {
    fn each_positional<T: RowItem>(
        &mut self,
        source: impl RowSource<T>,
        row: impl Fn(&mut Self, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        _gap: f32,
    ) -> Result<(), LayoutError> {
        self.say(TextRun::each_positional(source, move |item| {
            text_runs(|runs| row(runs, item))
        }));
        Ok(())
    }
}

impl MarkupFlow for TextRuns {
    type Branch = Self;

    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut Self, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        if let Some((_, held)) = without_state(&source) {
            return body(self, signal(held).read_only());
        }
        let values = KeyedValues::new();
        let held = values.clone();
        self.say(TextRun::grouped(
            move || Rc::new(vec![source()]),
            |(which, _): &(Which, Value), _| hash_key(which),
            move |(_, value), key| values.sync(value, key),
            move |(_, value), key| text_runs(|runs| body(runs, held.hold(value.clone(), key))),
        ));
        Ok(())
    }

    fn repeat<Run: Hash + 'static>(
        &mut self,
        source: impl Fn() -> Run + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.branch(move || (source(), ()), move |runs, _| body(runs))
    }
}

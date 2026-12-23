//! [`Markup`] and [`markup`]: a prop's content described by the calls its markup makes, one per thing it holds, and turned into a value by the prop's own type; and [`ChildrenSink`], what those calls build for a [`Children`] prop.

use std::hash::Hash;

use layout_core::{LayoutError, LayoutStyle};
use reactive_core::{ReadSignal, reads_state};

use crate::child_host::{ChildSlot, fragment, fragment_branches, fragment_positional};
use crate::children::Children;
use crate::container::Container;
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::ScrollViewport;
use crate::virtual_list::{VirtualItem, VirtualList, VirtualRows};

/// A prop whose content is written as markup: a description made of the calls [`markup`] hands a sink, which this type turns into a value of its own.
///
/// A `.rsx` describes a prop's content knowing nothing of the prop's type — a component call is a call, a loop a loop — so the type is what decides what the description builds. [`Children`] builds each call into an item where the component places it; a type that only declares what it holds can keep the props of each call and build nothing.
///
/// Which calls a description may make is what the sink implements: [`MarkupCall`], [`MarkupCallKeys`], [`MarkupNode`], [`MarkupVirtual`] and [`MarkupVirtualPositional`] (handed over through [`virtual_loop`] and [`virtual_loop_positional`], which ask [`MarkupVirtualBeside`] of a loop beside anything else), [`MarkupEach`], [`MarkupPositional`] and [`MarkupFlow`]. A sink that leaves one out refuses that call at compile time, on the line of markup that made it.
pub trait Markup: Sized + 'static {
    /// What the description writes into, one call per thing it holds.
    type Sink: 'static;

    /// The value `recipe` describes. The type decides when, and how often, `recipe` runs into a sink of its own.
    fn from_recipe(recipe: impl Fn(&mut Self::Sink) -> Result<(), LayoutError> + 'static) -> Self;
}

/// The `M` that `recipe` describes: what a `.rsx` hands a prop whose content it writes as markup, the prop's type deciding what that content builds.
///
/// The recipe makes each call through the trait that names it, `MarkupCall::call(sink, …)`, never as a method of the sink: the sink's type is `M`'s to say, and rustc learns `M` from the setter the value is handed to only after it has read the recipe, so a method would be looked up on a type it does not know yet.
pub fn markup<M: Markup>(recipe: impl Fn(&mut M::Sink) -> Result<(), LayoutError> + 'static) -> M {
    M::from_recipe(recipe)
}

/// A component call, `button label:"Save"`: its props, built where the markup stands, and `build`, the component, which makes a `Made` from them.
///
/// `Made` is what the component's signature says it makes: an item for a component built where its call stands, or what a component declaring itself to the content holding it makes instead, which only a sink of that content takes.
pub trait MarkupCall<P, Made> {
    /// Holds a call to `build` with `props`.
    fn call(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<Made, LayoutError> + 'static,
    ) -> Result<(), LayoutError>;
}

/// A component call written with keys of its own — placement and `shown:`, accessibility, `clip:` — which `keys` applies to the item the component made, as the call places it where it stands.
#[diagnostic::on_unimplemented(
    message = "`{Self}` lays out and draws what it holds itself, so a call in it takes no keys of its own",
    label = "this call's own keys",
    note = "placement, `shown:`, accessibility and `clip:` apply to an item a call places where it stands: to leave out something this content holds, write an `if` around its call"
)]
pub trait MarkupCallKeys<P, Made> {
    /// Holds a call to `build` with `props`, whose item `keys` places, names or clips.
    fn call_with_keys(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<Made, LayoutError> + 'static,
        keys: impl Fn(Box<dyn LayoutItem>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<(), LayoutError>;
}

/// What is already built where the markup stands: a built-in tag, `row` or `text`, which the view builds itself, and what a `children` placeholder places.
#[diagnostic::on_unimplemented(
    message = "`{Self}` holds no built-in tag",
    label = "a built-in tag builds an item where it stands",
    note = "this content declares what it holds rather than building it: write a component call here, or the tag inside a component's own content"
)]
pub trait MarkupNode {
    /// Holds `item`, built by a built-in tag.
    fn node(&mut self, item: impl LayoutItem + 'static);

    /// Holds `items`, which a `children` placeholder built from the recipe it names.
    fn nodes(&mut self, items: Vec<Box<dyn LayoutItem>>);
}

/// How a `virtual` loop finds the rows its enclosing scroll shows.
#[derive(Clone)]
pub enum RowWindow {
    /// Every row is `row_height` tall, so the rows on screen are found by division: `row_height:`.
    Fixed {
        /// The scroll viewport whose position decides which rows are on screen.
        viewport: ScrollViewport,
        /// The height of every row, in logical pixels.
        row_height: f32,
    },
    /// Each row is measured once built and stands at `rows`' estimate until then, and rows are built `overscan` px past each edge of the view: `estimated_height:`.
    Measured {
        /// The measured heights of the rows built so far, and the estimate for the rest.
        rows: VirtualRows,
        /// How far past each edge of the view rows are built, in logical pixels.
        overscan: f32,
    },
}

/// A `virtual` loop with a `key`, `for x in $items key x.id virtual row_height:28`: rows built only while its enclosing scroll shows them, each kept while an item with its key is there.
///
/// The sink is handed how the loop is windowed and what builds a row, never a list already built, so a holder that does something of its own with each row (makes it draggable, counts it) can window them itself.
#[diagnostic::on_unimplemented(
    message = "`{Self}` holds no `virtual` loop keyed by `{Key}`",
    label = "a `virtual` loop",
    note = "this content's holder builds only the rows of it that are shown, as a `virtual` loop would, or names what it holds by another key: write the loop without `virtual`, or key it as the holder does"
)]
pub trait MarkupVirtual<Key> {
    /// What a row is written into.
    type Row;

    /// Holds the rows `row` describes, one per item `source` reads, built while `window` finds them on screen.
    fn windowed<T: VirtualItem>(
        &mut self,
        window: RowWindow,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut Self::Row, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError>;
}

/// A `virtual` loop with no `key`, `for x in $items virtual row_height:28`: the row at a position follows whatever item is now there, through a signal of it, and is built only while its enclosing scroll shows it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` holds no `virtual` loop without a `key`",
    label = "a `virtual` loop",
    note = "this content's holder builds only the rows of it that are shown, as a `virtual` loop would, or names what it holds by a key: write the loop without `virtual`, or give it a `key`"
)]
pub trait MarkupVirtualPositional {
    /// What a row is written into.
    type Row;

    /// Holds the rows `row` describes, one per position `source` reads, built while `window` finds them on screen.
    fn windowed_positional<T: VirtualItem>(
        &mut self,
        window: RowWindow,
        source: impl Fn() -> Vec<T> + 'static,
        row: impl Fn(&mut Self::Row, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError>;
}

/// What a `virtual` loop written outside any `scroll` is handed in place of its window, which no holder's rows are windowed by.
#[derive(Clone, Copy, Debug)]
pub struct Unscrolled;

/// A `virtual` loop that is all its content holds.
#[derive(Clone, Copy, Debug)]
pub struct LoopAlone;

/// A `virtual` loop written beside anything else in its content, a title above it or a second loop.
#[derive(Clone, Copy, Debug)]
pub struct LoopBeside;

/// What a holder's rows are windowed by, a [`RowWindow`] or [`Unscrolled`]: implemented on the row type rather than the holder, so a holder that takes no `virtual` loop has no row type to ask, and gives its own refusal alone.
#[diagnostic::on_unimplemented(
    message = "a `virtual` loop needs an enclosing `scroll`: it builds only the rows that viewport shows, and outside one there is no viewport to ask",
    label = "a `virtual` loop outside any `scroll`",
    note = "write the loop inside a `scroll`, or without `virtual`"
)]
pub trait WindowedBy<W> {
    /// The window the rows are built in.
    fn window(window: W) -> RowWindow;
}

impl<R> WindowedBy<RowWindow> for R {
    fn window(window: RowWindow) -> RowWindow {
        window
    }
}

/// Where a `virtual` loop stands among what its holder `S` holds, [`LoopAlone`] or [`LoopBeside`]: implemented on the row type rather than the holder, so a holder that takes no `virtual` loop has no row type to ask, and gives its own refusal alone.
pub trait PlacedIn<S, P> {}

impl<R, S> PlacedIn<S, LoopAlone> for R {}

impl<R, S: MarkupVirtualBeside> PlacedIn<S, LoopBeside> for R {}

/// A `virtual` loop with a `key`, as markup hands it to `sink`: windowed by `window` and standing as `placement` says. Refused where the sink takes no such loop, and otherwise where it is unscrolled or stands beside something its sink holds it apart from. `window` and `placement` come first, so they are what the loop says rather than what the sink would infer them as.
pub fn virtual_loop<Key, S, T, W, P>(
    window: W,
    placement: P,
    sink: &mut S,
    source: impl Fn() -> Vec<T> + 'static,
    key: impl Fn(&T) -> Key + 'static,
    row: impl Fn(&mut S::Row, T) -> Result<(), LayoutError> + 'static,
) -> Result<(), LayoutError>
where
    S: MarkupVirtual<Key>,
    S::Row: WindowedBy<W> + PlacedIn<S, P>,
    T: VirtualItem,
{
    let _ = placement;
    sink.windowed(S::Row::window(window), source, key, row)
}

/// A `virtual` loop without a `key`, as markup hands it to `sink`, refused as [`virtual_loop`] refuses one with a `key`.
pub fn virtual_loop_positional<S, T, W, P>(
    window: W,
    placement: P,
    sink: &mut S,
    source: impl Fn() -> Vec<T> + 'static,
    row: impl Fn(&mut S::Row, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
) -> Result<(), LayoutError>
where
    S: MarkupVirtualPositional,
    S::Row: WindowedBy<W> + PlacedIn<S, P>,
    T: VirtualItem,
{
    let _ = placement;
    sink.windowed_positional(S::Row::window(window), source, row)
}

/// A holder that takes a `virtual` loop beside anything else in its content: one that windows the loop's rows as all it holds leaves this out, so the markup that puts something beside the loop is refused where it is written.
#[diagnostic::on_unimplemented(
    message = "`{Self}` takes a `virtual` loop only as all it holds",
    label = "a `virtual` loop beside something else",
    note = "this content's holder windows the rows of one `virtual` loop and holds nothing else: write the loop alone in it, or without `virtual`"
)]
pub trait MarkupVirtualBeside {}

/// A loop over a reading, `for x in $items key x.id`, or over a value named by a `key`: one row per item, kept while an item with its key is there.
///
/// `Key` is a parameter of the trait rather than of the method, so a sink can say which keys it takes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` holds no loop keyed by `{Key}`",
    label = "this loop's key",
    note = "a loop's `key` names its rows, so it is of the type the content holding the loop names what it holds by"
)]
pub trait MarkupEach<Key> {
    /// What a row is written into: the sink itself, or what that sink makes of the rows of a loop.
    type Row;

    /// Holds the rows `row` describes, one per item `source` reads, rebuilding a row when its item's `key` is new. `gap` spaces the rows, `0.0` for none.
    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut Self::Row, T) -> Result<(), LayoutError> + 'static,
        gap: f32,
    ) -> Result<(), LayoutError>;
}

/// A loop over a reading with no key, `for x in $items`: the row at a position stays where it is and follows whatever item is now there, through a signal of it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` holds no loop without a `key`",
    label = "this loop names its items by nothing",
    note = "what this content holds is named by a key, so a row keeps its name when the items move: write `key` and what names an item after the loop's source, `for x in $items key x.id`"
)]
pub trait MarkupPositional {
    /// Holds the rows `row` describes, one per position `source` reads, each handed a signal of the item at its position. `gap` spaces the rows, `0.0` for none.
    fn each_positional<T: Clone + 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        row: impl Fn(&mut Self, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        gap: f32,
    ) -> Result<(), LayoutError>;
}

/// What the markup holds depending on a value read when it is described: a branch of an `if` or a `match`, or the rows of a `for` without a `key`.
pub trait MarkupFlow {
    /// What a branch of an `if` or a `match` is written into: the sink itself, or what that sink makes of what may stand in a branch, whose place among the rest changes as the branch does.
    type Branch;

    /// An `if`, or a `match` written without `$`: `body` describes what the branch taken holds as it reads now, and again whenever the value `source` works out changes, or only once where `source` reads no state at all.
    fn branch<Key: Hash + Clone + 'static>(
        &mut self,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self::Branch) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError>;

    /// A `for` written without `$` or `key`: `body` describes the rows of every item as the loop reads now, and again whenever the value `source` works out changes, or only once where `source` reads no state at all.
    fn repeat<Key: Hash + Clone + 'static>(
        &mut self,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError>;

    /// A `match` over a reading, `match $mode`: `arm` describes what the value `source` reads holds, and again whenever that value's `key` changes.
    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut Self::Branch, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError>;
}

impl Markup for Children {
    type Sink = ChildrenSink;

    /// A recipe that runs `recipe` each time it is built, so each build makes its items afresh under whatever owner it runs.
    fn from_recipe(
        recipe: impl Fn(&mut ChildrenSink) -> Result<(), LayoutError> + 'static,
    ) -> Self {
        Children::new(move || ChildrenSink::placed(&recipe))
    }
}

/// What a [`Children`] recipe written as markup builds into: the items its calls make, in the order the markup writes them.
///
/// Where the items land decides what a reading region is. A component places its children wherever it chooses, so a region there, a loop or a reading `if` or `match`, is a box of its own that rebuilds inside itself, taken out of layout as `contents` is: what it builds is laid out by the box the component places it in, in that box's direction and with its gap, as a run of items written there is. A loop's row and a reading `match`'s arm land in a box made for them, so a region there reconciles straight into that box, as a region written inside a `row` or `col` does.
pub struct ChildrenSink {
    held: Held,
    written: Written,
}

/// What a reading region among the items a component places is written as.
#[derive(Clone, Copy)]
enum Region {
    /// A `for`.
    Loop,
    /// An `if`, or a `match` written without `$`.
    Branch,
    /// A `match` over a reading.
    Match,
}

impl Region {
    fn name(self) -> &'static str {
        match self {
            Self::Loop => "a loop",
            Self::Branch => "a reading `if` or `match`",
            Self::Match => "a reading `match`",
        }
    }
}

enum Held {
    /// Content a component places itself, wherever it chooses.
    Placed(Vec<Box<dyn LayoutItem>>),
    /// Content of one box made for it: a loop's row, a reading `match`'s arm.
    Cell(Vec<ChildSlot>),
}

/// What a cell's markup wrote, which decides the box the cell is: written while it is described, since what it built cannot tell a lone call from a branch that happened to build one item.
#[derive(Default)]
struct Written {
    items: usize,
    regions: bool,
    placed: bool,
}

impl ChildrenSink {
    fn new(held: Held) -> Self {
        Self {
            held,
            written: Written::default(),
        }
    }

    /// The items `recipe` builds for a component to place.
    fn placed(
        recipe: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        let mut sink = Self::new(Held::Placed(Vec::new()));
        recipe(&mut sink)?;
        match sink.held {
            Held::Placed(items) => Ok(items),
            Held::Cell(_) => unreachable!("a sink keeps where its items land"),
        }
    }

    /// The items `recipe` builds for a component to place, as the slots of a region among them.
    fn placed_slots(
        recipe: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Vec<ChildSlot>, LayoutError> {
        Ok(Self::placed(recipe)?
            .into_iter()
            .map(ChildSlot::stat)
            .collect())
    }

    /// The slots `recipe` builds into the box that holds them.
    fn spliced(
        recipe: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Vec<ChildSlot>, LayoutError> {
        let mut sink = Self::new(Held::Cell(Vec::new()));
        recipe(&mut sink)?;
        Ok(sink.into_slots())
    }

    /// The one item a loop's row or a reading `match`'s arm is: the item itself where its markup wrote a lone call or tag, so whatever holds the row lays out that item; otherwise a column holding everything it built, which reconciles any region written in it.
    pub fn row_item(
        recipe: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let mut sink = Self::new(Held::Cell(Vec::new()));
        recipe(&mut sink)?;
        let Written {
            items,
            regions,
            placed,
        } = sink.written;
        let mut slots = sink.into_slots();
        if items == 1
            && !regions
            && !placed
            && let Some(ChildSlot::Static(item)) = slots.pop()
        {
            return Ok(item);
        }
        let column = LayoutStyle::new().flex_column();
        if regions {
            return Ok(box_item(Container::from_slots(column, slots)?));
        }
        let fixed = slots
            .into_iter()
            .filter_map(|slot| match slot {
                ChildSlot::Static(item) => Some(item),
                ChildSlot::Dynamic(_) => None,
            })
            .collect();
        Ok(box_item(Container::new(column, fixed)?))
    }

    /// Holds the reading `region`, written as `written`, where what it builds lands: straight in the box made for it, or in a box of its own taken out of layout among items a component places, which the error refusing a placement of that box names.
    fn region(&mut self, written: Region, region: ChildSlot) -> Result<(), LayoutError> {
        match &mut self.held {
            Held::Placed(items) => {
                let held = Container::from_slots(LayoutStyle::new().contents(), vec![region])?;
                layout_reactive::name_contents(held.layout_node(), written.name());
                items.push(box_item(held));
            }
            Held::Cell(slots) => slots.push(region),
        }
        Ok(())
    }

    /// What `body` describes as `source` reads now, and again whenever what it works out changes, or only once where it reads no state at all: the branch an `if` takes or the rows of a `for`, as `written` says.
    fn rebuilding<Key: Hash + Clone + 'static>(
        &mut self,
        written: Region,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.written.regions = true;
        let reads = reads_state(&source).1;
        let source = move || vec![source()];
        let key = |value: &Key| value.clone();
        if !reads {
            match &mut self.held {
                Held::Placed(items) => items.extend(Self::placed(&body)?),
                Held::Cell(slots) => slots.extend(Self::spliced(&body)?),
            }
            return Ok(());
        }
        let branches = match self.held {
            Held::Placed(_) => {
                fragment_branches(source, key, move |_| Self::placed_slots(&body), 0.0)
            }
            Held::Cell(_) => fragment_branches(source, key, move |_| Self::spliced(&body), 0.0),
        };
        self.region(written, branches)
    }

    fn into_slots(self) -> Vec<ChildSlot> {
        match self.held {
            Held::Placed(items) => items.into_iter().map(ChildSlot::stat).collect(),
            Held::Cell(slots) => slots,
        }
    }

    fn push(&mut self, item: Box<dyn LayoutItem>) {
        match &mut self.held {
            Held::Placed(items) => items.push(item),
            Held::Cell(slots) => slots.push(ChildSlot::stat(item)),
        }
    }
}

impl<P, I: LayoutItem + 'static> MarkupCall<P, I> for ChildrenSink {
    fn call(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<I, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.written.items += 1;
        self.push(box_item(build(props)?));
        Ok(())
    }
}

impl<P, I: LayoutItem + 'static> MarkupCallKeys<P, I> for ChildrenSink {
    fn call_with_keys(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<I, LayoutError> + 'static,
        keys: impl Fn(Box<dyn LayoutItem>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        MarkupCall::call(self, props, move |props| keys(box_item(build(props)?)))
    }
}

/// The rows a fixed window builds past each edge of the view.
const FIXED_OVERSCAN: usize = 2;

impl<Key: Hash + 'static> MarkupVirtual<Key> for ChildrenSink {
    type Row = Self;

    fn windowed<T: VirtualItem>(
        &mut self,
        window: RowWindow,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        let row = move |_: usize, item: T| Self::row_item(|sink| row(sink, item));
        let list = match window {
            RowWindow::Fixed {
                viewport,
                row_height,
            } => VirtualList::new(
                LayoutStyle::new().flex_column(),
                viewport,
                row_height,
                FIXED_OVERSCAN,
                source,
                key,
                row,
            )?,
            RowWindow::Measured { rows, overscan } => VirtualList::measured(
                LayoutStyle::new().flex_column(),
                rows,
                overscan,
                source,
                key,
                row,
            )?,
        };
        MarkupNode::node(self, list);
        Ok(())
    }
}

impl MarkupVirtualBeside for ChildrenSink {}

impl MarkupVirtualPositional for ChildrenSink {
    type Row = Self;

    fn windowed_positional<T: VirtualItem>(
        &mut self,
        window: RowWindow,
        source: impl Fn() -> Vec<T> + 'static,
        row: impl Fn(&mut Self, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        let row = move |_: usize, item: ReadSignal<T>| Self::row_item(|sink| row(sink, item));
        let list = match window {
            RowWindow::Fixed {
                viewport,
                row_height,
            } => VirtualList::positional(
                LayoutStyle::new().flex_column(),
                viewport,
                row_height,
                FIXED_OVERSCAN,
                source,
                row,
            )?,
            RowWindow::Measured { rows, overscan } => VirtualList::measured_positional(
                LayoutStyle::new().flex_column(),
                rows,
                overscan,
                source,
                row,
            )?,
        };
        MarkupNode::node(self, list);
        Ok(())
    }
}

impl MarkupNode for ChildrenSink {
    fn node(&mut self, item: impl LayoutItem + 'static) {
        self.written.items += 1;
        self.push(box_item(item));
    }

    fn nodes(&mut self, items: Vec<Box<dyn LayoutItem>>) {
        self.written.placed = true;
        match &mut self.held {
            Held::Placed(held) => held.extend(items),
            Held::Cell(slots) => slots.extend(items.into_iter().map(ChildSlot::stat)),
        }
    }
}

impl<Key: Hash + 'static> MarkupEach<Key> for ChildrenSink {
    type Row = Self;

    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
        gap: f32,
    ) -> Result<(), LayoutError> {
        self.written.regions = true;
        let row = move |item: T| Self::row_item(|sink| row(sink, item));
        self.region(Region::Loop, fragment(source, key, row, gap))
    }
}

impl MarkupPositional for ChildrenSink {
    fn each_positional<T: Clone + 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        row: impl Fn(&mut Self, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        gap: f32,
    ) -> Result<(), LayoutError> {
        self.written.regions = true;
        let row = move |item: ReadSignal<T>| Self::row_item(|sink| row(sink, item));
        self.region(Region::Loop, fragment_positional(source, row, gap))
    }
}

impl MarkupFlow for ChildrenSink {
    type Branch = Self;

    fn branch<Key: Hash + Clone + 'static>(
        &mut self,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.rebuilding(Region::Branch, source, body)
    }

    fn repeat<Key: Hash + Clone + 'static>(
        &mut self,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.rebuilding(Region::Loop, source, body)
    }

    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.written.regions = true;
        let source = move || vec![source()];
        let arms = match self.held {
            Held::Placed(_) => fragment_branches(
                source,
                key,
                move |value: T| Self::placed_slots(|sink| arm(sink, value)),
                0.0,
            ),
            Held::Cell(_) => fragment_branches(
                source,
                key,
                move |value: T| Self::spliced(|sink| arm(sink, value)),
                0.0,
            ),
        };
        self.region(Region::Match, arms)
    }
}

#[cfg(test)]
#[path = "markup.test.rs"]
mod tests;

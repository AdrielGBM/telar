//! [`Markup`] and [`markup`]: a prop's content described by the calls its markup makes, one per thing it holds, and turned into a value by the prop's own type; and [`ChildrenSink`], what those calls build for a [`Children`] prop.

use std::hash::Hash;

use layout_core::{LayoutError, LayoutStyle};
use reactive_core::{ReadSignal, reads_state};

use crate::child_host::{ChildSlot, branch_cell, fragment, fragment_branches, fragment_positional};
use crate::children::Children;
use crate::container::Container;
use crate::layout_item::{LayoutItem, box_item};
use crate::reactive_list::ReactiveList;

/// A prop whose content is written as markup: a description made of the calls [`markup`] hands a sink, which this type turns into a value of its own.
///
/// A `.rsx` describes a prop's content knowing nothing of the prop's type — a component call is a call, a loop a loop — so the type is what decides what the description builds. [`Children`] builds each call into an item where the component places it; a type that only declares what it holds can keep the props of each call and build nothing.
///
/// Which calls a description may make is what the sink implements: [`MarkupCall`], [`MarkupNode`], [`MarkupEach`], [`MarkupPositional`] and [`MarkupFlow`]. A sink that leaves one out refuses that call at compile time, on the line of markup that made it.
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

/// A component call, `button label:"Save"`: its props, built where the markup stands, and `build`, which makes what they describe.
///
/// `build` is the component itself when the call says nothing more, and a closure applying the call's own keys — placement, accessibility, clipping — to what the component made when it does.
pub trait MarkupCall<P> {
    /// Holds a call to `build` with `props`.
    fn call<I: LayoutItem + 'static>(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<I, LayoutError> + 'static,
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

/// A loop over a reading, `for x in $items key x.id`: one row per item, kept while an item with its key is there.
///
/// `Key` is a parameter of the trait rather than of the method, so a sink can say which keys it takes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` holds no loop keyed by `{Key}`",
    label = "this loop's key",
    note = "a loop's `key` names its rows, so it is of the type the content holding the loop names what it holds by"
)]
pub trait MarkupEach<Key> {
    /// Holds the rows `row` describes, one per item `source` reads, rebuilding a row when its item's `key` is new. `gap` spaces the rows, `0.0` for none.
    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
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

/// A branch of the markup: what it holds depends on a value read when it is described.
pub trait MarkupFlow {
    /// An `if`, `match` or `for` written without `$`: `body` describes what it holds as it reads now, and again whenever the value `source` works out changes, or only once where `source` reads no state at all.
    fn follow<Key: Hash + Clone + 'static>(
        &mut self,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError>;

    /// A `match` over a reading, `match $mode`: `arm` describes what the value `source` reads holds, and again whenever that value's `key` changes.
    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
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
/// Where the items land decides what a reading region is. A component places its children wherever it chooses, so a region there is a box of its own that rebuilds inside itself. A loop's row and a reading `match`'s arm land in a box made for them, so a region there reconciles straight into that box, as a region written inside a `row` or `col` does.
pub struct ChildrenSink {
    held: Held,
    written: Written,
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
        recipe: &impl Fn(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        let mut sink = Self::new(Held::Placed(Vec::new()));
        recipe(&mut sink)?;
        match sink.held {
            Held::Placed(items) => Ok(items),
            Held::Cell(_) => unreachable!("a sink keeps where its items land"),
        }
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
    fn cell(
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

impl<P> MarkupCall<P> for ChildrenSink {
    fn call<I: LayoutItem + 'static>(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<I, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.written.items += 1;
        self.push(box_item(build(props)?));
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
    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
        gap: f32,
    ) -> Result<(), LayoutError> {
        self.written.regions = true;
        let row = move |item: T| Self::cell(|sink| row(sink, item));
        match &mut self.held {
            Held::Placed(items) => items.push(box_item(ReactiveList::new(source, key, row, gap)?)),
            Held::Cell(slots) => slots.push(fragment(source, key, row, gap)),
        }
        Ok(())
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
        let row = move |item: ReadSignal<T>| Self::cell(|sink| row(sink, item));
        match &mut self.held {
            Held::Placed(items) => {
                items.push(box_item(ReactiveList::positional(source, row, gap)?));
            }
            Held::Cell(slots) => slots.push(fragment_positional(source, row, gap)),
        }
        Ok(())
    }
}

impl MarkupFlow for ChildrenSink {
    fn follow<Key: Hash + Clone + 'static>(
        &mut self,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.written.regions = true;
        let reads = reads_state(&source).1;
        let source = move || vec![source()];
        let key = |value: &Key| value.clone();
        match &mut self.held {
            Held::Placed(items) => {
                let build = move || Self::placed(&body);
                if !reads {
                    items.extend(build()?);
                    return Ok(());
                }
                let branch = move |_| branch_cell(LayoutStyle::new().flex_column(), build()?);
                items.push(box_item(ReactiveList::new(source, key, branch, 0.0)?));
            }
            Held::Cell(slots) => {
                let build = move || Self::spliced(&body);
                if !reads {
                    slots.extend(build()?);
                    return Ok(());
                }
                slots.push(fragment_branches(source, key, move |_| build(), 0.0));
            }
        }
        Ok(())
    }

    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.written.regions = true;
        let source = move || vec![source()];
        match &mut self.held {
            Held::Placed(items) => {
                let arm = move |value: T| Self::cell(|sink| arm(sink, value));
                items.push(box_item(ReactiveList::new(source, key, arm, 0.0)?));
            }
            Held::Cell(slots) => {
                let arm = move |value: T| Self::spliced(|sink| arm(sink, value));
                slots.push(fragment_branches(source, key, arm, 0.0));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "markup.test.rs"]
mod tests;

//! What a [`table`](crate::table) holds, declared in its markup rather than built: its columns, [`table_column`], and its rows, [`table_row`], each holding [`cell`]s that name the column they stand in, and the rows it opens. The table lists them from their props, orders the rows by what their cells say, and builds what a cell draws only while its row is shown.

use std::any::Any;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

use telar::__markup::{Leased, Markup, MarkupCall, MarkupEach, MarkupFlow};
use telar::{
    Align, Children, Handler, IntoReactive, LayoutError, Memo, OwnerId, Props, Reactive,
    ReactiveSource, ReadSignal, RowItem, RowSource, memo, owner_in_force, signal, untrack,
    with_owner,
};

use crate::collections::table::aggregate::Aggregate;
use crate::collections::table::groups::{Gathered, Group, GroupPath};
use crate::collections::table::pipeline::{Lines, SortValue};
use crate::shared::collection::{Collection, Entry};
use crate::shared::declared_rows::{DeclaredRow, Unkeyed};
use crate::shared::declaring::{Block, Piece, Refused, Within, Written, last_listed};
use crate::shared::rows::{GridRow, RowKey};
use crate::shared::selection::Binds;

/// The narrowest a resize leaves a column unless its `narrowest` says otherwise, in logical px.
pub const MIN_COLUMN_WIDTH: f32 = 48.0;

/// How wide a column is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColumnWidth {
    /// This many logical px, whatever the table's width; columns that add up to more than the table scroll it sideways.
    Fixed(f32),
    /// A share of the width the fixed columns leave, against the other flexible columns' shares.
    Flex(f32),
}

/// What a cell holds, apart from how it says it: what its column sorts it by, what its row is grouped by and what an [`Aggregate`](crate::Aggregate) works out of.
///
/// Made from any number, from words, and from an `Option` of either, whose `None` is a cell with nothing in it. Numbers come before words, and what holds nothing comes last whichever way the rows are sorted, a number that is none, such as a division by zero, included.
#[derive(Clone, Debug)]
pub enum CellValue {
    /// Nothing.
    Empty,
    /// A figure, a size, a date written as a count.
    Number(f64),
    /// Words, put in the order a reader of the language in force expects ([`collation_key`](telar::i18n::collation_key)).
    Text(Arc<str>),
}

/// Two numbers that are none are equal, as zero is to minus zero.
impl PartialEq for CellValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, Self::Empty) => true,
            (Self::Number(a), Self::Number(b)) => a == b || (a.is_nan() && b.is_nan()),
            (Self::Text(a), Self::Text(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for CellValue {}

impl Hash for CellValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Empty => {}
            Self::Number(number) if number.is_nan() => f64::NAN.to_bits().hash(state),
            Self::Number(number) => (number + 0.0).to_bits().hash(state),
            Self::Text(text) => text.hash(state),
        }
    }
}

impl CellValue {
    /// The same, a blank text and a number that is none being nothing.
    pub(crate) fn settled(self) -> Self {
        match self {
            Self::Number(number) if number.is_nan() => Self::Empty,
            Self::Text(text) if text.trim().is_empty() => Self::Empty,
            held => held,
        }
    }

    /// What it holds as it is said where nothing says it otherwise: a number in as few digits as tell it from others twelve digits long, past what adding fractions up leaves behind.
    pub(crate) fn in_words(self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Number(number) => {
                let rounded: f64 = format!("{number:.11e}").parse().unwrap_or(number);
                format!("{rounded}")
            }
            Self::Text(text) => text.to_string(),
        }
    }

    /// What a cell saying `text` holds when it states nothing else: nothing where it is blank, else the number it reads as, else its words.
    pub(crate) fn of_text(text: &str) -> Self {
        let said = text.trim();
        match said.parse::<f64>() {
            _ if said.is_empty() => Self::Empty,
            Ok(number) if number.is_finite() => Self::Number(number),
            _ => Self::Text(text.into()),
        }
    }
}

macro_rules! values {
    ($($held:ty),* => $made:expr) => {$(
        impl From<$held> for CellValue {
            fn from(held: $held) -> Self {
                $made(held)
            }
        }

        impl From<Option<$held>> for CellValue {
            fn from(held: Option<$held>) -> Self {
                held.map_or(Self::Empty, Self::from)
            }
        }

        impl IntoReactive<CellValue> for $held {
            fn into_source(self) -> ReactiveSource<CellValue> {
                ReactiveSource::Constant(self.into())
            }
        }

        impl IntoReactive<CellValue> for Option<$held> {
            fn into_source(self) -> ReactiveSource<CellValue> {
                ReactiveSource::Constant(self.into())
            }
        }
    )*};
}

values!(f64 => CellValue::Number);
values!(f32, i8, i16, i32, i64, u8, u16, u32, u64, usize, isize => |number| CellValue::Number(number as f64));
values!(Arc<str> => CellValue::Text);
values!(String, &'static str => |text| CellValue::Text(Arc::from(text)));

/// Where a column's cells stand in the row of a table drawn as a list on a narrow surface: see [`TableColumnProps::narrow`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, telar::PreviewArg)]
pub enum NarrowPlace {
    /// What the row is: its first line, in strong text, after the mark that opens a row holding others, and on more lines where its column [wraps](TableColumnProps::wrap). One column of a list stands there.
    Main,
    /// On the line under it, quiet, after those of the columns before this one that stand there too.
    Details,
    /// At the row's end, in the middle of its height: the one value read down the list. One column at most stands there.
    End,
}

/// One column of a [`table`](crate::table): its header, its width, where its cells sit, and whether it sorts the rows and is resized.
///
/// `C` is what the caller names its columns by, an enum of them or anything that compares and hashes, so a cell, the sort and the widths name a column the compiler knows.
#[derive(Props)]
#[props(former(id = key))]
pub struct TableColumnProps<C: RowKey> {
    /// What the column is named by, unique among the table's columns: what each [`cell`] says it stands in, and what a [`TableSort`](crate::TableSort) and the [`ColumnWidths`](crate::ColumnWidths) name it by.
    pub key: C,
    /// The header's text, and what a reader hears each cell of the column with.
    #[props(into)]
    pub label: Reactive<String>,
    /// The share of the width the fixed columns leave that the column takes, against the other flexible columns' shares. `None` (the default) is a share of 1, unless the column is `fixed`.
    #[props(some, default, excludes(fixed))]
    pub flex: Option<f32>,
    /// The column this many logical px wide, whatever the table's width. `None` (the default) flexes.
    #[props(some, default)]
    pub fixed: Option<f32>,
    /// Where its cells' content sits across it.
    #[props(default)]
    pub align: Align,
    /// Whether a press or Enter on its header sorts the rows by it, and again the other way.
    #[props(default)]
    pub sortable: bool,
    /// Whether its header's inline-end edge holds a splitter that resizes it.
    #[props(default)]
    pub resizable: bool,
    /// Whether the person moves it among the others, by dragging its header or from its header's menu: see [`TableProps::order`](crate::TableProps::order). Off by default: it stays where it is, though others may be moved past it.
    #[props(default)]
    pub movable: bool,
    /// Whether the person pins it at either edge of the table, where it stays while the others scroll, from its header's menu: see [`TableProps::pinned`](crate::TableProps::pinned). Off by default: the application alone pins it.
    #[props(default)]
    pub pinnable: bool,
    /// Whether the person gathers the rows by what they hold in it, and stops, from its header's menu: see [`TableProps::groups`](crate::TableProps::groups). Off by default: the application alone groups by it. It stays shown while it is grouped by, its header there to stop from.
    #[props(default)]
    pub groupable: bool,
    /// Whether its cells name their rows: a reader going down another column hears each row called by what this one says, and the row itself is named by it. Of several columns that do, a row is named by all of them, in the order they stand.
    #[props(default)]
    pub heads_rows: bool,
    /// The narrowest a resize leaves it, in logical px.
    #[props(default = MIN_COLUMN_WIDTH)]
    pub narrowest: f32,
    /// What its cells come to together, shown in the row over each of the table's [`groups`](crate::TableProps::groups) and in that of its [`totals`](crate::TableProps::totals), and what the groups are sorted by where the rows are by this column. Not shown where the column is the first, whose cell there says what the row is. `None` (the default) shows nothing.
    #[props(some, default)]
    pub aggregate: Option<Aggregate>,
    /// How what its `aggregate` comes to is said, in place of the number or the words themselves: a size in MB, a price with its currency. What it reads is followed. Not asked where it comes to nothing, which is said as a blank.
    #[props(some, default)]
    pub aggregate_text: Option<Handler<fn(CellValue) -> String>>,
    /// Whether its cells may run onto more lines than one: their text wraps at the column's width instead of being cut off where the cell ends, and what a cell draws is given the height it asks for, the row growing to hold its tallest cell. A table with such a column measures each row as it is built; one without stands every row at [`TableTokens::row_height`](crate::TableTokens::row_height).
    #[props(default)]
    pub wrap: bool,
    /// Where its cells stand on a surface narrower than the theme's `breakpoint_narrow`, which draws the table as a list once any of its columns has a place there: see [`table`](crate::table#on-a-narrow-surface). `None` (the default) is not drawn there while others are, though a reader still hears its cell in every row.
    #[props(some, default)]
    pub narrow: Option<NarrowPlace>,
}

/// A column of a [`table`](crate::table), written in its markup: the table lists it from its props and draws its header and its cells, so it is never built where it is written, and it does not compile anywhere else. An `if` around it shows it only while its condition holds, the cells naming it with it.
pub fn table_column<C: RowKey>(_: TableColumnProps<C>) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

/// One row of a [`table`](crate::table): the key it is named by, its [`cell`]s, each in the column it names, and the rows it opens.
///
/// `C` names the table's columns and `R` its rows, those inside this one too.
#[derive(Props)]
pub struct TableRowProps<C: RowKey, R: RowKey, K: Clone + 'static = Unkeyed> {
    /// What the row is named by among the table's rows, those inside others too: what its selection, its open rows and `on_activate` name it by. [`Unkeyed`] (the default) leaves it to the `for … key` loop it is written in, whose key names it; a row written outside one, or under an `if` or a `match` inside one, states its own.
    #[props(default, retypes)]
    pub key: K,
    /// Whether the row opens before it holds any row, as one whose rows are fetched once it is [open](crate::TableProps::expanded) does. Off by default: a row opens while it holds others.
    #[props(into, default)]
    pub expandable: Reactive<bool>,
    /// What draws the row, from edge to edge and as tall as it asks to be, on a surface narrower than the theme's `breakpoint_narrow`, in place of its cells: a card. A table any of whose rows has one is drawn as a list there, and none of its columns then says where it stands ([`narrow`](TableColumnProps::narrow)). A reader still hears the row's cells, what is drawn standing in the first column's, and a control in it is worked as one a cell draws is. Nothing (the default) draws the cells.
    #[props(default)]
    pub narrow: Children,
    /// Its cells, one at most per column, in any order: a column none of them names is blank in this row, and a cell naming a column that is not shown is not drawn. After them, what it opens to show, a [`table_row_panel`] at most and rows, each a `table_row` written here or in a `for … key` loop, which are listed only while it is open.
    #[props(default)]
    pub children: RowContent<R, C>,
}

/// A row of a [`table`](crate::table), written in its markup or in another row's: the table lists it from its props and draws it while it is shown, so it is never built where it is written, and it does not compile anywhere else.
pub fn table_row<C: RowKey, R: RowKey, K: Clone + 'static>(
    _: TableRowProps<C, R, K>,
) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

/// What a [`table_row`] shows under it, across every column, while it is open: a longer text, a form, a chart.
#[derive(Props)]
pub struct TableRowPanelProps {
    /// What it holds, as tall as it asks to be, built only while the row is open and, in a grid, in view.
    #[props(default)]
    pub children: Children,
}

/// What a row of a [`table`](crate::table) opens to show under it, before the rows it holds: written in the row, one at most, and under an `if` for a row that has one only at times. A row with one opens as one holding rows does. In a grid it is a row of one cell, which the cursor walks to and a reader hears as inside the row: a control in it is pressed from there, and several, or one that keeps the keyboard, are entered with Enter or F2 and left with Escape. It is as wide as the view and stays there while the columns scroll sideways. The table draws it, so it is never built where it is written, and it does not compile anywhere else.
pub fn table_row_panel(_: TableRowPanelProps) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

/// One cell of a [`table_row`]: the column it stands in, what it says, what that column sorts it by, and what it draws.
#[derive(Props)]
#[props(former(sort = value))]
pub struct CellProps<C: RowKey> {
    /// The column it stands in, by its [`key`](TableColumnProps::key).
    pub column: C,
    /// What the cell says: what it draws unless it holds something else, what a reader hears it called, and what it holds unless `value` says otherwise.
    #[props(into)]
    pub text: Reactive<String>,
    /// What it holds, which its column sorts it by, in place of its `text`: the bytes of a size shown as "1.2 MB", the instant of a date shown as "Yesterday". `None` (the default) is the number `text` reads as, else its words, and nothing where it is blank.
    #[props(some, into, default)]
    pub value: Option<Reactive<CellValue>>,
    /// What the cell draws in place of its `text`: a tag, an icon beside a name, a button that acts on the row. Built only while its row is shown. Nothing (the default) draws the text.
    #[props(default)]
    pub children: Children,
}

/// A cell of a [`table_row`], written in its markup: the table draws it, so it is never built where it is written, and it does not compile anywhere else.
pub fn cell<C: RowKey>(_: CellProps<C>) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

type RowRecipe<K, C> = dyn Fn(&mut RowSink<K, C>) -> Result<(), LayoutError>;

/// What a [`table_row`] holds, declared in its markup: its cells, each naming its column by a `C`, and the rows it opens, keyed by a `K` as the table's others are.
pub struct RowContent<K: RowKey, C: RowKey>(Option<Rc<RowRecipe<K, C>>>);

impl<K: RowKey, C: RowKey> Default for RowContent<K, C> {
    /// No cells and no rows.
    fn default() -> Self {
        Self(None)
    }
}

impl<K: RowKey, C: RowKey> Clone for RowContent<K, C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: RowKey, C: RowKey> Markup for RowContent<K, C> {
    type Sink = RowSink<K, C>;

    fn from_recipe(
        recipe: impl Fn(&mut RowSink<K, C>) -> Result<(), LayoutError> + 'static,
    ) -> Self {
        Self(Some(Rc::new(recipe)))
    }
}

/// One cell as its markup declares it. Equal only to itself.
pub struct DeclaredCell<C: RowKey>(Rc<CellProps<C>>);

impl<C: RowKey> Clone for DeclaredCell<C> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<C: RowKey> PartialEq for DeclaredCell<C> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<C: RowKey> Deref for DeclaredCell<C> {
    type Target = CellProps<C>;

    fn deref(&self) -> &CellProps<C> {
        &self.0
    }
}

impl<C: RowKey> DeclaredCell<C> {
    /// A cell no markup declares, of a row the table shows of its own.
    pub(crate) fn made(props: CellProps<C>) -> Self {
        Self(Rc::new(props))
    }

    /// Which declaration it is, told apart from any other standing.
    pub(crate) fn id(&self) -> usize {
        Rc::as_ptr(&self.0) as usize
    }
}

/// What a row opens to show under it, as its markup declares it. Equal only to itself.
#[derive(Clone)]
pub struct DeclaredPanel(Rc<TableRowPanelProps>);

impl PartialEq for DeclaredPanel {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// One thing a row's markup declares.
pub enum RowEntry<K: 'static, C: RowKey> {
    Cell(DeclaredCell<C>),
    Panel(DeclaredPanel),
    Row(Rc<RowDecl<K, C>>),
    /// A loop with a `key`, whose items each write cells or rows.
    Loop(RowLoop<K, C>),
}

type RowPiece<K, C> = Piece<RowEntry<K, C>>;

/// What the items of a loop in a row write, as its first one tells.
#[derive(Clone, Copy, PartialEq)]
enum LoopHolds {
    /// Nothing, as there are no items.
    Nothing,
    Cells,
    /// Each a row, and perhaps more of them.
    Rows,
    /// Rows, where a branch writes them: only listing the items tells whether there are any.
    SomeRows,
    /// What only listing the items tells.
    Either,
}

impl LoopHolds {
    /// What an item that declares `pieces` writes, and so every other of its loop.
    fn of<K: RowKey, C: RowKey>(pieces: &[RowPiece<K, C>]) -> Self {
        let cell = |piece: &RowPiece<K, C>| matches!(piece, Piece::One(RowEntry::Cell(_)));
        let row = |piece: &RowPiece<K, C>| matches!(piece, Piece::One(RowEntry::Row(_)));
        let in_a_branch = |piece: &RowPiece<K, C>| match piece {
            Piece::Region { held, .. } => {
                let taken = held.taken();
                let holds = taken.pieces().map(Self::of);
                matches!(holds, Ok(Self::Rows | Self::SomeRows))
            }
            _ => false,
        };
        if !pieces.is_empty() && pieces.iter().all(cell) {
            Self::Cells
        } else if pieces.iter().any(cell) {
            Self::Either
        } else if pieces.iter().any(row) {
            Self::Rows
        } else if pieces.iter().any(in_a_branch) {
            Self::SomeRows
        } else {
            Self::Either
        }
    }
}

/// What is made under the owner it was declared under the first time it is asked for, and kept: a [`memo`] works its value out as it is made and again as what it reads changes, asked for or not.
struct Lazy<T> {
    made: OnceCell<T>,
    make: Box<dyn Fn() -> T>,
    owner: Option<OwnerId>,
}

impl<T> Lazy<T> {
    fn new(make: impl Fn() -> T + 'static) -> Self {
        Self {
            made: OnceCell::new(),
            make: Box::new(make),
            owner: owner_in_force(),
        }
    }

    fn get(&self) -> &T {
        self.made
            .get_or_init(|| with_owner(self.owner, || (self.make)()))
    }
}

/// A loop in a row, its items declared only once they are listed: what they write is known from the first alone, so a row that is shut knows whether it opens without declaring the rows inside it.
pub struct RowLoop<K: 'static, C: RowKey> {
    items: Lazy<Box<RowPiece<K, C>>>,
    holds: Memo<LoopHolds>,
}

impl<K: RowKey, C: RowKey> RowLoop<K, C> {
    fn new<T: RowItem, Key: Hash + 'static>(
        source: impl RowSource<T>,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut LoopRows<K, C, Key, RowEntry<K, C>>, ReadSignal<T>) -> Result<(), LayoutError>
        + 'static,
    ) -> Self {
        let (source, key) = (Rc::new(source), Rc::new(key));
        let declare = Rc::new(move |item, key| LoopRows::declared(key, |rows| row(rows, item)));
        let holds = {
            let (source, key, declare) = (Rc::clone(&source), Rc::clone(&key), Rc::clone(&declare));
            let known = Cell::new(None);
            memo(move || {
                let Some(first) = source.lend(|items| items.first().cloned()) else {
                    return LoopHolds::Nothing;
                };
                known.get().unwrap_or_else(|| {
                    let named = key(&first);
                    let probe = Leased::new(|| declare(signal(first).read_only(), named));
                    let holds = match &*probe {
                        Ok(pieces) => LoopHolds::of(pieces),
                        Err(_) => LoopHolds::Either,
                    };
                    known.set(Some(holds));
                    holds
                })
            })
        };
        let items = Lazy::new(move || {
            let (source, key, declare) = (Rc::clone(&source), Rc::clone(&key), Rc::clone(&declare));
            Box::new(Piece::each(
                move || source.lend(|items| Rc::unwrap_or_clone(items.kept())),
                move |item| key(item),
                move |item, key| declare(item, key),
            ))
        });
        Self { items, holds }
    }

    fn items(&self) -> &[RowPiece<K, C>] {
        std::slice::from_ref(self.items.get())
    }
}

/// What a row's content is declared into: what its markup writes, and what its loops and its branches do.
pub struct RowSink<K: 'static, C: RowKey>(Vec<RowPiece<K, C>>);

impl<K: RowKey, C: RowKey> RowSink<K, C> {
    fn declared(
        body: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Vec<RowPiece<K, C>>, LayoutError> {
        let mut sink = Self(Vec::new());
        body(&mut sink)?;
        Ok(sink.0)
    }
}

/// What a row's markup may write outside a loop: a [`cell`], a [`table_row_panel`], or a [`table_row`] that states its key.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no cell, and no row keyed by `{K}`, of a table's row",
    label = "not part of a row here",
    note = "a `table_row` holds `cell`s that name their column, and the `table_row_panel` and the `table_row`s it opens; one of those written outside a `for … key` loop states its own `key:`, of the type its table's other rows are keyed by"
)]
pub trait RowPart<K: RowKey, C: RowKey> {
    /// Declares this part into `sink`.
    #[doc(hidden)]
    fn declare(self, sink: &mut RowSink<K, C>) -> Result<(), LayoutError>;
}

impl<K: RowKey, C: RowKey> RowPart<K, C> for CellProps<C> {
    fn declare(self, sink: &mut RowSink<K, C>) -> Result<(), LayoutError> {
        sink.0.push(one_cell(self));
        Ok(())
    }
}

impl<K: RowKey, C: RowKey> RowPart<K, C> for TableRowProps<C, K, K> {
    fn declare(self, sink: &mut RowSink<K, C>) -> Result<(), LayoutError> {
        sink.0
            .push(row(self.key, self.expandable, self.narrow, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey, C: RowKey> RowPart<K, C> for TableRowPanelProps {
    fn declare(self, sink: &mut RowSink<K, C>) -> Result<(), LayoutError> {
        let panel = RowEntry::Panel(DeclaredPanel(Rc::new(self)));
        sink.0.push(Piece::One(panel));
        Ok(())
    }
}

fn one_cell<K, C: RowKey>(cell: CellProps<C>) -> RowPiece<K, C> {
    Piece::One(RowEntry::Cell(DeclaredCell(Rc::new(cell))))
}

impl<K: RowKey, C: RowKey, P: RowPart<K, C>> MarkupCall<P, DeclaredRow> for RowSink<K, C> {
    fn call(
        &mut self,
        props: P,
        _: impl Fn(P) -> Result<DeclaredRow, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        props.declare(self)
    }
}

impl<K: RowKey, C: RowKey, Key: Hash + Clone + 'static> MarkupEach<Key> for RowSink<K, C> {
    type Row = LoopRows<K, C, Key, RowEntry<K, C>>;

    /// Declares the cells or the rows `row` writes for each item `source` reads, the first of an item's rows that states no key named by the item's `key`. They are listed, not laid out, so `gap` has nothing to space.
    fn each<T: RowItem>(
        &mut self,
        source: impl RowSource<T>,
        key: impl Fn(&T) -> Key + 'static,
        row: impl Fn(&mut Self::Row, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        _gap: f32,
    ) -> Result<(), LayoutError> {
        let written = RowLoop::new(source, key, row);
        self.0.push(Piece::One(RowEntry::Loop(written)));
        Ok(())
    }
}

impl<K: RowKey, C: RowKey> MarkupFlow for RowSink<K, C> {
    type Branch = Self;

    /// Declares the cells and the rows of the branch taken.
    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut Self, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.push(Piece::region(
            |_| true,
            source,
            move |value| Self::declared(|sink| body(sink, value)),
        ));
        Ok(())
    }

    /// Declares what `body` writes for every item as it reads now.
    fn repeat<Run: Hash + 'static>(
        &mut self,
        source: impl Fn() -> Run + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.branch(move || (source(), ()), move |sink, _| body(sink))
    }
}

/// The cells of a row as they are now.
struct CellsNow<K: 'static, C: RowKey> {
    cells: Vec<DeclaredCell<C>>,
    /// The first of its columns that two of the cells name.
    named_twice: Option<C>,
    /// Why the markup of the cells is refused now, while these are what it declared before.
    refused: Option<Refused>,
    /// The loops and branches the cells are declared in, which stay for as long as the cells are shown.
    _within: Vec<Within<RowEntry<K, C>>>,
}

/// Equal while the same declarations make both.
impl<K, C: RowKey> PartialEq for CellsNow<K, C> {
    fn eq(&self, other: &Self) -> bool {
        self.refused == other.refused && self.cells == other.cells
    }
}

impl<K: RowKey, C: RowKey> CellsNow<K, C> {
    fn of(pieces: &[RowPiece<K, C>]) -> Result<Self, Refused> {
        let mut now = Self {
            cells: Vec::with_capacity(pieces.len()),
            named_twice: None,
            refused: None,
            _within: Vec::new(),
        };
        now.list(pieces, &Within::nothing())?;
        let twice = now.cells.iter().enumerate().find(|(at, cell)| {
            let named = |before: &DeclaredCell<C>| before.column == cell.column;
            now.cells[..*at].iter().any(named)
        });
        now.named_twice = twice.map(|(_, cell)| cell.column.clone());
        Ok(now)
    }

    fn list(
        &mut self,
        pieces: &[RowPiece<K, C>],
        within: &Within<RowEntry<K, C>>,
    ) -> Result<(), Refused> {
        for piece in pieces {
            match piece {
                Piece::One(RowEntry::Cell(cell)) => self.cells.push(cell.clone()),
                Piece::One(RowEntry::Row(_) | RowEntry::Panel(_)) => {}
                Piece::One(RowEntry::Loop(written)) => match written.holds.get() {
                    LoopHolds::Nothing | LoopHolds::Rows | LoopHolds::SomeRows => {}
                    LoopHolds::Cells | LoopHolds::Either => self.list(written.items(), within)?,
                },
                Piece::Loop(items) => {
                    for item in &items.get() {
                        self.block(item, within)?;
                    }
                }
                Piece::Region { held, .. } => self.block(&held.taken(), within)?,
            }
        }
        Ok(())
    }

    fn block(
        &mut self,
        block: &Leased<Block<RowEntry<K, C>>>,
        within: &Within<RowEntry<K, C>>,
    ) -> Result<(), Refused> {
        let within = within.inside(block);
        self.list(block.pieces()?, &within)?;
        self._within.push(within);
        Ok(())
    }
}

/// The cells a row declares.
enum RowCells<K: 'static, C: RowKey> {
    Fixed(CellsNow<K, C>),
    /// Those of a row with a loop or a branch around some of them.
    Following(Memo<Rc<CellsNow<K, C>>>),
}

impl<K: RowKey, C: RowKey> RowCells<K, C> {
    fn of(pieces: &Rc<[RowPiece<K, C>]>) -> Result<Self, LayoutError> {
        let first = CellsNow::of(pieces)?;
        let fixed = |piece: &RowPiece<K, C>| {
            matches!(
                piece,
                Piece::One(RowEntry::Cell(_) | RowEntry::Panel(_) | RowEntry::Row(_))
            )
        };
        if pieces.iter().all(fixed) {
            return Ok(Self::Fixed(first));
        }
        let pieces = Rc::clone(pieces);
        let last = RefCell::new(Rc::new(first));
        Ok(Self::Following(memo(move || {
            let now = CellsNow::of(&pieces).unwrap_or_else(|refused| {
                let last = last.borrow();
                CellsNow {
                    cells: last.cells.clone(),
                    named_twice: last.named_twice.clone(),
                    refused: Some(refused),
                    _within: last._within.clone(),
                }
            });
            let now = Rc::new(now);
            last.replace(Rc::clone(&now));
            now
        })))
    }

    /// The cell in `column` now, `None` where there is none.
    fn cell(&self, column: &C) -> Option<DeclaredCell<C>> {
        self.with(|now| {
            let cell = now.cells.iter().find(|cell| cell.column == *column);
            cell.cloned()
        })
    }

    /// What the cell in `column` holds now, nothing where there is none.
    fn value(&self, column: &C) -> CellValue {
        match self.cell(column) {
            Some(cell) => match &cell.value {
                Some(value) => value.get(),
                None => CellValue::of_text(&cell.text.get()),
            },
            None => CellValue::Empty,
        }
    }

    /// What `read` makes of the cells, followed where they can change.
    fn with<R>(&self, read: impl FnOnce(&CellsNow<K, C>) -> R) -> R {
        match self {
            Self::Fixed(now) => read(now),
            Self::Following(now) => now.with(|now| read(now)),
        }
    }
}

/// The rows a row's markup declares inside it, or why they are refused.
type RowsListed<K, C> = Result<Vec<Rc<TableLine<K, C>>>, Refused>;

/// The rows a row's markup declares inside it, listed from the first time it is open.
struct RowsInside<K: 'static, C: RowKey> {
    /// Whether there are any, known without listing them where their loop says what it holds.
    any: Memo<bool>,
    listed: Lazy<Memo<RowsListed<K, C>>>,
}

impl<K: RowKey, C: RowKey> RowsInside<K, C> {
    /// Those `pieces` declare, `None` where nothing in them ever declares one.
    fn of(pieces: &Rc<[RowPiece<K, C>]>) -> Option<Self> {
        let holds_none = |piece: &RowPiece<K, C>| {
            matches!(piece, Piece::One(RowEntry::Cell(_) | RowEntry::Panel(_)))
        };
        if pieces.iter().all(holds_none) {
            return None;
        }
        let (any, listed) = (Rc::clone(pieces), Rc::clone(pieces));
        Some(Self {
            any: memo(move || Self::any_of(&any)),
            listed: Lazy::new(move || {
                let listed = Rc::clone(&listed);
                memo(move || {
                    let mut rows = Vec::new();
                    Self::list(&listed, &Within::nothing(), &mut rows)?;
                    Ok(rows)
                })
            }),
        })
    }

    fn any_of(pieces: &[RowPiece<K, C>]) -> bool {
        // One refused is listed as the row opens, which says why.
        let of_block =
            |block: &Leased<Block<RowEntry<K, C>>>| block.pieces().is_ok_and(Self::any_of);
        pieces.iter().any(|piece| match piece {
            Piece::One(RowEntry::Cell(_) | RowEntry::Panel(_)) => false,
            Piece::One(RowEntry::Row(_)) => true,
            Piece::One(RowEntry::Loop(written)) => match written.holds.get() {
                LoopHolds::Nothing | LoopHolds::Cells => false,
                LoopHolds::Rows => true,
                LoopHolds::SomeRows | LoopHolds::Either => Self::any_of(written.items()),
            },
            Piece::Loop(items) => items.with(|items| items.iter().any(of_block)),
            Piece::Region { held, .. } => of_block(&held.taken()),
        })
    }

    fn list(
        pieces: &[RowPiece<K, C>],
        within: &Within<RowEntry<K, C>>,
        rows: &mut Vec<Rc<TableLine<K, C>>>,
    ) -> Result<(), Refused> {
        for piece in pieces {
            match piece {
                Piece::One(RowEntry::Cell(_) | RowEntry::Panel(_)) => {}
                Piece::One(RowEntry::Row(row)) => {
                    rows.push(Rc::new(TableLine::new(row, within.held())));
                }
                Piece::One(RowEntry::Loop(written)) => match written.holds.get() {
                    LoopHolds::Nothing | LoopHolds::Cells => {}
                    LoopHolds::Rows | LoopHolds::SomeRows | LoopHolds::Either => {
                        Self::list(written.items(), within, rows)?;
                    }
                },
                Piece::Loop(items) => {
                    for item in &items.get() {
                        Self::list(item.pieces()?, &within.inside(item), rows)?;
                    }
                }
                Piece::Region { held, .. } => {
                    let taken = held.taken();
                    Self::list(taken.pieces()?, &within.inside(&taken), rows)?;
                }
            }
        }
        Ok(())
    }
}

/// What a row opens to show under it now, as it is listed.
#[derive(Clone)]
struct ListedPanel {
    panel: DeclaredPanel,
    /// The branch it is declared in, which stays for as long as it is shown.
    within: Option<Rc<dyn Any>>,
}

/// Equal where one declaration made both.
impl PartialEq for ListedPanel {
    fn eq(&self, other: &Self) -> bool {
        self.panel == other.panel
    }
}

/// What a row's markup declares it shows under it now, or why it is refused.
type PanelNow = Result<Option<ListedPanel>, Refused>;

/// What `pieces` declare under their row, `None` where nothing in them ever does.
fn panel_of<K: RowKey, C: RowKey>(pieces: &Rc<[RowPiece<K, C>]>) -> Option<Memo<PanelNow>> {
    fn list<K: RowKey, C: RowKey>(
        pieces: &[RowPiece<K, C>],
        within: &Within<RowEntry<K, C>>,
        found: &mut Vec<ListedPanel>,
    ) -> Result<(), Refused> {
        for piece in pieces {
            match piece {
                Piece::One(RowEntry::Panel(panel)) => found.push(ListedPanel {
                    panel: panel.clone(),
                    within: within.held(),
                }),
                Piece::Region { held, .. } => {
                    let taken = held.taken();
                    list(taken.pieces()?, &within.inside(&taken), found)?;
                }
                Piece::One(_) | Piece::Loop(_) => {}
            }
        }
        Ok(())
    }
    let may_hold = |piece: &RowPiece<K, C>| {
        matches!(piece, Piece::One(RowEntry::Panel(_)) | Piece::Region { .. })
    };
    pieces.iter().any(may_hold).then(|| {
        let pieces = Rc::clone(pieces);
        memo(move || {
            let mut found = Vec::new();
            list(&pieces, &Within::nothing(), &mut found)?;
            match found.len() {
                0 | 1 => Ok(found.pop()),
                _ => refused(String::from(
                    "a `table_row` holds two `table_row_panel`s: write what it opens to show in one",
                )),
            }
        })
    })
}

/// What a [`table`](crate::table) holds, its rows keyed by `K` and its columns by `C`: the columns and the rows as their markup declares them, run once and followed from then on, each row kept while its key is there, and never built by being declared.
///
/// Written in a `.rsx`, a table's content is its columns and its rows; in Rust, it is [`markup`](telar::__markup::markup) handed each one's props and component:
///
/// ```
/// use telar::Reactive;
/// use telar::__markup::{MarkupCall, MarkupEach, markup};
/// use telar_components::{
///     CellProps, TableColumnProps, TableContent, TableRowProps, cell, table_column, table_row,
/// };
///
/// let fruit: TableContent<&str, &str> = markup(|table| {
///     MarkupCall::call(table, TableColumnProps::props().key("name").label("Name").build(), table_column)?;
///     MarkupEach::each(
///         table,
///         || vec!["pear", "fig"],
///         |name| *name,
///         |rows, name| {
///             let cells = markup(move |cells| {
///                 let said = Reactive::of(move || name.get().to_string());
///                 MarkupCall::call(cells, CellProps::props().column("name").text(said).build(), cell)
///             });
///             MarkupCall::call(rows, TableRowProps::props().children(cells).build(), table_row)
///         },
///         0.0,
///     )
/// });
/// ```
///
/// A row written outside a loop states its own key, since nothing else would name it:
///
/// ```compile_fail
/// use telar::__markup::{MarkupCall, markup};
/// use telar_components::{TableContent, TableRowProps, table_row};
///
/// let rows: TableContent<u32, &str> = markup(|table| {
///     MarkupCall::call(table, TableRowProps::props().build(), table_row)
/// });
/// ```
///
/// and a built-in tag, which builds where it stands, is no part of a table:
///
/// ```compile_fail
/// use telar::{Container, LayoutStyle};
/// use telar::__markup::{MarkupNode, markup};
/// use telar_components::TableContent;
///
/// let rows: TableContent<u32, &str> = markup(|table| {
///     MarkupNode::node(table, Container::new(LayoutStyle::new(), Vec::new())?);
///     Ok(())
/// });
/// ```
pub struct TableContent<K: 'static, C: RowKey>(Option<Rc<Written<Declaration<K, C>>>>);

/// One thing a table's markup declares.
pub enum Declaration<K: 'static, C: RowKey> {
    Column(Rc<ColumnDecl<C>>),
    Row(Rc<RowDecl<K, C>>),
}

type TablePiece<K, C> = Piece<Declaration<K, C>>;

impl<K: 'static, C: RowKey> Default for TableContent<K, C> {
    /// No columns and no rows.
    fn default() -> Self {
        Self(None)
    }
}

impl<K: 'static, C: RowKey> Clone for TableContent<K, C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: RowKey, C: RowKey> Markup for TableContent<K, C> {
    type Sink = TableSink<K, C>;

    /// Content that runs `recipe` the first time its table lists it, and again as what `recipe` itself reads changes.
    fn from_recipe(
        recipe: impl Fn(&mut TableSink<K, C>) -> Result<(), LayoutError> + 'static,
    ) -> Self {
        Self(Some(Written::new(move || {
            let mut sink = TableSink(Vec::new());
            recipe(&mut sink)?;
            Ok(sink.0)
        })))
    }
}

/// One column as its declaration says it.
pub struct ColumnDecl<C: RowKey> {
    pub(crate) key: C,
    pub(crate) label: Reactive<String>,
    pub(crate) width: ColumnWidth,
    pub(crate) align: Align,
    pub(crate) sortable: bool,
    pub(crate) resizable: bool,
    pub(crate) movable: bool,
    pub(crate) pinnable: bool,
    pub(crate) groupable: bool,
    pub(crate) min_width: f32,
    pub(crate) wrap: bool,
    pub(crate) heads_rows: bool,
    pub(crate) aggregate: Option<Aggregate>,
    pub(crate) aggregate_text: Option<Handler<fn(CellValue) -> String>>,
    pub(crate) narrow: Option<NarrowPlace>,
}

/// One column as it is listed. Equal where one declaration made both.
pub(crate) struct ListedColumn<K: 'static, C: RowKey> {
    pub(crate) declared: Rc<ColumnDecl<C>>,
    /// The branch it is declared in, which stays for as long as the column is shown.
    _within: Within<Declaration<K, C>>,
}

impl<K, C: RowKey> PartialEq for ListedColumn<K, C> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.declared, &other.declared)
    }
}

impl<K, C: RowKey> Deref for ListedColumn<K, C> {
    type Target = ColumnDecl<C>;

    fn deref(&self) -> &ColumnDecl<C> {
        &self.declared
    }
}

/// One row as its markup declares it: its key, its cells and the rows it opens.
pub struct RowDecl<K: 'static, C: RowKey> {
    id: K,
    cells: Rc<RowCells<K, C>>,
    expandable: Reactive<bool>,
    /// What draws the row in a table drawn as a list.
    narrow: Option<Children>,
    inside: Option<RowsInside<K, C>>,
    panel: Option<Memo<PanelNow>>,
    /// What its cells hold, by their column: kept as what they sort it by is.
    held: RefCell<HashMap<C, Memo<CellValue>>>,
    /// What its cells sort it by, by their column: each worked out the first time the rows are sorted by that column, and again only as the cell changes.
    values: RefCell<HashMap<C, Memo<Rc<SortValue>>>>,
    /// What the row is declared under, which its values go with.
    owner: Option<OwnerId>,
}

/// Where a row of a table whose rows open stands among the rows beside it.
#[derive(Clone)]
pub(crate) struct Nesting<K: 'static, C: RowKey> {
    /// How many rows deep it is, one for a row inside none.
    pub(crate) level: NonZeroU32,
    /// The row it is inside.
    pub(crate) parent: Option<Rc<TableLine<K, C>>>,
    /// Which of the rows beside it it is, counted from zero.
    pub(crate) at: usize,
    /// How many there are beside it, itself among them.
    pub(crate) among: usize,
}

/// What a line of a table is named by: one of its rows by the caller's key, or what the table shows among them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LineKey<K, C> {
    Row(K),
    /// What the row opens to show under it.
    Panel(K),
    /// The row over a group of them.
    Group(GroupPath<C>),
    /// The last row, which says what all of them come to.
    Totals,
}

impl<K, C> LineKey<K, C> {
    /// The caller's key, for one of its rows.
    pub(crate) fn row(&self) -> Option<&K> {
        match self {
            Self::Row(key) => Some(key),
            Self::Panel(_) | Self::Group(_) | Self::Totals => None,
        }
    }
}

impl<K: RowKey, C: RowKey> Binds<K> for LineKey<K, C> {
    fn bound(&self) -> Option<&K> {
        self.row()
    }
}

impl<K: RowKey, C: RowKey> GridRow for LineKey<K, C> {
    fn is_one_cell(&self) -> bool {
        matches!(self, Self::Panel(_))
    }
}

/// What a line of a table shows.
enum Holds<K: 'static, C: RowKey> {
    Row(Rc<RowDecl<K, C>>),
    /// What an open row shows under it.
    Panel(DeclaredPanel),
    Group(Rc<Group<K, C>>),
    /// Every row, what they come to being shown.
    Totals(Gathered<K, C>),
}

impl<K, C: RowKey> Clone for Holds<K, C> {
    fn clone(&self) -> Self {
        match self {
            Self::Row(declared) => Self::Row(Rc::clone(declared)),
            Self::Panel(panel) => Self::Panel(panel.clone()),
            Self::Group(group) => Self::Group(Rc::clone(group)),
            Self::Totals(rows) => Self::Totals(rows.clone()),
        }
    }
}

/// Equal where one declaration made both: what it says is read where it is shown, never compared.
impl<K, C: RowKey> PartialEq for Holds<K, C> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Row(row), Self::Row(other)) => Rc::ptr_eq(row, other),
            (Self::Panel(panel), Self::Panel(other)) => panel == other,
            (Self::Group(group), Self::Group(other)) => Rc::ptr_eq(group, other),
            (Self::Totals(rows), Self::Totals(other)) => rows == other,
            _ => false,
        }
    }
}

/// One line as it is listed, a row or what the table shows among them: what a row's cells say is read from its declaration when it is asked for, so an edit of one is heard by whoever drew it and by nothing else.
pub(crate) struct TableLine<K: 'static, C: RowKey> {
    pub(crate) id: LineKey<K, C>,
    holds: Holds<K, C>,
    /// Where it stands among the lines inside others, `None` in a table none of whose rows open.
    pub(crate) nesting: Option<Nesting<K, C>>,
    /// The item of a loop or the branch it is declared in, which stays for as long as the line is shown.
    _within: Option<Rc<dyn Any>>,
}

impl<K: RowKey, C: RowKey> TableLine<K, C> {
    fn new(declared: &Rc<RowDecl<K, C>>, within: Option<Rc<dyn Any>>) -> Self {
        Self {
            id: LineKey::Row(declared.id.clone()),
            holds: Holds::Row(Rc::clone(declared)),
            nesting: None,
            _within: within,
        }
    }

    /// The row over `group`.
    pub(crate) fn over(group: &Rc<Group<K, C>>) -> Self {
        Self {
            id: LineKey::Group(group.path.clone()),
            holds: Holds::Group(Rc::clone(group)),
            nesting: None,
            _within: None,
        }
    }

    /// The last row of a table, over `rows`, every one it lists.
    pub(crate) fn totals(rows: Gathered<K, C>) -> Self {
        Self {
            id: LineKey::Totals,
            holds: Holds::Totals(rows),
            nesting: None,
            _within: None,
        }
    }

    /// The same line, standing where `nesting` says.
    pub(crate) fn nested(&self, nesting: Nesting<K, C>) -> Self {
        Self {
            id: self.id.clone(),
            holds: self.holds.clone(),
            nesting: Some(nesting),
            _within: self._within.clone(),
        }
    }

    /// What declares it, for a row.
    fn declared(&self) -> Option<&Rc<RowDecl<K, C>>> {
        match &self.holds {
            Holds::Row(declared) => Some(declared),
            Holds::Panel(_) | Holds::Group(_) | Holds::Totals(_) => None,
        }
    }

    /// The group it stands over, for the row over one.
    pub(crate) fn group(&self) -> Option<&Rc<Group<K, C>>> {
        match &self.holds {
            Holds::Group(group) => Some(group),
            Holds::Row(_) | Holds::Panel(_) | Holds::Totals(_) => None,
        }
    }

    /// The rows it sums up, for one the table shows of its own over some of them.
    pub(crate) fn summed(&self) -> Option<&Gathered<K, C>> {
        match &self.holds {
            Holds::Group(group) => Some(&group.rows),
            Holds::Totals(rows) => Some(rows),
            Holds::Row(_) | Holds::Panel(_) => None,
        }
    }

    /// The caller's key, for a row.
    pub(crate) fn row_key(&self) -> Option<&K> {
        self.id.row()
    }

    /// Whether it opens now: a row that holds rows or something to show under it, or says it will, and the one over a group.
    pub(crate) fn opens(&self) -> bool {
        self.group().is_some()
            || self.declared().is_some_and(|declared| {
                let inside = declared.inside.as_ref();
                declared.expandable.get()
                    || inside.is_some_and(|inside| inside.any.get())
                    || self.has_panel()
            })
    }

    /// What draws it in a table drawn as a list, for a row that draws itself there.
    pub(crate) fn drawn_narrow(&self) -> Option<&Children> {
        self.declared()?.narrow.as_ref()
    }

    /// Whether it is a row that holds something to show under it, open or not.
    pub(crate) fn has_panel(&self) -> bool {
        let shows = |now: &PanelNow| matches!(now, Ok(Some(_)));
        let panel = self.declared().and_then(|declared| declared.panel);
        panel.is_some_and(|panel| panel.with(shows))
    }

    /// The line under the row that shows what it holds to be shown there, `None` where it holds nothing.
    pub(crate) fn panel_line(&self) -> Result<Option<Self>, Refused> {
        let Some(declared) = self.declared() else {
            return Ok(None);
        };
        let now = declared.panel.map_or(Ok(None), |panel| panel.get())?;
        Ok(now.map(|shown| Self {
            id: LineKey::Panel(declared.id.clone()),
            holds: Holds::Panel(shown.panel),
            nesting: None,
            _within: shown.within.or_else(|| self._within.clone()),
        }))
    }

    /// What the line under a row shows, `None` for any other.
    pub(crate) fn shown_under(&self) -> Option<&Children> {
        match &self.holds {
            Holds::Panel(panel) => Some(&panel.0.children),
            Holds::Row(_) | Holds::Group(_) | Holds::Totals(_) => None,
        }
    }

    /// The rows inside it, as its markup lists them now.
    pub(crate) fn rows_inside(&self) -> Result<Lines<K, C>, Refused> {
        let inside = self
            .declared()
            .and_then(|declared| declared.inside.as_ref());
        let rows = inside.map_or(Ok(Vec::new()), |inside| inside.listed.get().get());
        rows.map(Collection::new)
    }

    /// The line it is inside, `None` at the top.
    pub(crate) fn parent_row(&self) -> Option<&Rc<Self>> {
        self.nesting.as_ref()?.parent.as_ref()
    }

    /// What the line is built under: its id, and its declaration, so one another part of the markup now declares is built again from what that says. The row over a group stays as its rows come and go.
    pub(crate) fn built_under(&self) -> (LineKey<K, C>, usize) {
        let declared = match &self.holds {
            Holds::Row(declared) => Rc::as_ptr(declared) as usize,
            Holds::Panel(panel) => Rc::as_ptr(&panel.0) as usize,
            Holds::Group(_) | Holds::Totals(_) => 0,
        };
        (self.id.clone(), declared)
    }

    /// The cell in `column`, `None` where the line has none there, followed only in a row whose cells come and go.
    pub(crate) fn shown_in(self: &Rc<Self>, column: &C) -> Reactive<Option<DeclaredCell<C>>> {
        let cells = self.declared().map(|declared| &*declared.cells);
        match cells {
            Some(RowCells::Following(_)) => {
                let (row, column) = (Rc::clone(self), column.clone());
                let shown = memo(move || row.cell(&column));
                Reactive::of(move || shown.get())
            }
            Some(RowCells::Fixed(_)) | None => Reactive::constant(self.cell(column)),
        }
    }

    /// The cell in `column` now, `None` where the line has none there.
    pub(crate) fn cell(&self, column: &C) -> Option<DeclaredCell<C>> {
        self.declared()?.cells.cell(column)
    }

    /// The text of the first cell written in the row, which names the row to whoever wrote it.
    pub(crate) fn first_text(&self) -> String {
        let first = self
            .declared()
            .and_then(|declared| declared.cells.with(|now| now.cells.first().cloned()));
        first.map_or_else(String::new, |cell| cell.text.get())
    }

    /// What the cells in `columns` say now, one after another, `None` where none of them says anything.
    pub(crate) fn said_in(&self, columns: &[C]) -> Option<String> {
        let cells = columns.iter().filter_map(|column| self.cell(column));
        let said = cells.map(|cell| cell.text.get());
        let said = Vec::from_iter(said.filter(|said| !said.is_empty()));
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// What the cell in `column` holds now, nothing where it holds nothing that says anything.
    pub(crate) fn held_in(&self, column: &C) -> CellValue {
        let Some(declared) = self.declared() else {
            return CellValue::Empty;
        };
        let value = kept(&declared.held, declared, column, CellValue::settled);
        value.get()
    }

    /// What the cell in `column` sorts the row by now.
    pub(crate) fn sort_value(&self, column: &C) -> Rc<SortValue> {
        let Some(declared) = self.declared() else {
            return Rc::new(SortValue::Empty);
        };
        let value = kept(&declared.values, declared, column, |value| {
            Rc::new(value.into())
        });
        value.get()
    }
}

/// What `make` makes of what the cell of `row` in `column` holds, kept in `within` from the first time it is asked for.
fn kept<K: RowKey, C: RowKey, T: Clone + PartialEq + 'static>(
    within: &RefCell<HashMap<C, Memo<T>>>,
    row: &RowDecl<K, C>,
    column: &C,
    make: impl Fn(CellValue) -> T + 'static,
) -> Memo<T> {
    if let Some(value) = within.borrow().get(column) {
        return *value;
    }
    let (cells, named) = (Rc::clone(&row.cells), column.clone());
    let value = with_owner(row.owner, || memo(move || make(cells.value(&named))));
    within.borrow_mut().insert(column.clone(), value);
    value
}

/// Equal where one declaration made both.
impl<K, C: RowKey> PartialEq for TableLine<K, C> {
    fn eq(&self, other: &Self) -> bool {
        self.holds == other.holds
    }
}

impl<K: RowKey, C: RowKey> Entry for TableLine<K, C> {
    type Key = LineKey<K, C>;
    type Bound = K;

    fn key(&self) -> &LineKey<K, C> {
        &self.id
    }

    fn text(&self) -> Cow<'_, str> {
        self.first_text().into()
    }

    fn disabled(&self) -> bool {
        false
    }

    fn stays_in_view(&self) -> bool {
        matches!(self.id, LineKey::Totals)
    }

    fn parent(&self) -> Option<&LineKey<K, C>> {
        self.parent_row().map(|parent| &parent.id)
    }
}

/// The columns and the rows of a table as their markup declares them now. Equal only to itself, so a memo holding one notifies on every new listing rather than comparing whole tables, and cloned by its pointers.
pub(crate) struct Declared<K: RowKey, C: RowKey> {
    pub(crate) columns: Rc<[Rc<ListedColumn<K, C>>]>,
    pub(crate) rows: Collection<Rc<TableLine<K, C>>>,
}

impl<K: RowKey, C: RowKey> Clone for Declared<K, C> {
    fn clone(&self) -> Self {
        Self {
            columns: Rc::clone(&self.columns),
            rows: self.rows.clone(),
        }
    }
}

impl<K: RowKey, C: RowKey> PartialEq for Declared<K, C> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.columns, &other.columns) && self.rows == other.rows
    }
}

impl<K: RowKey, C: RowKey> TableContent<K, C> {
    /// The columns and the rows as their markup declares them now, refused where they break what a table holds: two columns or two rows sharing a key, two cells of a row in one column, and a place on a narrow surface that says two things.
    pub(crate) fn flatten(&self) -> Result<Declared<K, C>, Refused> {
        let mut listing = Listing {
            columns: Vec::new(),
            rows: Vec::new(),
        };
        if let Some(written) = &self.0 {
            let taken = written.taken();
            listing.list(taken.pieces()?, &Within::nothing().inside(&taken))?;
        }
        listing.finish()
    }

    /// [`flatten`](Self::flatten), followed: listed again whenever a loop's source or an `if`'s condition changes, and not for what a cell says. Refused in words for the markup's author where it is first listed, as [`last_listed`] says.
    pub(crate) fn declared(&self) -> Result<Memo<Declared<K, C>>, LayoutError> {
        let content = self.clone();
        last_listed(move || content.flatten())
    }
}

/// What a table's columns and keyed rows are declared into: the table's own markup, and a branch of an `if` or a `match` in it.
pub struct TableSink<K: 'static, C: RowKey>(Vec<TablePiece<K, C>>);

/// What a loop in a table's markup or in a row's declares an item's rows into, keyed by `Key`, and in a row's its cells, each a `D`: a row there may leave its key to the loop's.
pub struct LoopRows<K: 'static, C: RowKey, Key = K, D: 'static = Declaration<K, C>> {
    key: Option<Key>,
    pieces: Vec<Piece<D>>,
    rows: PhantomData<RowDecl<K, C>>,
}

impl<K, C: RowKey, Key, D> LoopRows<K, C, Key, D> {
    /// What `body` declares for the item `key` names.
    fn declared(
        key: Key,
        body: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Vec<Piece<D>>, LayoutError> {
        let mut rows = Self {
            key: Some(key),
            pieces: Vec::new(),
            rows: PhantomData,
        };
        body(&mut rows)?;
        Ok(rows.pieces)
    }
}

impl<K, C: RowKey> From<Rc<RowDecl<K, C>>> for Declaration<K, C> {
    fn from(row: Rc<RowDecl<K, C>>) -> Self {
        Self::Row(row)
    }
}

impl<K, C: RowKey> From<Rc<RowDecl<K, C>>> for RowEntry<K, C> {
    fn from(row: Rc<RowDecl<K, C>>) -> Self {
        Self::Row(row)
    }
}

fn row<K: RowKey, C: RowKey, D: From<Rc<RowDecl<K, C>>>>(
    id: K,
    expandable: Reactive<bool>,
    narrow: Children,
    content: &RowContent<K, C>,
) -> Result<Piece<D>, LayoutError> {
    let pieces: Rc<[RowPiece<K, C>]> = match &content.0 {
        Some(recipe) => RowSink::declared(|sink| recipe(sink))?.into(),
        None => Rc::new([]),
    };
    let row = RowDecl {
        id,
        cells: Rc::new(RowCells::of(&pieces)?),
        expandable,
        narrow: Some(narrow).filter(Children::is_handed),
        inside: RowsInside::of(&pieces),
        panel: panel_of(&pieces),
        held: RefCell::default(),
        values: RefCell::default(),
        owner: owner_in_force(),
    };
    Ok(Piece::One(Rc::new(row).into()))
}

/// A table's columns and rows as they are listed, in order.
struct Listing<K: 'static, C: RowKey> {
    columns: Vec<Rc<ListedColumn<K, C>>>,
    rows: Vec<Rc<TableLine<K, C>>>,
}

fn refused<T>(why: String) -> Result<T, Refused> {
    Err(Refused::new(why))
}

/// Refuses `row` of a table of `columns` where two of its cells stand in one of them, it holds more than one thing to show under it, it draws itself on a narrow surface where they say what stands where, or where its markup is refused.
pub(crate) fn check_cells<K: RowKey, C: RowKey>(
    columns: &[Rc<ListedColumn<K, C>>],
    row: &TableLine<K, C>,
) -> Result<(), Refused> {
    let Some(declared) = row.declared() else {
        return Ok(());
    };
    row.panel_line()?;
    if declared.narrow.is_some() && columns.iter().any(|column| column.narrow.is_some()) {
        return refused(format!(
            "the row saying \"{}\" draws itself on a narrow surface, where the columns say what stands where: write its `narrow` slot, or the columns' `narrow:`, not both",
            untrack(|| row.first_text())
        ));
    }
    declared.cells.with(|now| {
        if let Some(refused) = &now.refused {
            return Err(refused.clone());
        }
        let Some(twice) = &now.named_twice else {
            return Ok(());
        };
        let column = columns.iter().find(|column| column.key == *twice);
        let column = column.map_or_else(
            || String::from("a column that is not shown"),
            |column| format!("the column \"{}\"", untrack(|| column.label.get())),
        );
        refused(format!(
            "the row saying \"{}\" holds two cells for {column}: a row holds one at most in each",
            untrack(|| row.first_text())
        ))
    })
}

/// Refuses `columns` of which some stand in the row of a list and none, or more than one, is what the row is, or more than one stands at its end.
fn check_places<K: RowKey, C: RowKey>(columns: &[Rc<ListedColumn<K, C>>]) -> Result<(), Refused> {
    let second = |place: NarrowPlace| {
        let mut standing = columns.iter().filter(|column| column.narrow == Some(place));
        standing.nth(1)
    };
    for (place, named) in [(NarrowPlace::Main, "Main"), (NarrowPlace::End, "End")] {
        if let Some(column) = second(place) {
            return refused(format!(
                "two columns stand at `NarrowPlace::{named}`, the second of them labeled \"{}\": one at most does",
                untrack(|| column.label.get())
            ));
        }
    }
    let placed = columns.iter().find(|column| column.narrow.is_some());
    let has_main = columns
        .iter()
        .any(|column| column.narrow == Some(NarrowPlace::Main));
    match placed.filter(|_| !has_main) {
        Some(column) => refused(format!(
            "the column labeled \"{}\" has a place on a narrow surface and none is what the row is: write `narrow:(NarrowPlace::Main)` on the one that names it",
            untrack(|| column.label.get())
        )),
        None => Ok(()),
    }
}

/// Refuses `row` where its key, as `keys` holds those of the rows before it, is one of them, else adds it.
pub(crate) fn check_key<K: RowKey, C: RowKey, Key: Eq + Hash>(
    keys: &mut HashSet<Key>,
    key: Key,
    row: &TableLine<K, C>,
) -> Result<(), Refused> {
    match keys.insert(key) {
        true => Ok(()),
        false => refused(format!(
            "two rows share one key, the second of them saying \"{}\": give each its own",
            untrack(|| row.first_text())
        )),
    }
}

impl<K: RowKey, C: RowKey> Listing<K, C> {
    fn list(
        &mut self,
        pieces: &[TablePiece<K, C>],
        within: &Within<Declaration<K, C>>,
    ) -> Result<(), Refused> {
        for piece in pieces {
            match piece {
                Piece::One(Declaration::Column(column)) => {
                    self.columns.push(Rc::new(ListedColumn {
                        declared: Rc::clone(column),
                        _within: within.clone(),
                    }));
                }
                Piece::One(Declaration::Row(row)) => {
                    self.rows.push(Rc::new(TableLine::new(row, within.held())));
                }
                Piece::Loop(items) => {
                    for item in &items.get() {
                        self.list(item.pieces()?, &within.inside(item))?;
                    }
                }
                Piece::Region { held, .. } => {
                    let taken = held.taken();
                    self.list(taken.pieces()?, &within.inside(&taken))?;
                }
            }
        }
        Ok(())
    }

    fn finish(self) -> Result<Declared<K, C>, Refused> {
        let mut keys = HashSet::with_capacity(self.columns.len());
        for column in &self.columns {
            if !keys.insert(&column.key) {
                return refused(format!(
                    "two columns share one key, the second of them labeled \"{}\": give each its own",
                    untrack(|| column.label.get())
                ));
            }
        }
        check_places(&self.columns)?;
        let mut keys = HashSet::with_capacity(self.rows.len());
        for row in &self.rows {
            check_key(&mut keys, &row.id, row)?;
            check_cells(&self.columns, row)?;
        }
        Ok(Declared {
            columns: self.columns.into(),
            rows: Collection::new(self.rows),
        })
    }
}

/// What a table's markup may write outside a loop: a [`table_column`], or a [`table_row`] that states its key.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no column, and no row keyed by `{K}`, of a table",
    label = "not part of a table here",
    note = "a table holds `table_column`s and `table_row`s, each row holding `cell`s that name their column; a row written outside a `for … key` loop states its own `key:`, of the type its table's other rows are keyed by"
)]
pub trait TablePart<K, C: RowKey> {
    /// Declares this part into `sink`.
    #[doc(hidden)]
    fn declare(self, sink: &mut TableSink<K, C>) -> Result<(), LayoutError>;
}

impl<K: RowKey, C: RowKey> TablePart<K, C> for TableColumnProps<C> {
    fn declare(self, sink: &mut TableSink<K, C>) -> Result<(), LayoutError> {
        let width = match (self.fixed, self.flex) {
            (Some(width), _) => ColumnWidth::Fixed(width),
            (None, share) => ColumnWidth::Flex(share.unwrap_or(1.0)),
        };
        sink.0
            .push(Piece::One(Declaration::Column(Rc::new(ColumnDecl {
                key: self.key,
                label: self.label,
                width,
                align: self.align,
                sortable: self.sortable,
                resizable: self.resizable,
                movable: self.movable,
                pinnable: self.pinnable,
                groupable: self.groupable,
                min_width: self.narrowest,
                wrap: self.wrap,
                heads_rows: self.heads_rows,
                aggregate: self.aggregate,
                aggregate_text: self.aggregate_text,
                narrow: self.narrow,
            }))));
        Ok(())
    }
}

impl<K: RowKey, C: RowKey> TablePart<K, C> for TableRowProps<C, K, K> {
    fn declare(self, sink: &mut TableSink<K, C>) -> Result<(), LayoutError> {
        sink.0
            .push(row(self.key, self.expandable, self.narrow, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey, C: RowKey, P: TablePart<K, C>> MarkupCall<P, DeclaredRow> for TableSink<K, C> {
    fn call(
        &mut self,
        props: P,
        _: impl Fn(P) -> Result<DeclaredRow, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        props.declare(self)
    }
}

/// What a loop's body in a table's markup may write: a [`table_row`], keyed by the loop's key unless it states its own, and in a row's markup [`cell`]s too.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no row, keyed by `{K}`, of a table's loop",
    label = "not a row here",
    note = "a `for … key` loop in a table writes `table_row`s, each named by the loop's key unless it states its own `key:`, as one under an `if` or a `match` there does; its columns are written outside the loop"
)]
pub trait LoopPart<K, C: RowKey, Key, D> {
    /// Declares this row into `rows`.
    #[doc(hidden)]
    fn declare(self, rows: &mut LoopRows<K, C, Key, D>) -> Result<(), LayoutError>;
}

impl<K: RowKey, C: RowKey, Key, D: From<Rc<RowDecl<K, C>>>> LoopPart<K, C, Key, D>
    for TableRowProps<C, K, K>
{
    fn declare(self, rows: &mut LoopRows<K, C, Key, D>) -> Result<(), LayoutError> {
        rows.pieces
            .push(row(self.key, self.expandable, self.narrow, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey, C: RowKey, D: From<Rc<RowDecl<K, C>>>> LoopPart<K, C, K, D>
    for TableRowProps<C, K, Unkeyed>
{
    fn declare(self, rows: &mut LoopRows<K, C, K, D>) -> Result<(), LayoutError> {
        let Some(key) = rows.key.take() else {
            return Err(LayoutError::Engine(String::from(
                "a loop's item wrote a second `table_row` with no key of its own, and the loop's key names only one: write `key:` on it",
            )));
        };
        rows.pieces
            .push(row(key, self.expandable, self.narrow, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey, C: RowKey, Key> LoopPart<K, C, Key, RowEntry<K, C>> for CellProps<C> {
    fn declare(self, rows: &mut LoopRows<K, C, Key, RowEntry<K, C>>) -> Result<(), LayoutError> {
        rows.pieces.push(one_cell(self));
        Ok(())
    }
}

impl<K: RowKey, C: RowKey, Key, D, P: LoopPart<K, C, Key, D>> MarkupCall<P, DeclaredRow>
    for LoopRows<K, C, Key, D>
{
    fn call(
        &mut self,
        props: P,
        _: impl Fn(P) -> Result<DeclaredRow, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        props.declare(self)
    }
}

impl<K: RowKey, C: RowKey, Key: Clone + 'static, D> MarkupFlow for LoopRows<K, C, Key, D> {
    type Branch = LoopBranch<K, C, D>;

    /// Declares what the branch taken writes. The branch shifts which of the item's rows the loop's key would name, so each row there states its own key ([`LoopBranchPart`]).
    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut LoopBranch<K, C, D>, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.pieces.push(LoopBranch::region(source, body));
        Ok(())
    }

    /// Declares what `body` writes for every item as it reads now, the item's first row given no key named by the loop's key as the body's own rows are.
    fn repeat<Run: Hash + 'static>(
        &mut self,
        source: impl Fn() -> Run + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        let key = self.key.clone();
        let left = Rc::new(RefCell::new(None));
        let untaken = Rc::clone(&left);
        self.pieces.push(Piece::region(
            |reads| reads,
            move || (source(), ()),
            move |_| {
                let mut rows = Self {
                    key: key.clone(),
                    pieces: Vec::new(),
                    rows: PhantomData,
                };
                body(&mut rows)?;
                untaken.replace(rows.key);
                Ok(rows.pieces)
            },
        ));
        self.key = left.take();
        Ok(())
    }
}

/// What a branch of an `if` or a `match` inside a `for … key` loop of a table's markup or of a row's declares into: only rows that state their own key, and in a row's its cells ([`LoopBranchPart`]).
pub struct LoopBranch<K: 'static, C: RowKey, D: 'static = Declaration<K, C>> {
    pieces: Vec<Piece<D>>,
    rows: PhantomData<RowDecl<K, C>>,
}

impl<K: RowKey, C: RowKey, D> LoopBranch<K, C, D> {
    fn region<Which: Hash + 'static, Value: RowItem>(
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut Self, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Piece<D> {
        Piece::region(
            |_| true,
            source,
            move |value| {
                let mut branch = Self {
                    pieces: Vec::new(),
                    rows: PhantomData,
                };
                body(&mut branch, value)?;
                Ok(branch.pieces)
            },
        )
    }
}

/// What a branch inside a `for … key` loop of a table's markup may write: a [`table_row`] that states its own key, and in a row's markup [`cell`]s too.
#[diagnostic::on_unimplemented(
    message = "`{Self}` stands under an `if` or a `match` inside a table's loop with no key of its own",
    label = "needs a key here",
    note = "a branch shifts which of an item's rows the loop's key would name: write `key:` on a `table_row` there, of the type its table's other rows are keyed by"
)]
pub trait LoopBranchPart<K, C: RowKey, D> {
    /// Declares this row into `branch`.
    #[doc(hidden)]
    fn declare(self, branch: &mut LoopBranch<K, C, D>) -> Result<(), LayoutError>;
}

impl<K: RowKey, C: RowKey, D: From<Rc<RowDecl<K, C>>>> LoopBranchPart<K, C, D>
    for TableRowProps<C, K, K>
{
    fn declare(self, branch: &mut LoopBranch<K, C, D>) -> Result<(), LayoutError> {
        branch
            .pieces
            .push(row(self.key, self.expandable, self.narrow, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey, C: RowKey> LoopBranchPart<K, C, RowEntry<K, C>> for CellProps<C> {
    fn declare(self, branch: &mut LoopBranch<K, C, RowEntry<K, C>>) -> Result<(), LayoutError> {
        branch.pieces.push(one_cell(self));
        Ok(())
    }
}

impl<K: RowKey, C: RowKey, D, P: LoopBranchPart<K, C, D>> MarkupCall<P, DeclaredRow>
    for LoopBranch<K, C, D>
{
    fn call(
        &mut self,
        props: P,
        _: impl Fn(P) -> Result<DeclaredRow, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        props.declare(self)
    }
}

impl<K: RowKey, C: RowKey, D> MarkupFlow for LoopBranch<K, C, D> {
    type Branch = Self;

    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut Self, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.pieces.push(Self::region(source, body));
        Ok(())
    }

    fn repeat<Run: Hash + 'static>(
        &mut self,
        source: impl Fn() -> Run + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.branch(move || (source(), ()), move |branch, _| body(branch))
    }
}

impl<K: RowKey, C: RowKey> MarkupEach<K> for TableSink<K, C> {
    type Row = LoopRows<K, C>;

    /// Declares the rows `row` writes for each item `source` reads, the first of an item's rows that states no key named by the item's `key`. The rows are listed, not laid out, so `gap` has nothing to space.
    fn each<T: RowItem>(
        &mut self,
        source: impl RowSource<T>,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut LoopRows<K, C>, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        _gap: f32,
    ) -> Result<(), LayoutError> {
        self.0.push(Piece::each(source, key, move |item, key| {
            LoopRows::declared(key, |rows| row(rows, item))
        }));
        Ok(())
    }
}

impl<K: RowKey, C: RowKey> MarkupFlow for TableSink<K, C> {
    type Branch = Self;

    /// Declares what the branch taken writes; the table lists its content again as another is taken.
    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut Self, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.push(Piece::region(
            |_| true,
            source,
            move |value| {
                let mut sink = Self(Vec::new());
                body(&mut sink, value)?;
                Ok(sink.0)
            },
        ));
        Ok(())
    }

    /// Declares what `body` writes for every item as it reads now.
    fn repeat<Run: Hash + 'static>(
        &mut self,
        source: impl Fn() -> Run + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.branch(move || (source(), ()), move |sink, _| body(sink))
    }
}

#[cfg(test)]
#[path = "content.test.rs"]
mod tests;

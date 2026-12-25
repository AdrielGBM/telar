//! What a [`table`](crate::table) holds, declared in its markup rather than built: its columns, [`table_column`], and its rows, [`table_row`], each holding a [`cell`] per column. The table lists them from their props, orders the rows by what their cells say, and builds what a cell draws only while its row is shown.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::hash::Hash;
use std::rc::Rc;
use std::sync::Arc;

use telar::__markup::{Markup, MarkupCall, MarkupEach, MarkupFlow};
use telar::{
    Align, Children, IntoReactive, LayoutError, Memo, Props, Reactive, ReadSignal, RowItem, memo,
};

use crate::shared::collection::{Collection, Entry};
use crate::shared::declared_rows::{DeclaredRow, Unkeyed};
use crate::shared::declaring::{Piece, Refused, Within, Written};
use crate::shared::rows::RowKey;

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

/// What a column sorts a cell by: a number, compared as one, or words, compared as a reader expects them, case aside. Numbers come before words.
#[derive(Clone, Debug, PartialEq)]
pub enum SortKey {
    /// A figure, a size, a date written as a count.
    Number(f64),
    /// Words.
    Text(String),
}

impl SortKey {
    /// What a cell saying `text` sorts by when it states nothing else: the number it reads as, else its words.
    pub(crate) fn of_text(text: &str) -> Self {
        match text.trim().parse::<f64>() {
            Ok(number) => Self::Number(number),
            Err(_) => Self::Text(text.to_string()),
        }
    }

    /// `self` against `other`, ascending.
    pub(crate) fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
            (Self::Text(a), Self::Text(b)) => a
                .to_lowercase()
                .cmp(&b.to_lowercase())
                .then_with(|| a.cmp(b)),
        }
    }
}

macro_rules! sorted_as_numbers {
    ($($number:ty),*) => {$(
        impl From<$number> for SortKey {
            fn from(number: $number) -> Self {
                Self::Number(number as f64)
            }
        }

        impl IntoReactive<SortKey> for $number {
            fn into_reactive(self) -> Reactive<SortKey> {
                Reactive::Const(self.into())
            }
        }
    )*};
}

sorted_as_numbers!(f64, f32, i8, i16, i32, i64, u8, u16, u32, u64, usize, isize);

impl From<String> for SortKey {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for SortKey {
    fn from(text: &str) -> Self {
        Self::Text(text.to_string())
    }
}

impl IntoReactive<SortKey> for String {
    fn into_reactive(self) -> Reactive<SortKey> {
        Reactive::Const(self.into())
    }
}

impl IntoReactive<SortKey> for &'static str {
    fn into_reactive(self) -> Reactive<SortKey> {
        Reactive::Const(self.into())
    }
}

/// One column of a [`table`](crate::table): its header, its width, where its cells sit, and whether it sorts the rows and is resized.
#[derive(Props)]
pub struct TableColumnProps {
    /// Unique among the table's columns: what a [`TableSort`](crate::TableSort) and the [`ColumnWidths`](crate::ColumnWidths) name it by.
    #[props(into)]
    pub id: Arc<str>,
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
    /// The narrowest a resize leaves it, in logical px.
    #[props(default = MIN_COLUMN_WIDTH)]
    pub narrowest: f32,
    /// Whether its cells may run onto more lines than one: their text wraps at the column's width instead of being cut off where the cell ends, and what a cell draws is given the height it asks for, the row growing to hold its tallest cell. A table with such a column measures each row as it is built; one without stands every row at [`TableTokens::row_height`](crate::TableTokens::row_height).
    #[props(default)]
    pub wrap: bool,
}

/// A column of a [`table`](crate::table), written in its markup: the table lists it from its props and draws its header and its cells, so it is never built where it is written, and it does not compile anywhere else. An `if` around it shows it only while its condition holds.
pub fn table_column(_: TableColumnProps) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

/// One row of a [`table`](crate::table): the key it is named by and a [`cell`] per column, in the order of the columns.
#[derive(Props)]
pub struct TableRowProps<K: Clone + 'static = Unkeyed> {
    /// What the row is named by among the table's rows: what its selection and `on_activate` name it by. [`Unkeyed`] (the default) leaves it to the `for … key` loop it is written in, whose key names it; a row written outside one, or under an `if` or a `match` inside one, states its own.
    #[props(default, retypes)]
    pub key: K,
    /// Its cells, one per column in the order of the columns: a row with fewer leaves the columns after its last empty.
    #[props(default)]
    pub children: Cells,
}

/// A row of a [`table`](crate::table), written in its markup: the table lists it from its props and draws it while it is shown, so it is never built where it is written, and it does not compile anywhere else.
pub fn table_row<K: Clone + 'static>(_: TableRowProps<K>) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

/// One cell of a [`table_row`]: what it says, what its column sorts it by, and what it draws.
#[derive(Props)]
pub struct CellProps {
    /// What the cell says: what it draws unless it holds something else, what a reader hears it called, and what its column sorts it by unless `sort` says otherwise.
    #[props(into)]
    pub text: Reactive<String>,
    /// What its column sorts it by, in place of its `text`: the bytes of a size shown as "1.2 MB", the instant of a date shown as "Yesterday". `None` (the default) sorts by the number `text` reads as, else by its words.
    #[props(some, into, default)]
    pub sort: Option<Reactive<SortKey>>,
    /// What the cell draws in place of its `text`: a tag, an icon beside a name, a button that acts on the row. Built only while its row is shown. Nothing (the default) draws the text.
    #[props(default)]
    pub children: Children,
}

/// A cell of a [`table_row`], written in its markup: the table draws it, so it is never built where it is written, and it does not compile anywhere else.
pub fn cell(_: CellProps) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

type CellsRecipe = dyn Fn(&mut CellsSink) -> Result<(), LayoutError>;

/// The cells a [`table_row`] holds, declared in its markup, one per column.
#[derive(Clone, Default)]
pub struct Cells(Option<Rc<CellsRecipe>>);

impl Markup for Cells {
    type Sink = CellsSink;

    fn from_recipe(recipe: impl Fn(&mut CellsSink) -> Result<(), LayoutError> + 'static) -> Self {
        Self(Some(Rc::new(recipe)))
    }
}

/// What a row's cells are declared into, in the order of the columns. A cell's place is its column, so nothing here shows or repeats a cell: a row with nothing to say in a column writes a cell with empty `text`.
pub struct CellsSink(Vec<CellProps>);

impl MarkupCall<CellProps, DeclaredRow> for CellsSink {
    fn call(
        &mut self,
        props: CellProps,
        _: impl Fn(CellProps) -> Result<DeclaredRow, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.push(props);
        Ok(())
    }
}

impl Cells {
    fn declared(&self) -> Result<Vec<CellProps>, LayoutError> {
        let mut sink = CellsSink(Vec::new());
        if let Some(recipe) = &self.0 {
            recipe(&mut sink)?;
        }
        Ok(sink.0)
    }
}

/// What a [`table`](crate::table) holds, keyed by `K`: its columns and its rows as their markup declares them, run once and followed from then on, each row kept while its key is there, and never built by being declared.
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
/// let fruit: TableContent<&str> = markup(|table| {
///     MarkupCall::call(table, TableColumnProps::props().id("name").label("Name").build(), table_column)?;
///     MarkupEach::each(
///         table,
///         || vec!["pear", "fig"],
///         |name| *name,
///         |rows, name| {
///             let cells = markup(move |cells| {
///                 let props = CellProps::props().text(Reactive::of(move || name.get().to_string()));
///                 MarkupCall::call(cells, props.build(), cell)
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
/// let rows: TableContent<u32> = markup(|table| {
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
/// let rows: TableContent<u32> = markup(|table| {
///     MarkupNode::node(table, Container::new(LayoutStyle::new(), Vec::new())?);
///     Ok(())
/// });
/// ```
pub struct TableContent<K: 'static>(Option<Rc<Written<Declaration<K>>>>);

/// One thing a table's markup declares.
enum Declaration<K: 'static> {
    Column(Rc<ColumnDecl>),
    Row(Rc<RowDecl<K>>),
}

type TablePiece<K> = Piece<Declaration<K>>;

impl<K: 'static> Default for TableContent<K> {
    /// No columns and no rows.
    fn default() -> Self {
        Self(None)
    }
}

impl<K: 'static> Clone for TableContent<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: RowKey> Markup for TableContent<K> {
    type Sink = TableSink<K>;

    /// Content that runs `recipe` the first time its table lists it, and again as what `recipe` itself reads changes.
    fn from_recipe(
        recipe: impl Fn(&mut TableSink<K>) -> Result<(), LayoutError> + 'static,
    ) -> Self {
        Self(Some(Written::new(move || {
            let mut sink = TableSink(Vec::new());
            recipe(&mut sink)?;
            Ok(sink.0)
        })))
    }
}

/// One column as its declaration says it.
pub(crate) struct ColumnDecl {
    pub(crate) id: Arc<str>,
    pub(crate) label: Reactive<String>,
    pub(crate) width: ColumnWidth,
    pub(crate) align: Align,
    pub(crate) sortable: bool,
    pub(crate) resizable: bool,
    pub(crate) min_width: f32,
    pub(crate) wrap: bool,
}

/// One row as its markup declares it: its key and its cells, in the order of the columns.
struct RowDecl<K> {
    id: K,
    cells: Vec<CellProps>,
}

/// What one cell says now.
#[derive(PartialEq)]
struct Said {
    text: String,
    sort: SortKey,
}

/// One row as its declaration says it now.
pub(crate) struct TableLine<K: 'static> {
    pub(crate) id: K,
    said: Vec<Said>,
    declared: Rc<RowDecl<K>>,
    /// The item of a loop or the branch it is declared in, which stays for as long as the row is shown.
    _within: Within<Declaration<K>>,
}

impl<K: RowKey> TableLine<K> {
    fn new(declared: &Rc<RowDecl<K>>, within: Within<Declaration<K>>) -> Self {
        let said = declared.cells.iter().map(|cell| {
            let text = cell.text.get();
            Said {
                sort: match &cell.sort {
                    Some(sort) => sort.get(),
                    None => SortKey::of_text(&text),
                },
                text,
            }
        });
        Self {
            id: declared.id.clone(),
            said: said.collect(),
            declared: Rc::clone(declared),
            _within: within,
        }
    }

    /// What the row is built under: its id, and its declaration, so a row another part of the markup now declares is built again from what that says.
    pub(crate) fn built_under(&self) -> (K, usize) {
        let declared: *const RowDecl<K> = Rc::as_ptr(&self.declared);
        (self.id.clone(), declared as usize)
    }

    /// The text of the cell in column `index`, empty where the row has none.
    pub(crate) fn cell_text(&self, index: usize) -> &str {
        self.said.get(index).map_or("", |said| &said.text)
    }

    /// What the cell in column `index` sorts by, `None` where the row has no cell there.
    pub(crate) fn sort_key(&self, index: usize) -> Option<&SortKey> {
        self.said.get(index).map(|said| &said.sort)
    }

    /// What the cell in column `index` draws in place of its text, `None` where it draws that.
    pub(crate) fn content(&self, index: usize) -> Option<&Children> {
        let content = &self.declared.cells.get(index)?.children;
        content.is_handed().then_some(content)
    }
}

/// Equal where one declaration says the same of itself: what a cell draws is compared by its declaration, which follows what it reads by itself.
impl<K> PartialEq for TableLine<K> {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            id: _,
            said,
            declared,
            _within: _,
        } = self;
        Rc::ptr_eq(declared, &other.declared) && *said == other.said
    }
}

impl<K: RowKey> Entry for TableLine<K> {
    type Key = K;
    type Bound = K;

    fn key(&self) -> &K {
        &self.id
    }

    fn text(&self) -> &str {
        self.cell_text(0)
    }

    fn disabled(&self) -> bool {
        false
    }
}

/// The columns and the rows of a table as their markup declares them now. Equal only to itself, so a memo holding one notifies on every new listing rather than comparing whole tables, and cloned by its pointers.
pub(crate) struct Declared<K: 'static> {
    pub(crate) columns: Rc<[Rc<ColumnDecl>]>,
    pub(crate) rows: Collection<Rc<TableLine<K>>>,
}

impl<K> Clone for Declared<K> {
    fn clone(&self) -> Self {
        Self {
            columns: Rc::clone(&self.columns),
            rows: self.rows.clone(),
        }
    }
}

impl<K> PartialEq for Declared<K> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.columns, &other.columns) && self.rows == other.rows
    }
}

impl<K: RowKey> TableContent<K> {
    /// The columns and the rows as their markup declares them now, refused where they break what a table holds: two columns or two rows sharing a key, and a row with more cells than there are columns.
    pub(crate) fn flatten(&self) -> Result<Declared<K>, Refused> {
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

    /// [`flatten`](Self::flatten) as a memo: listed again whenever anything the markup read changes, a cell's text, a loop's source or an `if`'s condition, and refused in words for the markup's author.
    pub(crate) fn declared(&self) -> Memo<Result<Declared<K>, Refused>> {
        let content = self.clone();
        memo(move || content.flatten())
    }
}

/// What a table's columns and keyed rows are declared into: the table's own markup, and a branch of an `if` or a `match` in it.
pub struct TableSink<K: 'static>(Vec<TablePiece<K>>);

/// What a loop's body declares its rows into: a row there may leave its key to the loop's.
pub struct LoopRows<K: 'static> {
    key: Option<K>,
    pieces: Vec<TablePiece<K>>,
}

fn row<K>(id: K, cells: &Cells) -> Result<TablePiece<K>, LayoutError> {
    let cells = cells.declared()?;
    Ok(Piece::One(Declaration::Row(Rc::new(RowDecl { id, cells }))))
}

/// A table's columns and rows as they are listed, in order.
struct Listing<K: 'static> {
    columns: Vec<Rc<ColumnDecl>>,
    rows: Vec<Rc<TableLine<K>>>,
}

fn refused<T>(why: String) -> Result<T, Refused> {
    Err(Refused::new(why))
}

impl<K: RowKey> Listing<K> {
    fn list(
        &mut self,
        pieces: &[TablePiece<K>],
        within: &Within<Declaration<K>>,
    ) -> Result<(), Refused> {
        for piece in pieces {
            match piece {
                Piece::One(Declaration::Column(column)) => self.columns.push(Rc::clone(column)),
                Piece::One(Declaration::Row(row)) => {
                    self.rows.push(Rc::new(TableLine::new(row, within.clone())));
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

    fn finish(self) -> Result<Declared<K>, Refused> {
        let mut ids = HashSet::with_capacity(self.columns.len());
        for column in &self.columns {
            if !ids.insert(&column.id) {
                return refused(format!(
                    "two columns share the id \"{}\", which names one column: give each its own",
                    column.id
                ));
            }
        }
        let mut keys = HashSet::with_capacity(self.rows.len());
        for row in &self.rows {
            if !keys.insert(&row.id) {
                return refused(format!(
                    "two rows share one key, the second of them saying \"{}\": give each its own",
                    row.cell_text(0)
                ));
            }
            if row.said.len() > self.columns.len() {
                return refused(format!(
                    "the row saying \"{}\" holds {} cells, and the table has {} columns: a row holds a cell per column, in their order",
                    row.cell_text(0),
                    row.said.len(),
                    self.columns.len()
                ));
            }
        }
        Ok(Declared {
            columns: self.columns.into(),
            rows: Collection::new(Rc::new(self.rows)),
        })
    }
}

/// What a table's markup may write outside a loop: a [`table_column`], or a [`table_row`] that states its key.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no column, and no row keyed by `{K}`, of a table",
    label = "not part of a table here",
    note = "a table holds `table_column`s and `table_row`s, each row holding a `cell` per column; a row written outside a `for … key` loop states its own `key:`, of the type its table's other rows are keyed by"
)]
pub trait TablePart<K> {
    /// Declares this part into `sink`.
    #[doc(hidden)]
    fn declare(self, sink: &mut TableSink<K>) -> Result<(), LayoutError>;
}

impl<K: RowKey> TablePart<K> for TableColumnProps {
    fn declare(self, sink: &mut TableSink<K>) -> Result<(), LayoutError> {
        let width = match (self.fixed, self.flex) {
            (Some(width), _) => ColumnWidth::Fixed(width),
            (None, share) => ColumnWidth::Flex(share.unwrap_or(1.0)),
        };
        sink.0
            .push(Piece::One(Declaration::Column(Rc::new(ColumnDecl {
                id: self.id,
                label: self.label,
                width,
                align: self.align,
                sortable: self.sortable,
                resizable: self.resizable,
                min_width: self.narrowest,
                wrap: self.wrap,
            }))));
        Ok(())
    }
}

impl<K: RowKey> TablePart<K> for TableRowProps<K> {
    fn declare(self, sink: &mut TableSink<K>) -> Result<(), LayoutError> {
        sink.0.push(row(self.key, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey, P: TablePart<K>> MarkupCall<P, DeclaredRow> for TableSink<K> {
    fn call(
        &mut self,
        props: P,
        _: impl Fn(P) -> Result<DeclaredRow, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        props.declare(self)
    }
}

/// What a loop's body in a table's markup may write: a [`table_row`], keyed by the loop's key unless it states its own.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no row, keyed by `{K}`, of a table's loop",
    label = "not a row here",
    note = "a `for … key` loop in a table writes `table_row`s, each named by the loop's key unless it states its own `key:`, as one under an `if` or a `match` there does; its columns are written outside the loop"
)]
pub trait LoopPart<K> {
    /// Declares this row into `rows`.
    #[doc(hidden)]
    fn declare(self, rows: &mut LoopRows<K>) -> Result<(), LayoutError>;
}

impl<K: RowKey> LoopPart<K> for TableRowProps<K> {
    fn declare(self, rows: &mut LoopRows<K>) -> Result<(), LayoutError> {
        rows.pieces.push(row(self.key, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey> LoopPart<K> for TableRowProps<Unkeyed> {
    fn declare(self, rows: &mut LoopRows<K>) -> Result<(), LayoutError> {
        let Some(key) = rows.key.take() else {
            return Err(LayoutError::Engine(String::from(
                "a loop's item wrote a second `table_row` with no key of its own, and the loop's key names only one: write `key:` on it",
            )));
        };
        rows.pieces.push(row(key, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey, P: LoopPart<K>> MarkupCall<P, DeclaredRow> for LoopRows<K> {
    fn call(
        &mut self,
        props: P,
        _: impl Fn(P) -> Result<DeclaredRow, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        props.declare(self)
    }
}

impl<K: RowKey> MarkupFlow for LoopRows<K> {
    type Branch = LoopBranch<K>;

    /// Declares the rows of the branch taken. The branch shifts which of the item's rows the loop's key would name, so each row there states its own key ([`LoopBranchPart`]).
    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut LoopBranch<K>, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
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

/// What a branch of an `if` or a `match` inside a table's `for … key` loop declares its rows into: only rows that state their own key ([`LoopBranchPart`]).
pub struct LoopBranch<K: 'static>(Vec<TablePiece<K>>);

impl<K: RowKey> LoopBranch<K> {
    fn region<Which: Hash + 'static, Value: RowItem>(
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut Self, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> TablePiece<K> {
        Piece::region(
            |_| true,
            source,
            move |value| {
                let mut branch = Self(Vec::new());
                body(&mut branch, value)?;
                Ok(branch.0)
            },
        )
    }
}

/// What a branch inside a table's `for … key` loop may write: a [`table_row`] that states its own key.
#[diagnostic::on_unimplemented(
    message = "`{Self}` stands under an `if` or a `match` inside a table's loop with no key of its own",
    label = "needs a key here",
    note = "a branch shifts which of an item's rows the loop's key would name: write `key:` on a `table_row` there, of the type its table's other rows are keyed by"
)]
pub trait LoopBranchPart<K> {
    /// Declares this row into `branch`.
    #[doc(hidden)]
    fn declare(self, branch: &mut LoopBranch<K>) -> Result<(), LayoutError>;
}

impl<K: RowKey> LoopBranchPart<K> for TableRowProps<K> {
    fn declare(self, branch: &mut LoopBranch<K>) -> Result<(), LayoutError> {
        branch.0.push(row(self.key, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey, P: LoopBranchPart<K>> MarkupCall<P, DeclaredRow> for LoopBranch<K> {
    fn call(
        &mut self,
        props: P,
        _: impl Fn(P) -> Result<DeclaredRow, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        props.declare(self)
    }
}

impl<K: RowKey> MarkupFlow for LoopBranch<K> {
    type Branch = Self;

    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut Self, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.push(Self::region(source, body));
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

impl<K: RowKey> MarkupEach<K> for TableSink<K> {
    type Row = LoopRows<K>;

    /// Declares the rows `row` writes for each item `source` reads, the first of an item's rows that states no key named by the item's `key`. The rows are listed, not laid out, so `gap` has nothing to space.
    fn each<T: RowItem>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut LoopRows<K>, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        _gap: f32,
    ) -> Result<(), LayoutError> {
        self.0.push(Piece::each(source, key, move |item, key| {
            let mut rows = LoopRows {
                key: Some(key),
                pieces: Vec::new(),
            };
            row(&mut rows, item)?;
            Ok(rows.pieces)
        }));
        Ok(())
    }
}

impl<K: RowKey> MarkupFlow for TableSink<K> {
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

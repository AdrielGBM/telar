//! What a [`table`](crate::table) holds, declared in its markup rather than built: its columns, [`table_column`], and its rows, [`table_row`], each holding a [`cell`] per column. The table lists them from their props, orders the rows by what their cells say, and builds what a cell draws only while its row is shown.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::hash::Hash;
use std::rc::Rc;
use std::sync::Arc;

use telar::{
    Children, LayoutError, Markup, MarkupCall, MarkupEach, MarkupFlow, Memo, Props, Reactive, memo,
};

use crate::shared::collection::{Collection, Entry};
use crate::shared::declared_rows::{DeclaredRow, Unkeyed};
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

/// Where a cell's content sits across its column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellAlign {
    /// At the start of the line: the left, or the right in a right-to-left region.
    #[default]
    Start,
    /// In the middle of the line.
    Center,
    /// At the end of the line, where a column of figures lines up.
    End,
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
    pub align: CellAlign,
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
    pub sort: Option<SortKey>,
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

type ContentRecipe<K> = dyn Fn(&mut TableSink<K>) -> Result<(), LayoutError>;

/// What a [`table`](crate::table) holds, keyed by `K`: its columns and its rows as their markup declares them, kept to be listed again whenever what the markup reads changes, and never built by being declared.
///
/// Written in a `.rsx`, a table's content is its columns and its rows; in Rust, it is [`markup`](telar::markup) handed each one's props and component:
///
/// ```
/// use telar::{MarkupCall, MarkupEach, markup};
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
///                 MarkupCall::call(cells, CellProps::props().text(name).build(), cell)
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
/// use telar::{MarkupCall, markup};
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
/// use telar::{Container, LayoutStyle, MarkupNode, markup};
/// use telar_components::TableContent;
///
/// let rows: TableContent<u32> = markup(|table| {
///     MarkupNode::node(table, Container::new(LayoutStyle::new(), Vec::new())?);
///     Ok(())
/// });
/// ```
pub struct TableContent<K: 'static>(Option<Rc<ContentRecipe<K>>>);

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

    /// Content that runs `recipe` each time its table lists it.
    fn from_recipe(
        recipe: impl Fn(&mut TableSink<K>) -> Result<(), LayoutError> + 'static,
    ) -> Self {
        Self(Some(Rc::new(recipe)))
    }
}

/// One column as its declaration says it now.
pub(crate) struct ColumnDecl {
    pub(crate) id: Arc<str>,
    pub(crate) label: Reactive<String>,
    pub(crate) width: ColumnWidth,
    pub(crate) align: CellAlign,
    pub(crate) sortable: bool,
    pub(crate) resizable: bool,
    pub(crate) min_width: f32,
    pub(crate) wrap: bool,
}

/// One cell as its declaration says it now.
pub(crate) struct CellDecl {
    pub(crate) text: String,
    pub(crate) sort: SortKey,
    pub(crate) content: Children,
}

/// One row as its declaration says it now: its key and its cells, in the order of the columns.
pub(crate) struct TableLine<K> {
    pub(crate) id: K,
    pub(crate) cells: Vec<CellDecl>,
}

impl<K> TableLine<K> {
    /// The text of the cell in column `index`, empty where the row has none.
    pub(crate) fn cell_text(&self, index: usize) -> &str {
        self.cells.get(index).map_or("", |cell| &cell.text)
    }

    /// What the cell in column `index` sorts by, `None` where the row has no cell there.
    pub(crate) fn sort_key(&self, index: usize) -> Option<&SortKey> {
        self.cells.get(index).map(|cell| &cell.sort)
    }
}

/// Equal only to itself: what a cell draws cannot be compared, and each listing declares its rows anew.
impl<K> PartialEq for TableLine<K> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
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
pub(crate) struct Declared<K> {
    pub(crate) columns: Rc<[ColumnDecl]>,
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
    pub(crate) fn flatten(&self) -> Result<Declared<K>, LayoutError> {
        let mut sink = TableSink {
            columns: Vec::new(),
            rows: Vec::new(),
        };
        if let Some(recipe) = &self.0 {
            recipe(&mut sink)?;
        }
        sink.finish()
    }

    /// [`flatten`](Self::flatten) as a memo: listed again whenever anything the markup read changes, a cell's text, a loop's source or an `if`'s condition, and refused in words for the markup's author.
    pub(crate) fn declared(&self) -> Memo<Result<Declared<K>, Rc<str>>> {
        let content = self.clone();
        memo(move || {
            content
                .flatten()
                .map_err(|refused| Rc::from(refused.to_string()))
        })
    }
}

/// What a table's columns and keyed rows are declared into: the table's own markup, and a branch of an `if` or a `match` in it.
pub struct TableSink<K: 'static> {
    columns: Vec<ColumnDecl>,
    rows: Vec<Rc<TableLine<K>>>,
}

/// What a loop's body declares its rows into: a row there may leave its key to the loop's.
pub struct LoopRows<K: 'static> {
    key: Option<K>,
    rows: Vec<Rc<TableLine<K>>>,
}

fn refused<T>(why: String) -> Result<T, LayoutError> {
    Err(LayoutError::Engine(why))
}

fn line<K>(id: K, cells: &Cells) -> Result<Rc<TableLine<K>>, LayoutError> {
    let cells = cells
        .declared()?
        .into_iter()
        .map(|cell| {
            let text = cell.text.get();
            CellDecl {
                sort: cell.sort.unwrap_or_else(|| SortKey::of_text(&text)),
                text,
                content: cell.children,
            }
        })
        .collect();
    Ok(Rc::new(TableLine { id, cells }))
}

impl<K: RowKey> TableSink<K> {
    fn finish(self) -> Result<Declared<K>, LayoutError> {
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
            if row.cells.len() > self.columns.len() {
                return refused(format!(
                    "the row saying \"{}\" holds {} cells, and the table has {} columns: a row holds a cell per column, in their order",
                    row.cell_text(0),
                    row.cells.len(),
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
        sink.columns.push(ColumnDecl {
            id: self.id,
            label: self.label,
            width,
            align: self.align,
            sortable: self.sortable,
            resizable: self.resizable,
            min_width: self.narrowest,
            wrap: self.wrap,
        });
        Ok(())
    }
}

impl<K: RowKey> TablePart<K> for TableRowProps<K> {
    fn declare(self, sink: &mut TableSink<K>) -> Result<(), LayoutError> {
        sink.rows.push(line(self.key, &self.children)?);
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
        rows.rows.push(line(self.key, &self.children)?);
        Ok(())
    }
}

impl<K: RowKey> LoopPart<K> for TableRowProps<Unkeyed> {
    fn declare(self, rows: &mut LoopRows<K>) -> Result<(), LayoutError> {
        let Some(key) = rows.key.take() else {
            return refused(String::from(
                "a loop's item wrote a second `table_row` with no key of its own, and the loop's key names only one: write `key:` on it",
            ));
        };
        rows.rows.push(line(key, &self.children)?);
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

    /// Declares the rows the branch taken writes as it reads now. The branch shifts which of the item's rows the loop's key would name, so each row there states its own key ([`LoopBranchPart`]).
    fn branch<Key: Hash + Clone + 'static>(
        &mut self,
        _source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut LoopBranch<K>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        let mut branch = LoopBranch { rows: Vec::new() };
        body(&mut branch)?;
        self.rows.append(&mut branch.rows);
        Ok(())
    }

    /// Declares what `body` writes for every item as it reads now, the item's first row given no key named by the loop's key as the body's own rows are.
    fn repeat<Key: Hash + Clone + 'static>(
        &mut self,
        _source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        body(self)
    }

    /// Declares what `arm` writes for the value `source` reads now, as a branch does.
    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        _key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut LoopBranch<K>, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        let mut branch = LoopBranch { rows: Vec::new() };
        arm(&mut branch, source())?;
        self.rows.append(&mut branch.rows);
        Ok(())
    }
}

/// What a branch of an `if` or a `match` inside a table's `for … key` loop declares its rows into: only rows that state their own key ([`LoopBranchPart`]).
pub struct LoopBranch<K: 'static> {
    rows: Vec<Rc<TableLine<K>>>,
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
        branch.rows.push(line(self.key, &self.children)?);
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

    fn branch<Key: Hash + Clone + 'static>(
        &mut self,
        _source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        body(self)
    }

    fn repeat<Key: Hash + Clone + 'static>(
        &mut self,
        _source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        body(self)
    }

    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        _key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        arm(self, source())
    }
}

impl<K: RowKey> MarkupEach<K> for TableSink<K> {
    type Row = LoopRows<K>;

    /// Declares the rows `row` writes for each item `source` reads, the first of an item's rows that states no key named by the item's `key`. The rows are listed, not laid out, so `gap` has nothing to space.
    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut LoopRows<K>, T) -> Result<(), LayoutError> + 'static,
        _gap: f32,
    ) -> Result<(), LayoutError> {
        for item in source() {
            let mut rows = LoopRows {
                key: Some(key(&item)),
                rows: Vec::new(),
            };
            row(&mut rows, item)?;
            self.rows.append(&mut rows.rows);
        }
        Ok(())
    }
}

impl<K: RowKey> MarkupFlow for TableSink<K> {
    type Branch = Self;

    /// Declares what the branch taken writes as it reads now; the table lists its content again when what it read changes.
    fn branch<Key: Hash + Clone + 'static>(
        &mut self,
        _source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        body(self)
    }

    /// Declares what `body` writes for every item as it reads now.
    fn repeat<Key: Hash + Clone + 'static>(
        &mut self,
        _source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        body(self)
    }

    /// Declares what `arm` writes for the value `source` reads now.
    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        _key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        arm(self, source())
    }
}

#[cfg(test)]
#[path = "content.test.rs"]
mod tests;

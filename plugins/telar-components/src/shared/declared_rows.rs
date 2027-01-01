//! [`Rows`], what a list, a select or a menu holds: rows declared rather than built, each saying from its own props what it is to its host — its key, its kind, its label and the words it is found by, whether it is disabled — and flattened, in the order the markup writes them, into the [`Collection`] the host walks, searches and builds only the shown rows of.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::mem;
use std::rc::Rc;

use telar::__markup::{Leased, Markup, MarkupCall, MarkupEach, MarkupFlow};
use telar::{
    AnyCommand, Children, Context, LayoutError, LayoutItem, Memo, NodeId, Reactive, ReadSignal,
    RowGroup, RowItem, RowSource, RwSignal, box_item,
};

use crate::collections::list::item::{GroupProps, ItemProps};
use crate::controls::select::option::OptionProps;
use crate::layout::separator::separator::SeparatorProps;
use crate::overlays::menu::menu_panel::SubmenuProps;
use crate::shared::can_run;
use crate::shared::collection::{Collection, Entry, Mode};
use crate::shared::declaring::{Block, Piece, Refused, Region, Within, Written, last_listed};
use crate::shared::rows::RowKey;
use crate::shared::search::{self, Found, Rank};
use crate::shared::selection::Binds;

/// What a row written with no `key:` holds in its key's place: the loop it is written in names it by the loop's `key`, and a row of a menu whose place cannot change is named by that place.
// Deliberately neither `Eq` nor `Hash`, so it is no `RowKey`: an unkeyed row's declaration then never overlaps a keyed one's.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unkeyed;

/// What the rows of a menu that names no `on_activate` are keyed by: a type with no value, since a key is what `on_activate` is told, so none of its rows takes a `key:` and each is named by where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoKey {}

/// What a host names one of its rows by: the key the row's declaration gives it, for a row given none whose place cannot change that place, or, for the row a host offers of its own, what it offers it for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RowId<K> {
    /// The key from the row's `key:`, an option's `value:`, or the `key` of the loop it is written in.
    Keyed(K),
    /// The place of a row given no key, as the positions of the declarations holding it, outermost first, an item of a loop numbered as it came rather than by where it is now.
    At(Vec<usize>),
    /// The row a host adds after the ones its markup declares for what was typed into it: a combobox's offer to create an option of it.
    Query,
}

impl<K: RowKey> Binds<K> for RowId<K> {
    fn bound(&self) -> Option<&K> {
        match self {
            Self::Keyed(key) => Some(key),
            Self::At(_) | Self::Query => None,
        }
    }
}

/// What a row is among its host's rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowKind {
    /// A row the cursor stops on: an `item` or an `option`.
    Item,
    /// A group's name over its rows, which the cursor passes over.
    Heading,
    /// A `separator` between rows, which the cursor passes over.
    Rule,
    /// A row the cursor stops on that opens rows of its own: a `submenu`.
    Branch,
}

impl RowKind {
    /// Whether the cursor may stop on a row of this kind.
    pub(crate) fn is_stop(self) -> bool {
        matches!(self, Self::Item | Self::Branch)
    }
}

/// What a row's props say of it to the host holding it, worked out without building it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowEntry<K> {
    /// The key it gives itself, if it gives one.
    pub key: Option<K>,
    /// What it is among the host's rows.
    pub kind: RowKind,
    /// What it says, and what type-ahead and a search find it by: empty for a rule.
    pub text: String,
    /// Other words a search finds it by, which it does not say.
    pub keywords: Vec<String>,
    /// Whether the cursor passes over it and a commit does nothing to it.
    pub disabled: bool,
    /// The prop it was handed that only a [`list`](crate::list) draws, its `to` or its `action`, which a menu, a select and a combobox refuse: `None` for a row that has neither.
    pub list_only: Option<ListOnly>,
    /// The command it runs, which only a menu's row does.
    pub command: Option<AnyCommand>,
}

/// A prop of an [`item`](crate::item) that only a [`list`](crate::list) draws, which a menu, a select and a combobox refuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListOnly {
    /// Its `to`, which makes the row a link.
    To,
    /// Its `action`, a control the caller acts on the row with.
    Action,
}

impl ListOnly {
    /// The prop as its markup writes it.
    fn prop(self) -> &'static str {
        match self {
            Self::To => "to",
            Self::Action => "action",
        }
    }
}

/// The props of a component that stands as a row of a list, a select or a menu keyed by `K`: what the row is, said from its props without building it, and the rows it holds, for a group or a submenu.
///
/// A host's markup hands each component call to the host as its props and the component that builds them, and the host keeps both: it lists the row from what this says, and builds it only while it is shown.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no row of a list, a select or a menu whose rows are keyed by `{K}`",
    label = "not a row here",
    note = "the rows of a list, a select or a menu are `item`, `option`, `group`, `separator` and `submenu`, and a row's `key:`, or an option's `value:`, is a `{K}`, as every other row's of its host: in a menu, the type its `on_activate` takes, which a menu without one keys no row by"
)]
pub trait RowDecl<K>: Clone + 'static {
    /// What the row is to its host, read as its props say now.
    fn entry(&self) -> RowEntry<K>;

    /// The rows it holds: a group's, under its heading, or a submenu's, one level deeper. None, by default.
    fn rows(&self) -> Option<&Rows<K>> {
        None
    }

    /// What its host draws it as, for a row the host draws itself: the props of an item, its key left out since the host names the row by its own, as an option and a submenu's row are drawn too, and for a group the label and size its heading is drawn at. None, by default, for a row that builds as it is written, a rule.
    fn item(&self) -> Option<ItemProps> {
        None
    }
}

/// A row that may stand under an `if` or a `match` of its host's markup, where what stands before it changes as the branch does: one its declaration names itself, by its `key:` or an option's `value:`, or one the cursor never stops on, a rule or a group's heading, whose own rows are held to the same rule as they are listed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` stands under an `if` or a `match` with no key of its own, where its place among its host's rows can change",
    label = "needs a key here",
    note = "a host names a row given no key by its place, which a branch shifts: write `key:` on an `item` or a `submenu`, of the type its host's other rows are keyed by, in a menu the type its `on_activate` takes"
)]
pub trait NamedRow<K>: RowDecl<K> {}

/// What a row its host draws makes where it is written: nothing to place, since the host lists the row from its props and draws it itself. A content that builds what it holds refuses it, so a row written outside a list, a select or a menu does not compile.
#[derive(Clone, Copy, Debug)]
pub struct DeclaredRow(());

impl DeclaredRow {
    /// What writing a row its host draws makes.
    pub(crate) fn written() -> Result<Self, LayoutError> {
        Ok(Self(()))
    }
}

/// What the component of a host's row makes: an item, for a row built as it is written, a rule; or a [`DeclaredRow`], for one its host draws.
pub trait RowMade: 'static {
    /// What the row builds as it is written: its item, or nothing where its host draws it.
    fn built(self) -> Option<Box<dyn LayoutItem>>;
}

impl<I: LayoutItem + 'static> RowMade for I {
    fn built(self) -> Option<Box<dyn LayoutItem>> {
        Some(box_item(self))
    }
}

impl RowMade for DeclaredRow {
    fn built(self) -> Option<Box<dyn LayoutItem>> {
        None
    }
}

/// The rows a list, a select or a menu holds, keyed by `K`: what their markup declares, run once and followed from then on, and never built by being declared.
///
/// Written in a `.rsx`, a host's content is its rows. In Rust, [`Rows::row`] is one row, made of the props and the component a `.rsx` call of it names, and rows collected from an iterator are those of each in turn, so an application's own data maps straight to them, a submenu's rows being the `children` of its props:
///
/// ```
/// use telar_components::{
///     ItemProps, NoKey, Rows, SeparatorProps, SubmenuProps, item, separator, submenu,
/// };
///
/// enum Entry {
///     Action(String),
///     More(String, Vec<Entry>),
///     Divider,
/// }
///
/// fn rows(entries: Vec<Entry>) -> Rows<NoKey> {
///     entries
///         .into_iter()
///         .map(|entry| match entry {
///             Entry::Action(label) => Rows::row(ItemProps::props().label(label).build(), item),
///             Entry::More(label, entries) => Rows::row(
///                 SubmenuProps::props().label(label).children(rows(entries)).build(),
///                 submenu,
///             ),
///             Entry::Divider => Rows::row(SeparatorProps::props().build(), separator),
///         })
///         .collect()
/// }
/// ```
///
/// Rows collected are the ones the iterator yielded: a prop that reads state is followed as it is in a `.rsx`, while a different set of rows is a new `Rows`.
///
/// A row is a component that declares itself one ([`RowDecl`]): a built-in tag builds where it stands rather than declaring anything, so it is refused where it is written,
///
/// ```compile_fail
/// use telar::{Container, LayoutStyle};
/// use telar::__markup::{MarkupNode, markup};
/// use telar_components::Rows;
///
/// let rows: Rows<u32> = markup(|rows| {
///     MarkupNode::node(rows, Container::new(LayoutStyle::new(), Vec::new())?);
///     Ok(())
/// });
/// ```
///
/// and so is a loop without a `key`, whose rows would have nothing to be named by when its items move:
///
/// ```compile_fail
/// use telar::__markup::{MarkupCall, MarkupPositional, markup};
/// use telar_components::{ItemProps, Rows, item};
///
/// let rows: Rows<u32> = markup(|rows| {
///     MarkupPositional::each_positional(
///         rows,
///         || vec![1u32, 2],
///         |rows, _| MarkupCall::call(rows, ItemProps::props().label("Row").build(), item),
///         0.0,
///     )
/// });
/// ```
///
/// A row under an `if` or a `match` gives itself a key ([`NamedRow`]), since the branch shifts the place a row given none would be named by:
///
/// ```compile_fail
/// use telar::signal;
/// use telar::__markup::{MarkupCall, MarkupFlow, markup};
/// use telar_components::{ItemProps, Rows, item};
///
/// let shown = signal(true);
/// let rows: Rows<String> = markup(move |rows| {
///     MarkupFlow::branch(rows, move || (shown.get(), ()), |rows, _| {
///         MarkupCall::call(rows, ItemProps::props().label("Undo").build(), item)
///     })
/// });
/// ```
///
/// A row keeps none of a call's own keys, since its host lays it out and draws it:
///
/// ```compile_fail
/// use telar::__markup::{MarkupCallKeys, markup};
/// use telar_components::{ItemProps, Rows, item};
///
/// let rows: Rows<String> = markup(|rows| {
///     let label = ItemProps::props().label("Undo").build();
///     MarkupCallKeys::call_with_keys(rows, label, item, Ok)
/// });
/// ```
///
/// And a row stands nowhere else, since what it makes is no item ([`DeclaredRow`]):
///
/// ```compile_fail
/// use telar::Children;
/// use telar::__markup::{MarkupCall, markup};
/// use telar_components::{ItemProps, item};
///
/// let children: Children = markup(|sink| {
///     MarkupCall::call(sink, ItemProps::props().label("Undo").build(), item)
/// });
/// ```
///
/// The markup runs under the owner it is written in, the first time a host lists the rows and each time a menu listing them opens, so what it reads is read then. While a host lists them, what is written follows what it reads: a prop its value, a loop its items, each row kept while its item's key is there, and an `if` or a `match` the branch it takes. What the markup creates, a signal or an effect written among the rows, goes as the markup runs again, or with the item or the branch it is written under; the work a row's handler started goes on once the menu has closed, and only the row's own item or branch going ends it.
pub struct Rows<K: 'static>(Option<Rc<Written<Declaration<K>>>>);

impl<K: 'static> Default for Rows<K> {
    /// No rows at all.
    fn default() -> Self {
        Self(None)
    }
}

impl<K: 'static> Clone for Rows<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: RowKey> Markup for Rows<K> {
    type Sink = RowsSink<K>;

    /// Rows that run `recipe` as a host lists them, and again as what `recipe` itself reads changes.
    fn from_recipe(recipe: impl Fn(&mut RowsSink<K>) -> Result<(), LayoutError> + 'static) -> Self {
        Self(Some(Written::new(move || RowsSink::declared(&recipe))))
    }
}

/// The rows of a host, flattened in order: each row followed by those it holds.
pub(crate) type RowCollection<K> = Collection<Rc<Row<K>>>;

impl<K: RowKey> FromIterator<Rows<K>> for Rows<K> {
    /// The rows of each in turn.
    fn from_iter<I: IntoIterator<Item = Self>>(rows: I) -> Self {
        let rows: Vec<Self> = rows.into_iter().collect();
        Self::from_recipe(move |sink| rows.iter().try_for_each(|rows| rows.write(sink)))
    }
}

impl<K: RowKey> Rows<K> {
    /// The one row `component` makes of `props`: an [`item`](crate::item), an [`option`](crate::option), a [`group`](crate::group), a [`separator`](crate::separator) or a [`submenu`](crate::submenu), as a `.rsx` call of it declares it.
    pub fn row<P: RowDecl<K>, M: RowMade>(
        props: P,
        component: impl Fn(P) -> Result<M, LayoutError> + 'static,
    ) -> Self {
        let component = Rc::new(component);
        Self::from_recipe(move |sink| {
            let component = Rc::clone(&component);
            MarkupCall::call(sink, props.clone(), move |props| component(props))
        })
    }

    /// Writes into `sink` what these declare, as though their markup stood there.
    fn write(&self, sink: &mut RowsSink<K>) -> Result<(), LayoutError> {
        if let Some(written) = &self.0 {
            sink.0.extend(written.pieces()?);
        }
        Ok(())
    }

    /// The rows as their markup declares them now, flattened in order for a host that does with a committed row what `mode` says, refused where a row breaks a rule of that host: an `item` given no key in a host that chooses rows, a `submenu` there at all, an `item` with a `to` or an `action` anywhere but in a list, one with a `to` in a list set in a `trigger` slot, a row the cursor stops on given no key where its place can change, and two rows sharing a key.
    pub(crate) fn flatten(&self, mode: Mode) -> Result<RowCollection<K>, LayoutError> {
        Ok(self.listed(mode)?)
    }

    fn listed(&self, mode: Mode) -> Result<RowCollection<K>, Refused> {
        self.listed_from(mode, None)
    }

    fn listed_from(&self, mode: Mode, from: Option<NodeId>) -> Result<RowCollection<K>, Refused> {
        let mut listing = Listing::new(mode, from);
        listing.rows(self)?;
        listing.finish()
    }

    /// The rows flattened for a host that does with a committed row what `mode` says, followed: flattened again whenever anything their markup read changes, an item's label, a loop's source or an `if`'s condition. They are declared anew for this host, so one shown again shows what its markup reads without following as it is now. Refused where they are first flattened, as [`last_listed`] says.
    pub(crate) fn declared(&self, mode: Mode) -> Result<Memo<RowCollection<K>>, LayoutError> {
        if let Some(written) = &self.0 {
            written.refresh();
        }
        let rows = self.clone();
        last_listed(move || rows.listed(mode))
    }

    /// [`declared`](Self::declared) for a menu, whose rows run the commands they name from the box `from` holds: one whose command cannot run from there is disabled.
    pub(crate) fn declared_from(
        &self,
        from: RwSignal<Option<NodeId>>,
    ) -> Result<Memo<RowCollection<K>>, LayoutError> {
        if let Some(written) = &self.0 {
            written.refresh();
        }
        let rows = self.clone();
        last_listed(move || rows.listed_from(Mode::Activating, from.get()))
    }
}

/// What a declared row was built from: its props and the component that builds them, kept to say what the row is as its props read now, and to build it whenever it is shown, or to be drawn by its host.
trait HeldRow<K> {
    fn entry(&self) -> RowEntry<K>;

    fn rows(&self) -> Option<&Rows<K>>;

    fn build(&self) -> Result<Option<Box<dyn LayoutItem>>, LayoutError>;

    fn item(&self) -> Option<ItemProps>;
}

struct Declared<P, F> {
    props: P,
    build: F,
}

impl<K, P: RowDecl<K>, M: RowMade, F: Fn(P) -> Result<M, LayoutError>> HeldRow<K>
    for Declared<P, F>
{
    fn entry(&self) -> RowEntry<K> {
        self.props.entry()
    }

    fn rows(&self) -> Option<&Rows<K>> {
        self.props.rows()
    }

    fn build(&self) -> Result<Option<Box<dyn LayoutItem>>, LayoutError> {
        Ok((self.build)(self.props.clone())?.built())
    }

    fn item(&self) -> Option<ItemProps> {
        self.props.item()
    }
}

/// The row a host offers for what was typed into it, which no markup declares: drawn by the host as its item says.
struct Offered(ItemProps);

impl<K> HeldRow<K> for Offered {
    fn entry(&self) -> RowEntry<K> {
        item_entry(&self.0, None)
    }

    fn rows(&self) -> Option<&Rows<K>> {
        None
    }

    fn build(&self) -> Result<Option<Box<dyn LayoutItem>>, LayoutError> {
        Ok(None)
    }

    fn item(&self) -> Option<ItemProps> {
        Some(self.0.clone())
    }
}

/// One row of a host, flattened: what its declaration said of it, where it stands, and what builds it.
pub(crate) struct Row<K: 'static> {
    /// What the host names it by.
    pub(crate) id: RowId<K>,
    /// What it is among the rows.
    pub(crate) kind: RowKind,
    /// How many submenus deep it stands: 0 at the top.
    pub(crate) depth: usize,
    /// The submenu it stands in, by its id: `None` at the top.
    pub(crate) parent: Option<RowId<K>>,
    /// The heading of the group it stands in, by its id: `None` outside any group.
    pub(crate) group: Option<RowId<K>>,
    /// What it says, and what type-ahead and a search find it by.
    pub(crate) text: String,
    /// Other words a search finds it by.
    pub(crate) keywords: Vec<String>,
    /// Whether its props disable it.
    pub(crate) disabled: bool,
    held: Rc<dyn HeldRow<K>>,
    /// The item of a loop or the branch it is declared in, which stays for as long as the row is shown.
    _within: Within<Declaration<K>>,
}

/// What a row its host builds as it is written, a rule, finds in force while it is built: it stands among the rows of a list, a select or a menu rather than between the parts of a page.
#[derive(Clone, Copy, Context)]
pub(crate) struct AmongRows;

/// What a row shown is built under: see [`Row::built_under`].
pub(crate) type BuiltUnder<K> = (RowId<K>, usize, Option<Rc<str>>);

impl<K: 'static> Row<K> {
    /// Builds the row from the props it was declared with, among its host's rows, for a row built as it is written, a rule: called each time it is shown. Nothing for a row its host draws.
    pub(crate) fn build(&self) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        let held = Rc::clone(&self.held);
        Children::new(move || Ok(held.build()?.into_iter().collect())).build_with(AmongRows)
    }

    /// What it is built under when shown for `query`: its id, its declaration, so a row another part of the markup now declares is built again from what that says, and the query, whose finds are a view of their own.
    pub(crate) fn built_under(&self, query: Option<Rc<str>>) -> BuiltUnder<K>
    where
        K: Clone,
    {
        let declared = Rc::as_ptr(&self.held).cast::<()>() as usize;
        (self.id.clone(), declared, query)
    }

    /// What its host draws it as, for a row the host draws itself: see [`RowDecl::item`].
    pub(crate) fn item(&self) -> Option<ItemProps> {
        self.held.item()
    }

    /// The submenu and the group whose rows are its siblings.
    fn siblings(&self) -> (Option<&RowId<K>>, Option<&RowId<K>>) {
        (self.parent.as_ref(), self.group.as_ref())
    }
}

/// Equal where one declaration says the same of itself at the same place: what builds a row is compared by its declaration, which follows what it reads by itself.
impl<K: PartialEq> PartialEq for Row<K> {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            id,
            kind,
            depth,
            parent,
            group,
            text,
            keywords,
            disabled,
            held,
            _within: _,
        } = self;
        Rc::ptr_eq(held, &other.held)
            && *disabled == other.disabled
            && *kind == other.kind
            && *depth == other.depth
            && *text == other.text
            && *id == other.id
            && *parent == other.parent
            && *group == other.group
            && *keywords == other.keywords
    }
}

impl<K: RowKey> Entry for Row<K> {
    type Key = RowId<K>;
    type Bound = K;

    fn key(&self) -> &RowId<K> {
        &self.id
    }

    fn text(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.text)
    }

    fn disabled(&self) -> bool {
        self.disabled
    }

    fn kind(&self) -> RowKind {
        self.kind
    }

    fn parent(&self) -> Option<&RowId<K>> {
        self.parent.as_ref()
    }
}

/// One row as a host shows it, with where it stands among the rows shown and what its search held as it was shown.
#[derive(Clone, PartialEq)]
pub(crate) struct ShownRow<K: 'static> {
    pub(crate) row: Rc<Row<K>>,
    query: Option<Rc<str>>,
    group: Option<RowGroup>,
    /// The position of the row among its siblings, those of its submenu and its group the cursor stops on, from 1, and how many they are: what a reader hears of where it stands. `None` for a heading or a rule.
    pub(crate) position: Option<(usize, usize)>,
    /// The same among all the rows shown, whatever submenu or group they are in.
    pub(crate) position_in_all: Option<(usize, usize)>,
    /// Whether it is drawn at all: a heading that says something, a rule that divides rows shown, and any other row.
    pub(crate) drawn: bool,
}

impl<K: RowKey> ShownRow<K> {
    /// The group a reader hears the row inside, named by its heading: `None` outside any group, and in a group with no label.
    pub(crate) fn group(&self) -> Option<RowGroup> {
        self.group.clone()
    }

    /// What the row is built under: see [`Row::built_under`].
    pub(crate) fn key(&self) -> BuiltUnder<K> {
        self.row.built_under(self.query.clone())
    }
}

/// One thing the markup of a host's rows declares.
enum Declaration<K: 'static> {
    Row(Rc<dyn HeldRow<K>>),
    /// The `key` of the item of a loop whose body what follows is, which names its first row given none.
    ItemKey(K),
}

type RowPiece<K> = Piece<Declaration<K>>;

type RowBlock<K> = Block<Declaration<K>>;

/// Where the next declaration lands.
struct Level<K: 'static> {
    depth: usize,
    parent: Option<RowId<K>>,
    group: Option<RowId<K>>,
    /// The key of the loop item whose body this is, until a row of the body takes it.
    loop_key: Option<K>,
    /// Whether the places here can change from one listing to the next: under a loop, an `if` or a `match`.
    shifting: bool,
    within: Within<Declaration<K>>,
}

impl<K: Clone> Clone for Level<K> {
    fn clone(&self) -> Self {
        Self {
            depth: self.depth,
            parent: self.parent.clone(),
            group: self.group.clone(),
            loop_key: self.loop_key.clone(),
            shifting: self.shifting,
            within: self.within.clone(),
        }
    }
}

/// A host's rows as they are flattened: each row declared, in order, with where it stands.
struct Listing<K: 'static> {
    mode: Mode,
    /// The box the commands its rows name are run from.
    from: Option<NodeId>,
    rows: Vec<Rc<Row<K>>>,
    /// The positions of the declarations holding the next one, the last the next one's own.
    path: Vec<usize>,
    at: Level<K>,
}

impl<K: RowKey> Listing<K> {
    fn new(mode: Mode, from: Option<NodeId>) -> Self {
        Self {
            mode,
            from,
            rows: Vec::new(),
            path: vec![0],
            at: Level {
                depth: 0,
                parent: None,
                group: None,
                loop_key: None,
                shifting: false,
                within: Within::nothing(),
            },
        }
    }

    fn list(&mut self, pieces: &[RowPiece<K>]) -> Result<(), Refused> {
        for piece in pieces {
            match piece {
                Piece::One(Declaration::Row(held)) => self.row(held)?,
                Piece::One(Declaration::ItemKey(key)) => self.at.loop_key = Some(key.clone()),
                Piece::Loop(items) => self.items(&items.get())?,
                Piece::Region { shifting, held } => self.region(*shifting, held)?,
            }
        }
        Ok(())
    }

    /// Lists what the markup of `rows` declares now where this stands.
    fn rows(&mut self, rows: &Rows<K>) -> Result<(), Refused> {
        let Some(written) = &rows.0 else {
            return Ok(());
        };
        let taken = written.taken();
        let within = self.at.within.inside(&taken);
        let outer = std::mem::replace(&mut self.at.within, within);
        self.list(taken.pieces()?)?;
        self.at.within = outer;
        Ok(())
    }

    fn items(&mut self, items: &[Leased<RowBlock<K>>]) -> Result<(), Refused> {
        let slot = self.take_slot();
        for item in items {
            let level = Level {
                loop_key: None,
                shifting: true,
                within: self.at.within.inside(item),
                ..self.at.clone()
            };
            self.nested(slot, Some(item.serial), level, |listing| {
                listing.list(item.pieces()?)
            })?;
        }
        Ok(())
    }

    /// Lists what `held` holds one level inside a declaration of its own, whose rows' places change from one listing to the next where `shifting`.
    fn region(&mut self, shifting: bool, held: &Region<Declaration<K>>) -> Result<(), Refused> {
        let slot = self.take_slot();
        let taken = held.taken();
        let level = Level {
            shifting: self.at.shifting || shifting,
            within: self.at.within.inside(&taken),
            ..self.at.clone()
        };
        self.at.loop_key =
            self.nested(slot, None, level, |listing| listing.list(taken.pieces()?))?;
        Ok(())
    }

    fn take_slot(&mut self) -> usize {
        let next = self
            .path
            .last_mut()
            .expect("a sink always stands at a level");
        let slot = *next;
        *next += 1;
        slot
    }

    fn place_of(&self, slot: usize) -> Vec<usize> {
        let mut path = self.path.clone();
        *path.last_mut().expect("a sink always stands at a level") = slot;
        path
    }

    /// Runs `body` one level inside the declaration at `slot`, the item of it numbered `index` for a loop, standing at `level`, and answers the loop key `body` left untaken.
    fn nested(
        &mut self,
        slot: usize,
        index: Option<usize>,
        level: Level<K>,
        body: impl FnOnce(&mut Self) -> Result<(), Refused>,
    ) -> Result<Option<K>, Refused> {
        let depth = self.path.len();
        self.path[depth - 1] = slot;
        self.path.extend(index);
        self.path.push(0);
        let outer = mem::replace(&mut self.at, level);
        let ran = body(self);
        let inner = mem::replace(&mut self.at, outer);
        self.path.truncate(depth);
        self.path[depth - 1] = slot + 1;
        ran.map(|()| inner.loop_key)
    }

    fn row(&mut self, held: &Rc<dyn HeldRow<K>>) -> Result<(), Refused> {
        let RowEntry {
            key,
            kind,
            text,
            keywords,
            disabled,
            list_only,
            command,
        } = held.entry();
        if command.is_some() && self.mode != Mode::Activating {
            return Err(Refused::new(format!(
                "the row \"{text}\" takes `command:`, which only a menu runs: a list, a select or a combobox chooses its rows"
            )));
        }
        let disabled = disabled || command.is_some_and(|command| !can_run(&command, self.from));
        let slot = self.take_slot();
        let id = match key {
            Some(key) => RowId::Keyed(key),
            None if kind == RowKind::Rule => RowId::At(self.place_of(slot)),
            None => match self.at.loop_key.take() {
                Some(key) => RowId::Keyed(key),
                None => RowId::At(self.place_of(slot)),
            },
        };
        self.check(&id, kind, &text, list_only)?;
        let level = match kind {
            RowKind::Branch => Level {
                depth: self.at.depth + 1,
                parent: Some(id.clone()),
                group: None,
                loop_key: None,
                ..self.at.clone()
            },
            _ => Level {
                group: Some(id.clone()),
                loop_key: None,
                ..self.at.clone()
            },
        };
        self.rows.push(Rc::new(Row {
            id,
            kind,
            depth: self.at.depth,
            parent: self.at.parent.clone(),
            group: self.at.group.clone(),
            text,
            keywords,
            disabled,
            held: Rc::clone(held),
            _within: self.at.within.clone(),
        }));
        if let Some(rows) = held.rows() {
            self.nested(slot, None, level, |listing| listing.rows(rows))?;
        }
        Ok(())
    }

    /// Refuses a row its host cannot hold, in words for the markup's author.
    fn check(
        &self,
        id: &RowId<K>,
        kind: RowKind,
        text: &str,
        list_only: Option<ListOnly>,
    ) -> Result<(), Refused> {
        let refused = |why: String| Err(Refused::new(why));
        let unkeyed = matches!(id, RowId::At(_));
        match (self.mode, list_only) {
            (Mode::Choosing, _) | (_, None) | (Mode::Opening, Some(ListOnly::Action)) => {}
            (Mode::Opening, Some(prop)) => {
                return refused(format!(
                    "the row \"{text}\" takes `{}:`, which a `list` set in a `trigger` slot refuses: each of its rows opens what the trigger opens, so none goes anywhere",
                    prop.prop()
                ));
            }
            (Mode::Picking | Mode::Activating, Some(prop)) => {
                return refused(format!(
                    "the row \"{text}\" takes `{}:`, which only a `list` draws: a menu runs its rows, and a select or a combobox picks them, through the control that keeps the keyboard",
                    prop.prop()
                ));
            }
        }
        match (self.mode, kind) {
            (Mode::Choosing | Mode::Opening | Mode::Picking, RowKind::Branch) => refused(format!(
                "the `submenu` \"{text}\" stands in a list or a select, whose rows are chosen rather than opened: a `submenu` belongs in a `menu` or a `context_menu`"
            )),
            (Mode::Choosing | Mode::Opening | Mode::Picking, RowKind::Item) if unkeyed => {
                refused(format!(
                    "the row \"{text}\" of a list or a select has no key, which is what choosing it holds: write `key:` on it, or `key` after the source of the loop it is in"
                ))
            }
            (_, RowKind::Heading) if self.at.group.is_some() => refused(format!(
                "the `group` \"{text}\" stands inside another group, which holds rows rather than groups: write it beside that group"
            )),
            (_, kind) if unkeyed && kind.is_stop() && self.at.shifting => refused(format!(
                "the row \"{text}\" stands under an `if`, a `match` or a loop, where its place can change, so it needs a key of its own: write `key:` on it"
            )),
            _ => Ok(()),
        }
    }

    fn finish(self) -> Result<RowCollection<K>, Refused> {
        let mut seen = HashMap::with_capacity(self.rows.len());
        for row in &self.rows {
            if let Some(first) = seen.insert(&row.id, &row.text) {
                return Err(Refused::new(format!(
                    "the rows \"{first}\" and \"{}\" share one key, which names one row: give each its own",
                    row.text
                )));
            }
        }
        Ok(Collection::new(self.rows))
    }
}

/// What a host's rows are declared into: each thing its markup writes, in order.
pub struct RowsSink<K: 'static>(Vec<RowPiece<K>>);

impl<K: RowKey> RowsSink<K> {
    /// What `body` writes into a sink of its own.
    fn declared(
        body: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Vec<RowPiece<K>>, LayoutError> {
        let mut sink = Self(Vec::new());
        body(&mut sink)?;
        Ok(sink.0)
    }
}

impl<K: RowKey, P: RowDecl<K>, M: RowMade> MarkupCall<P, M> for RowsSink<K> {
    /// Declares the row `props` describe, kept with `build` to build it when it is shown.
    fn call(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<M, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        let row = Rc::new(Declared { props, build });
        self.0.push(Piece::One(Declaration::Row(row)));
        Ok(())
    }
}

impl<K: RowKey> MarkupEach<K> for RowsSink<K> {
    type Row = Self;

    /// Declares the rows `row` describes for each item `source` reads, the row it declares first that gives itself no key named by the item's `key`. The rows are listed, not laid out, so `gap` has nothing to space.
    fn each<T: RowItem>(
        &mut self,
        source: impl RowSource<T>,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut Self, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        _gap: f32,
    ) -> Result<(), LayoutError> {
        self.0.push(Piece::each(source, key, move |item, key| {
            Self::declared(|sink| {
                sink.0.push(Piece::One(Declaration::ItemKey(key)));
                row(sink, item)
            })
        }));
        Ok(())
    }
}

impl<K: RowKey> MarkupFlow for RowsSink<K> {
    type Branch = BranchRows<K>;

    /// Declares the rows of the branch taken, each of which gives itself a key ([`NamedRow`]), since the branch shifts what stands before the rows after it; a group's rows are held to the same as they are listed.
    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut BranchRows<K>, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.push(Piece::region(
            |_| true,
            source,
            move |value| BranchRows::declared(|branch| body(branch, value)),
        ));
        Ok(())
    }

    /// Declares the rows `body` writes for every item as it reads now. Where `source` reads state, the places of those rows can change, so a row the cursor stops on there needs a key of its own.
    fn repeat<Run: Hash + 'static>(
        &mut self,
        source: impl Fn() -> Run + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.push(Piece::region(
            |reads| reads,
            move || (source(), ()),
            move |_| Self::declared(&body),
        ));
        Ok(())
    }
}

/// What a branch of an `if` or a `match` in a host's markup declares its rows into: the host's [`RowsSink`], taking only the rows that need no place to be named by ([`NamedRow`]).
pub struct BranchRows<K: 'static>(RowsSink<K>);

impl<K: RowKey> BranchRows<K> {
    /// What `body` writes into a branch of its own.
    fn declared(
        body: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Vec<RowPiece<K>>, LayoutError> {
        let mut branch = Self(RowsSink(Vec::new()));
        body(&mut branch)?;
        Ok(branch.0.0)
    }
}

impl<K: RowKey, P: NamedRow<K>, M: RowMade> MarkupCall<P, M> for BranchRows<K> {
    /// Declares the row `props` describe, as the host's sink does.
    fn call(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<M, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.call(props, build)
    }
}

impl<K: RowKey> MarkupEach<K> for BranchRows<K> {
    type Row = RowsSink<K>;

    /// Declares a loop's rows as the host's sink does: the loop's `key` names them, wherever the loop stands.
    fn each<T: RowItem>(
        &mut self,
        source: impl RowSource<T>,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut RowsSink<K>, ReadSignal<T>) -> Result<(), LayoutError> + 'static,
        gap: f32,
    ) -> Result<(), LayoutError> {
        self.0.each(source, key, row, gap)
    }
}

impl<K: RowKey> MarkupFlow for BranchRows<K> {
    type Branch = Self;

    fn branch<Which: Hash + 'static, Value: RowItem>(
        &mut self,
        source: impl Fn() -> (Which, Value) + 'static,
        body: impl Fn(&mut Self, ReadSignal<Value>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.branch(source, body)
    }

    /// Declares a loop's rows written without a `key` inside a branch, where each of them gives itself one as the branch's own rows do.
    fn repeat<Run: Hash + 'static>(
        &mut self,
        source: impl Fn() -> Run + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0
            .branch(move || (source(), ()), move |branch, _| body(branch))
    }
}

impl<K: RowKey> RowCollection<K> {
    /// The position of each row among its siblings, as [`ShownRow::position`] says it.
    fn positions(&self) -> Vec<Option<(usize, usize)>> {
        let mut counts: HashMap<_, usize> = HashMap::new();
        let before: Vec<Option<usize>> = self
            .iter()
            .map(|row| {
                row.kind.is_stop().then(|| {
                    let count = counts.entry(row.siblings()).or_default();
                    *count += 1;
                    *count
                })
            })
            .collect();
        self.iter()
            .zip(before)
            .map(|(row, at)| Some((at?, counts[&row.siblings()])))
            .collect()
    }

    /// Whether the rule at `index` is drawn: only between rows the cursor stops on among the rows of its submenu, never before the first of them nor after the last, and one where several would stand together, the last of them. `false` for anything but a rule.
    pub(crate) fn is_rule_shown(&self, index: usize) -> bool {
        let Some(rule) = self.get(index).filter(|row| row.kind == RowKind::Rule) else {
            return false;
        };
        let sibling = |other: &&Rc<Row<K>>| other.parent == rule.parent;
        let row_before = self[..index]
            .iter()
            .filter(sibling)
            .any(|other| other.kind.is_stop());
        let next = self[index + 1..]
            .iter()
            .filter(sibling)
            .find(|other| other.kind.is_stop() || other.kind == RowKind::Rule);
        row_before && next.is_some_and(|other| other.kind.is_stop())
    }

    /// The rows the cursor stops on that `query` finds, at any depth, in order: by their label, a keyword, or the heading of a group they are in, each with the labels of the submenus it is inside, for a view listing every match at once.
    pub(crate) fn search(&self, query: &str) -> Vec<Found> {
        let at: HashMap<&RowId<K>, &Rc<Row<K>>> = self.iter().map(|row| (&row.id, row)).collect();
        let chain = |first: Option<&RowId<K>>, next: fn(&Row<K>) -> Option<&RowId<K>>| {
            let mut texts = Vec::new();
            let mut id = first;
            while let Some(row) = id.and_then(|id| at.get(id)) {
                texts.push(row.text.as_str());
                id = next(row);
            }
            texts
        };
        self.iter()
            .enumerate()
            .filter(|(_, row)| row.kind.is_stop())
            .filter_map(|(index, row)| {
                let headings = chain(row.group.as_ref(), |row| row.group.as_ref());
                let (rank, ranges) = search::find(query, &row.text, &row.keywords, headings)?;
                let mut path: Vec<String> = chain(row.parent.as_ref(), |row| row.parent.as_ref())
                    .into_iter()
                    .map(str::to_string)
                    .collect();
                path.reverse();
                Some(Found {
                    index,
                    rank,
                    ranges,
                    path,
                })
            })
            .collect()
    }

    /// These rows as a host shows them while its search holds `query`, or as one searched by nothing shows them, each in the group whose heading names it: a heading heads its own group, and a group with no label is none a reader hears.
    pub(crate) fn shown_for(&self, query: Option<Rc<str>>) -> Vec<ShownRow<K>> {
        let headings: HashMap<&RowId<K>, &str> = self
            .iter()
            .filter(|row| row.kind == RowKind::Heading && !row.text.is_empty())
            .map(|row| (&row.id, row.text.as_str()))
            .collect();
        let all = self.iter().filter(|row| row.kind.is_stop()).count();
        let mut stops = 0;
        self.iter()
            .zip(self.positions())
            .enumerate()
            .map(|(index, (row, position))| {
                let heading = match row.kind {
                    RowKind::Heading => Some(&row.id),
                    _ => row.group.as_ref(),
                };
                let group = heading.and_then(|id| {
                    let name = headings.get(id)?;
                    Some(RowGroup::new(id, *name))
                });
                stops += usize::from(row.kind.is_stop());
                ShownRow {
                    position_in_all: position.map(|_| (stops, all)),
                    row: Rc::clone(row),
                    query: query.clone(),
                    group,
                    position,
                    drawn: match row.kind {
                        RowKind::Item | RowKind::Branch => true,
                        RowKind::Heading => !row.text.is_empty(),
                        RowKind::Rule => self.is_rule_shown(index),
                    },
                }
            })
            .collect()
    }

    /// The rows a search that `found` them shows, in order: each row found, the heading of every group a row found stands in, and the rules at the top, which a host shows only where they divide the rows shown.
    pub(crate) fn found_view(&self, found: &[Found]) -> Self {
        let at: HashMap<&RowId<K>, &Rc<Row<K>>> = self.iter().map(|row| (&row.id, row)).collect();
        let hits: HashSet<&RowId<K>> = found.iter().map(|found| &self[found.index].id).collect();
        let mut headed = HashSet::new();
        for found in found {
            let mut group = self[found.index].group.as_ref();
            while let Some(heading) = group {
                headed.insert(heading.clone());
                group = at.get(heading).and_then(|row| row.group.as_ref());
            }
        }
        self.view(|row| match row.kind {
            RowKind::Item | RowKind::Branch => hits.contains(&row.id),
            RowKind::Heading => headed.contains(&row.id),
            RowKind::Rule => row.parent.is_none(),
        })
    }

    /// What [`found_view`](Self::found_view) shows, the best match first: the rows of a group by how well the query matched each, and the groups by the best row each holds, the rows in no group standing together as one more of them. What matched alike stays as declared, and the rules go between one group and the next for as long as there are any.
    pub(crate) fn ranked_view(&self, found: &[Found]) -> Self {
        type Standing = (Reverse<Rank>, usize);
        fn stand<Of: Hash + Eq>(best: &mut HashMap<Of, Standing>, of: Of, standing: Standing) {
            best.entry(of)
                .and_modify(|best| *best = standing.min(*best))
                .or_insert(standing);
        }
        let shown = self.found_view(found);
        let at: HashMap<&RowId<K>, &Rc<Row<K>>> = self.iter().map(|row| (&row.id, row)).collect();
        let over = |heading: Option<&RowId<K>>| {
            let mut headings: Vec<&RowId<K>> =
                std::iter::successors(heading.and_then(|id| at.get(id)), |row| {
                    at.get(row.group.as_ref()?)
                })
                .map(|row| &row.id)
                .collect();
            headings.reverse();
            headings
        };
        let (mut rows, mut groups, mut ungrouped) =
            (HashMap::new(), HashMap::new(), HashMap::new());
        for found in found {
            let row = &self[found.index];
            let standing = (Reverse(found.rank), found.index);
            rows.insert(&row.id, standing);
            stand(&mut ungrouped, row.group.as_ref(), standing);
            for heading in over(row.group.as_ref()) {
                stand(&mut groups, heading, standing);
            }
        }
        // A heading's place begins that of each row under it, so it sorts right before them.
        let place = |row: &Rc<Row<K>>| -> Option<Vec<Standing>> {
            let innermost = match row.kind {
                RowKind::Heading => Some(&row.id),
                RowKind::Rule => return None,
                RowKind::Item | RowKind::Branch => row.group.as_ref(),
            };
            let mut place: Vec<Standing> = over(innermost).iter().map(|id| groups[*id]).collect();
            if row.kind.is_stop() {
                place.extend([ungrouped[&row.group.as_ref()], rows[&row.id]]);
            }
            Some(place)
        };
        let mut placed: Vec<(Vec<Standing>, &Rc<Row<K>>)> = shown
            .iter()
            .filter_map(|row| Some((place(row)?, row)))
            .collect();
        placed.sort_by(|(one, _), (other, _)| one.cmp(other));
        let mut rules = shown.iter().filter(|row| row.kind == RowKind::Rule);
        let mut ranked: Vec<Rc<Row<K>>> = Vec::with_capacity(shown.len());
        for section in placed.chunk_by(|(one, _), (other, _)| one[0] == other[0]) {
            if !ranked.is_empty() {
                ranked.extend(rules.next().cloned());
            }
            ranked.extend(section.iter().map(|(_, row)| Rc::clone(row)));
        }
        Collection::new(ranked)
    }

    /// `shown`, the rows a host shows of these, followed by the row it offers for `typed`, the text typed into it with the spaces at its ends left out: named [`RowId::Query`] and drawn as `item`, which says that text. Offered only while `typed` holds more than spaces and none of these rows the cursor stops on is called exactly that.
    pub(crate) fn offering(&self, shown: Self, typed: &str, item: &ItemProps) -> Self {
        let typed = typed.trim();
        let named = self
            .iter()
            .any(|row| row.kind.is_stop() && row.text == typed);
        if typed.is_empty() || named {
            return shown;
        }
        let offered = Row {
            id: RowId::Query,
            kind: RowKind::Item,
            depth: 0,
            parent: None,
            group: None,
            text: item.label.get(),
            keywords: Vec::new(),
            disabled: false,
            held: Rc::new(Offered(item.clone())),
            _within: Within::nothing(),
        };
        let rows = shown.iter().cloned().chain([Rc::new(offered)]).collect();
        Collection::new(rows)
    }
}

fn item_entry<K, J: Clone + 'static>(props: &ItemProps<J>, key: Option<K>) -> RowEntry<K> {
    RowEntry {
        key,
        kind: RowKind::Item,
        text: props.label.get(),
        keywords: props.keywords.get(),
        disabled: props.disabled.get(),
        list_only: match (props.to.is_some(), props.action.is_handed()) {
            (true, _) => Some(ListOnly::To),
            (false, true) => Some(ListOnly::Action),
            (false, false) => None,
        },
        command: props.command.clone(),
    }
}

impl<K: RowKey> RowDecl<K> for ItemProps<K> {
    fn entry(&self) -> RowEntry<K> {
        item_entry(self, Some(self.key.clone()))
    }

    fn item(&self) -> Option<ItemProps> {
        Some(self.clone().unkeyed())
    }
}

impl<K: RowKey> NamedRow<K> for ItemProps<K> {}

impl<K: RowKey> RowDecl<K> for ItemProps<Unkeyed> {
    fn entry(&self) -> RowEntry<K> {
        item_entry(self, None)
    }

    fn item(&self) -> Option<ItemProps> {
        Some(self.clone())
    }
}

impl<T: RowKey> RowDecl<T> for OptionProps<T> {
    fn entry(&self) -> RowEntry<T> {
        RowEntry {
            key: Some(self.value.clone()),
            kind: RowKind::Item,
            text: self.label.get(),
            keywords: self.keywords.get(),
            disabled: self.disabled.get(),
            list_only: None,
            command: None,
        }
    }

    fn item(&self) -> Option<ItemProps> {
        let option = self.clone();
        let item = ItemProps::props()
            .label(option.label)
            .keywords(option.keywords)
            .disabled(option.disabled)
            .tone(option.tone)
            .maybe_detail(option.detail)
            .leading(option.leading)
            .build();
        Some(item)
    }
}

impl<T: RowKey> NamedRow<T> for OptionProps<T> {}

impl<K: RowKey> RowDecl<K> for GroupProps<K> {
    fn entry(&self) -> RowEntry<K> {
        RowEntry {
            key: None,
            kind: RowKind::Heading,
            text: self.label.as_ref().map(Reactive::get).unwrap_or_default(),
            keywords: Vec::new(),
            disabled: false,
            list_only: None,
            command: None,
        }
    }

    fn rows(&self) -> Option<&Rows<K>> {
        Some(&self.children)
    }

    fn item(&self) -> Option<ItemProps> {
        let label = self.label.unwrap_or_default();
        Some(ItemProps::props().label(label).size(self.size).build())
    }
}

impl<K: RowKey> NamedRow<K> for GroupProps<K> {}

fn submenu_entry<K: RowKey, N: Clone>(props: &SubmenuProps<K, N>, key: Option<K>) -> RowEntry<K> {
    RowEntry {
        key,
        kind: RowKind::Branch,
        text: props.label.get(),
        keywords: Vec::new(),
        disabled: props.disabled.get(),
        list_only: None,
        command: None,
    }
}

fn submenu_item<K: RowKey, N: Clone>(props: &SubmenuProps<K, N>) -> ItemProps {
    let submenu = props.clone();
    ItemProps::props()
        .label(submenu.label)
        .size(submenu.size)
        .disabled(submenu.disabled)
        .maybe_detail(submenu.detail)
        .leading(submenu.leading)
        .build()
}

impl<K: RowKey> RowDecl<K> for SubmenuProps<K, K> {
    fn entry(&self) -> RowEntry<K> {
        submenu_entry(self, Some(self.key.clone()))
    }

    fn rows(&self) -> Option<&Rows<K>> {
        Some(&self.children)
    }

    fn item(&self) -> Option<ItemProps> {
        Some(submenu_item(self))
    }
}

impl<K: RowKey> NamedRow<K> for SubmenuProps<K, K> {}

impl<K: RowKey> RowDecl<K> for SubmenuProps<K, Unkeyed> {
    fn entry(&self) -> RowEntry<K> {
        submenu_entry(self, None)
    }

    fn rows(&self) -> Option<&Rows<K>> {
        Some(&self.children)
    }

    fn item(&self) -> Option<ItemProps> {
        Some(submenu_item(self))
    }
}

impl<K: RowKey> RowDecl<K> for SeparatorProps {
    fn entry(&self) -> RowEntry<K> {
        RowEntry {
            key: None,
            kind: RowKind::Rule,
            text: String::new(),
            keywords: Vec::new(),
            disabled: false,
            list_only: None,
            command: None,
        }
    }
}

impl<K: RowKey> NamedRow<K> for SeparatorProps {}

#[cfg(test)]
#[path = "declared_rows.test.rs"]
mod tests;

#[cfg(test)]
#[path = "declared_rows.declare_cost.test.rs"]
mod declare_cost;

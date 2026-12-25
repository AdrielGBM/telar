//! [`Rows`], what a list, a select or a menu holds: rows declared rather than built, each saying from its own props what it is to its host — its key, its kind, its label and the words it is found by, whether it is disabled — and flattened, in the order the markup writes them, into the [`Collection`] the host walks, searches and builds only the shown rows of.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::mem;
use std::rc::Rc;

use telar::__markup::{Markup, MarkupCall, MarkupEach, MarkupFlow, reads_state};
use telar::{
    Children, Context, LayoutError, LayoutItem, Memo, Reactive, RowGroup, box_item, memo,
    owner_in_force, with_owner,
};

use crate::collections::list::list::{GroupProps, ItemProps};
use crate::controls::select::option::OptionProps;
use crate::layout::separator::separator::SeparatorProps;
use crate::overlays::menu::menu_panel::SubmenuProps;
use crate::shared::collection::{Collection, Entry, Mode};
use crate::shared::rows::RowKey;
use crate::shared::search::{self, Found};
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
    /// The place of a row given no key, as the positions of the declarations holding it, outermost first.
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

type Recipe<K> = dyn Fn(&mut RowsSink<K>) -> Result<(), LayoutError>;

/// The rows a list, a select or a menu holds, keyed by `K`: what their markup declares, kept to be run whenever the host lists its rows, and never built by being declared.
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
///     MarkupFlow::branch(rows, move || shown.get(), |rows| {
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
/// The markup runs under the owner it is written in, each time its host lists the rows, so a row's handler goes on once the menu listing it has closed. What the markup itself creates, a signal or an effect written among the rows, lives until that component goes and is made afresh with every listing: create it beside the markup and read it there.
pub struct Rows<K: 'static>(Option<Rc<Recipe<K>>>);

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

    /// Rows that run `recipe` each time their host lists them.
    fn from_recipe(recipe: impl Fn(&mut RowsSink<K>) -> Result<(), LayoutError> + 'static) -> Self {
        let written_in = owner_in_force();
        Self(Some(Rc::new(move |sink| {
            with_owner(written_in, || recipe(sink))
        })))
    }
}

/// The rows of a host, flattened in order: each row followed by those it holds.
pub(crate) type RowCollection<K> = Collection<Rc<Row<K>>>;

/// Why a host's rows could not be listed, as the markup's author is told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refused(Rc<str>);

impl From<Refused> for LayoutError {
    fn from(refused: Refused) -> Self {
        LayoutError::Engine(refused.0.to_string())
    }
}

impl<K: RowKey> FromIterator<Rows<K>> for Rows<K> {
    /// The rows of each in turn.
    fn from_iter<I: IntoIterator<Item = Self>>(rows: I) -> Self {
        let rows: Vec<Self> = rows.into_iter().collect();
        Self::from_recipe(move |sink| rows.iter().try_for_each(|rows| rows.run(sink)))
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

    fn run(&self, sink: &mut RowsSink<K>) -> Result<(), LayoutError> {
        match &self.0 {
            Some(recipe) => recipe(sink),
            None => Ok(()),
        }
    }

    /// The rows as their markup declares them now, flattened in order for a host that does with a committed row what `mode` says, refused where a row breaks a rule of that host: an `item` given no key in a host that chooses rows, a `submenu` there at all, an `item` with a `to` or an `action` anywhere but in a list, one with a `to` in a list set in a `trigger` slot, a row the cursor stops on given no key where its place can change, and two rows sharing a key.
    pub(crate) fn flatten(&self, mode: Mode) -> Result<RowCollection<K>, LayoutError> {
        let mut sink = RowsSink::new(mode);
        self.run(&mut sink)?;
        sink.finish()
    }

    /// The rows flattened for a host that does with a committed row what `mode` says, as a memo: flattened again whenever anything their markup read changes, an item's label, a loop's source or an `if`'s condition.
    pub(crate) fn declared(&self, mode: Mode) -> Memo<Result<RowCollection<K>, Refused>> {
        let rows = self.clone();
        memo(move || {
            rows.flatten(mode)
                .map_err(|LayoutError::Engine(why)| Refused(why.into()))
        })
    }
}

/// What a declared row was built from: its props and the component that builds them, kept to build the row whenever it is shown, or to be drawn by its host.
trait HeldRow<K> {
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
}

/// What a row its host builds as it is written, a rule, finds in force while it is built: it stands among the rows of a list, a select or a menu rather than between the parts of a page.
#[derive(Clone, Copy, Context)]
pub(crate) struct AmongRows;

impl<K: 'static> Row<K> {
    /// Builds the row from the props it was declared with, among its host's rows, for a row built as it is written, a rule: called each time it is shown. Nothing for a row its host draws.
    pub(crate) fn build(&self) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        let held = Rc::clone(&self.held);
        Children::new(move || Ok(held.build()?.into_iter().collect())).build_with(AmongRows)
    }

    /// What its host draws it as, for a row the host draws itself: see [`RowDecl::item`].
    pub(crate) fn item(&self) -> Option<ItemProps> {
        self.held.item()
    }
}

/// Equal only to itself: what builds a row cannot be compared, and each listing declares its rows anew.
impl<K> PartialEq for Row<K> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl<K: RowKey> Entry for Row<K> {
    type Key = RowId<K>;
    type Bound = K;

    fn key(&self) -> &RowId<K> {
        &self.id
    }

    fn text(&self) -> &str {
        &self.text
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

/// One row as a host shows it, with what its search held as it was shown: the rows a query finds are a view of their own, where a row may stand among other siblings and a rule may divide other rows than before, so a row shown for another query is built again.
#[derive(Clone, PartialEq)]
pub(crate) struct ShownRow<K: 'static> {
    pub(crate) row: Rc<Row<K>>,
    query: Option<Rc<str>>,
    group: Option<RowGroup>,
}

impl<K: RowKey> ShownRow<K> {
    /// The group a reader hears the row inside, named by its heading: `None` outside any group, and in a group with no label.
    pub(crate) fn group(&self) -> Option<RowGroup> {
        self.group.clone()
    }

    /// What the row is built under: its id, its declaration, so a row whose markup now says something else is built again from what it says, and the query it was shown for.
    pub(crate) fn key(&self) -> (RowId<K>, usize, Option<Rc<str>>) {
        (
            self.row.id.clone(),
            Rc::as_ptr(&self.row) as usize,
            self.query.clone(),
        )
    }
}

/// Where the next declaration lands.
#[derive(Clone)]
struct Level<K> {
    depth: usize,
    parent: Option<RowId<K>>,
    group: Option<RowId<K>>,
    /// The key of the loop item whose body this is, until a row of the body takes it.
    loop_key: Option<K>,
    /// Whether the places here can change from one listing to the next: under a loop, an `if` or a `match`.
    shifting: bool,
}

/// What a host's rows are declared into: each row its markup writes, flattened in order, with where it stands.
pub struct RowsSink<K: 'static> {
    mode: Mode,
    rows: Vec<Rc<Row<K>>>,
    /// The positions of the declarations holding the next one, the last the next one's own.
    path: Vec<usize>,
    at: Level<K>,
}

impl<K: RowKey> RowsSink<K> {
    fn new(mode: Mode) -> Self {
        Self {
            mode,
            rows: Vec::new(),
            path: vec![0],
            at: Level {
                depth: 0,
                parent: None,
                group: None,
                loop_key: None,
                shifting: false,
            },
        }
    }

    /// Runs `body` one level inside a declaration of its own, a branch or a loop written without a `key`, whose rows' places change from one listing to the next where `shifting`.
    fn region(
        &mut self,
        shifting: bool,
        body: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<(), LayoutError> {
        let slot = self.take_slot();
        let level = Level {
            shifting: self.at.shifting || shifting,
            ..self.at.clone()
        };
        self.at.loop_key = self.nested(slot, None, level, body)?;
        Ok(())
    }

    /// Runs `body` on these rows as a branch declares into them.
    fn in_branch<R>(&mut self, body: impl FnOnce(&mut BranchRows<K>) -> R) -> R {
        let emptied = Self {
            mode: self.mode,
            rows: Vec::new(),
            path: Vec::new(),
            at: self.at.clone(),
        };
        let mut branch = BranchRows(mem::replace(self, emptied));
        let ran = body(&mut branch);
        *self = branch.0;
        ran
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

    /// Runs `body` one level inside the declaration at `slot`, the `index`-th item of it for a loop, standing at `level`, and answers the loop key `body` left untaken.
    fn nested(
        &mut self,
        slot: usize,
        index: Option<usize>,
        level: Level<K>,
        body: impl FnOnce(&mut Self) -> Result<(), LayoutError>,
    ) -> Result<Option<K>, LayoutError> {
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

    fn declare<P: RowDecl<K>, M: RowMade>(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<M, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        let RowEntry {
            key,
            kind,
            text,
            keywords,
            disabled,
            list_only,
        } = props.entry();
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
        let held = props.rows().cloned();
        let level = match kind {
            RowKind::Branch => Level {
                depth: self.at.depth + 1,
                parent: Some(id.clone()),
                group: None,
                loop_key: None,
                shifting: self.at.shifting,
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
            held: Rc::new(Declared { props, build }),
        }));
        if let Some(rows) = held {
            self.nested(slot, None, level, |sink| rows.run(sink))?;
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
    ) -> Result<(), LayoutError> {
        let refused = |why: String| Err(LayoutError::Engine(why));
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

    fn finish(self) -> Result<RowCollection<K>, LayoutError> {
        let mut seen = HashMap::with_capacity(self.rows.len());
        for row in &self.rows {
            if let Some(first) = seen.insert(&row.id, &row.text) {
                return Err(LayoutError::Engine(format!(
                    "the rows \"{first}\" and \"{}\" share one key, which names one row: give each its own",
                    row.text
                )));
            }
        }
        Ok(Collection::new(Rc::new(self.rows)))
    }
}

impl<K: RowKey, P: RowDecl<K>, M: RowMade> MarkupCall<P, M> for RowsSink<K> {
    /// Declares the row `props` describe, kept with `build` to build it when it is shown.
    fn call(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<M, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.declare(props, build)
    }
}

impl<K: RowKey> MarkupEach<K> for RowsSink<K> {
    type Row = Self;

    /// Declares the rows `row` describes for each item `source` reads, the row it declares first that gives itself no key named by the item's `key`. The rows are listed, not laid out, so `gap` has nothing to space.
    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
        _gap: f32,
    ) -> Result<(), LayoutError> {
        let slot = self.take_slot();
        for (index, item) in source().into_iter().enumerate() {
            let level = Level {
                loop_key: Some(key(&item)),
                shifting: true,
                ..self.at.clone()
            };
            self.nested(slot, Some(index), level, |sink| row(sink, item))?;
        }
        Ok(())
    }
}

impl<K: RowKey> MarkupFlow for RowsSink<K> {
    type Branch = BranchRows<K>;

    /// Declares the rows the branch taken writes as it reads now; the host lists its rows again when what it read changes. The branch shifts what stands before the rows after it, so each row there gives itself a key ([`NamedRow`]), and a group's rows are held to the same as they are listed.
    fn branch<Key: Hash + Clone + 'static>(
        &mut self,
        _source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut BranchRows<K>) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.region(true, |sink| sink.in_branch(|branch| body(branch)))
    }

    /// Declares the rows `body` writes for every item as it reads now; the host lists its rows again when what it read changes. Where `source` reads state, the places of those rows can change, so a row the cursor stops on there needs a key of its own.
    fn repeat<Key: Hash + Clone + 'static>(
        &mut self,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.region(reads_state(&source).1, |sink| body(sink))
    }

    /// Declares the rows `arm` writes for the value `source` reads now, as a branch does.
    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        _key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut BranchRows<K>, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        let value = source();
        self.region(true, |sink| sink.in_branch(|branch| arm(branch, value)))
    }
}

/// What a branch of an `if` or a `match` in a host's markup declares its rows into: the host's [`RowsSink`], taking only the rows that need no place to be named by ([`NamedRow`]).
pub struct BranchRows<K: 'static>(RowsSink<K>);

impl<K: RowKey, P: NamedRow<K>, M: RowMade> MarkupCall<P, M> for BranchRows<K> {
    /// Declares the row `props` describe, as the host's sink does.
    fn call(
        &mut self,
        props: P,
        build: impl Fn(P) -> Result<M, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.declare(props, build)
    }
}

impl<K: RowKey> MarkupEach<K> for BranchRows<K> {
    type Row = RowsSink<K>;

    /// Declares a loop's rows as the host's sink does: the loop's `key` names them, wherever the loop stands.
    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut RowsSink<K>, T) -> Result<(), LayoutError> + 'static,
        gap: f32,
    ) -> Result<(), LayoutError> {
        self.0.each(source, key, row, gap)
    }
}

impl<K: RowKey> MarkupFlow for BranchRows<K> {
    type Branch = Self;

    fn branch<Key: Hash + Clone + 'static>(
        &mut self,
        source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.branch(source, body)
    }

    /// Declares a loop's rows written without a `key` inside a branch, where each of them gives itself one as the branch's own rows do.
    fn repeat<Key: Hash + Clone + 'static>(
        &mut self,
        _source: impl Fn() -> Key + 'static,
        body: impl Fn(&mut Self) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0
            .region(true, |sink| sink.in_branch(|branch| body(branch)))
    }

    fn choose<T: 'static, Key: Hash + 'static>(
        &mut self,
        source: impl Fn() -> T + 'static,
        key: impl Fn(&T) -> Key + 'static,
        arm: impl Fn(&mut Self, T) -> Result<(), LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.0.choose(source, key, arm)
    }
}

impl<K: RowKey> RowCollection<K> {
    /// The position of the row at `index` among its siblings, those of its submenu and its group the cursor stops on, from 1, and how many they are: what a reader hears of where it stands. `None` for a heading or a rule.
    pub(crate) fn set_position(&self, index: usize) -> Option<(usize, usize)> {
        let row = self.get(index)?;
        if !row.kind.is_stop() {
            return None;
        }
        let sibling = |other: &Rc<Row<K>>| {
            other.kind.is_stop() && other.parent == row.parent && other.group == row.group
        };
        let before = self[..index].iter().filter(|other| sibling(other)).count();
        let all = self.iter().filter(|other| sibling(other)).count();
        Some((before + 1, all))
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
                let ranges = search::find(query, &row.text, &row.keywords, headings)?;
                let mut path: Vec<String> = chain(row.parent.as_ref(), |row| row.parent.as_ref())
                    .into_iter()
                    .map(str::to_string)
                    .collect();
                path.reverse();
                Some(Found {
                    index,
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
        self.iter()
            .map(|row| {
                let heading = match row.kind {
                    RowKind::Heading => Some(&row.id),
                    _ => row.group.as_ref(),
                };
                let group = heading.and_then(|id| {
                    let name = headings.get(id)?;
                    Some(RowGroup::new(id, *name))
                });
                ShownRow {
                    row: Rc::clone(row),
                    query: query.clone(),
                    group,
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

    /// `shown`, the rows a host shows of these, followed by the row it offers for `typed`, the text typed into it with the spaces at its ends left out: named [`RowId::Query`] and drawn as `item` makes it of that text. Offered only while `typed` holds more than spaces and none of these rows the cursor stops on is called exactly that.
    pub(crate) fn offering(
        &self,
        shown: Self,
        typed: &str,
        item: impl FnOnce(&str) -> ItemProps,
    ) -> Self {
        let typed = typed.trim();
        let named = self
            .iter()
            .any(|row| row.kind.is_stop() && row.text == typed);
        if typed.is_empty() || named {
            return shown;
        }
        let item = item(typed);
        let offered = Row {
            id: RowId::Query,
            kind: RowKind::Item,
            depth: 0,
            parent: None,
            group: None,
            text: item.label.get(),
            keywords: Vec::new(),
            disabled: false,
            held: Rc::new(Offered(item)),
        };
        let rows = shown.iter().cloned().chain([Rc::new(offered)]).collect();
        Collection::new(Rc::new(rows))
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
        }
    }

    fn rows(&self) -> Option<&Rows<K>> {
        Some(&self.children)
    }

    fn item(&self) -> Option<ItemProps> {
        let label = self.label.clone().unwrap_or_default();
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

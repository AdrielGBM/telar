//! [`VirtualList`]: a reactive list that builds only the rows inside its viewport, plus an overscan band.

use layout_core::{LayoutError, LayoutStyle, NodeId, Occupancy};
use motion_core::Tween;
use platform_core::Event;
use reactive_core::{
    LentRows, Memo, ReadSignal, RowSource, RwSignal, after_settle, batch, effect, memo, on_cleanup,
    signal, untrack,
};
use renderer_core::Role;
use rustc_hash::FxHashMap;
use services_core::ClipboardContent;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::marker::PhantomData;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use ui_tree::{Component, EventResult, RenderNode};

use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{
    layout_signal, set_height_share, use_laid_out_surface_size, use_surface_size,
};
use crate::focus;
use crate::folds::{Change, Folds};
use crate::height_index::{HeightIndex, RowHeights};
use crate::keyed_values::{KeyedValues, RowItem};
use crate::layout_item::{ClippedItem, LayoutItem};
use crate::link::{PageAnchorRegistration, register_page_anchor};
use crate::presence::Departure;
use crate::reactive_list::{Churn, ReactiveList};
use crate::row_keys::{Occurrences, hash_key};
use crate::scroll_area::ScrollViewport;
use crate::scroll_viewports::scroll_viewports_of;

mod going;

use going::{Asked, Going};
pub use going::{RowAlign, Sought};

/// How far the view may stand above the list and still be read as at its top: what a document rounding its offset leaves.
const TOP_EDGE_SLACK: f32 = 1.0;

/// How far, as a fraction of the current estimate, the mean of the measured rows has to move before the unbuilt rows are re-estimated.
const ESTIMATE_TOLERANCE: f32 = 0.01;

/// How the rows a keyed [`VirtualList`] gains or loses next to each other come and go: the children of a tree's branch as it opens or shuts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunMotion {
    /// At once, as rows scrolled into or out of view do.
    Instant,
    /// Each run opens from no height to the height it takes over the tween and shuts back to none, cut off past the share shown, while the rows after it move along; a run turning back before it has played does so from where it got to. Only a run whose top is on screen plays, and only as far as the view's bottom edge, and a change taller than the view comes at once, as everything does while animations play instantly. A row shutting takes no pointer and is told to no reader.
    Unfold(Tween),
}

impl RunMotion {
    fn folds(self) -> Option<Rc<Folds>> {
        match self {
            Self::Instant => None,
            Self::Unfold(tween) => Some(Folds::new(tween)),
        }
    }
}

/// One row of a virtualized list, or the space standing in for the rows that were not built.
#[derive(Clone)]
enum Slot<Item> {
    /// A run of skipped rows as a single box of their combined height. Keeping the scrollable content the full height is what makes the scrollbar and the wheel behave as if every row were there — which, as far as the user is concerned, they are.
    Gap { height: f32 },
    /// The row `key` names, standing at index `at`.
    Row { at: usize, key: u64, item: Item },
}

/// The group a row of a [`VirtualList`] stands in: rows next to each other in one group are held in a box of their own, which a reader hears as a group called by its name around them, however few of them are built, and a group none of whose rows is built is no box at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowGroup {
    key: u64,
    name: Arc<str>,
    role: Role,
}

impl RowGroup {
    /// The group `key` tells apart from the others, which a reader hears called `name`.
    pub fn new(key: impl Hash, name: impl Into<Arc<str>>) -> Self {
        Self {
            key: hash_key(&key),
            name: name.into(),
            role: Role::NamedGroup,
        }
    }

    /// The same group among the rows of a grid, which a reader hears as a group of the grid's rows called by its name rather than as a group of controls.
    pub fn of_grid_rows(self) -> Self {
        Self {
            role: Role::RowGroup,
            ..self
        }
    }
}

/// What a virtualized list holds directly: a row or a spacer, or the box of one run of a group's rows, named by the key its slots are held under.
enum Placed<Item> {
    Slot(Slot<Item>),
    Group { key: u64, group: RowGroup },
}

/// The rows and spacers each group box holds now, by the key of its run.
type GroupSlots<Item> = Vec<(u64, Vec<Slot<Item>>)>;

/// The keys of a list's rows, hashed: in order, and where each one stands, worked out the first time it is asked.
#[derive(Default)]
pub(crate) struct Keys {
    order: Vec<u64>,
    places: OnceCell<FxHashMap<u64, usize>>,
}

impl Keys {
    /// `keys` in the order given, one that repeats told apart by how many came before it, so every row has a key of its own.
    fn new(keys: impl Iterator<Item = u64>) -> Self {
        let mut occurrences = Occurrences::new();
        Self {
            order: keys.map(|key| occurrences.identify(key)).collect(),
            places: OnceCell::new(),
        }
    }

    /// The key of each row, in order.
    pub(crate) fn order(&self) -> &[u64] {
        &self.order
    }

    /// `old` itself while `keys` are its own, as after an edit that leaves every row where it was, or else new ones.
    fn following(old: &Rc<Self>, keys: Vec<u64>) -> Rc<Self> {
        match old.order == keys {
            true => Rc::clone(old),
            false => Rc::new(Self::new(keys.into_iter())),
        }
    }

    fn places(&self) -> &FxHashMap<u64, usize> {
        self.places.get_or_init(|| {
            let places = self.order.iter().enumerate();
            places.map(|(at, key)| (*key, at)).collect()
        })
    }

    /// Where the row `key` names stands, while the list has it.
    pub(crate) fn place(&self, key: u64) -> Option<usize> {
        self.places().get(&key).copied()
    }

    /// Where the row at each place among `new` stood among these, `None` for one that was not here.
    fn standing_before<'a>(&'a self, new: &'a Keys) -> impl Fn(usize) -> Option<usize> + 'a {
        let (old_end, new_end) = (self.order.len(), new.order.len());
        let (before, after) = unchanged_ends(&self.order, &new.order);
        let only_added = before + after == old_end;
        move |at| match at {
            _ if at < before => Some(at),
            _ if at >= new_end - after => Some(old_end - (new_end - at)),
            _ if only_added => None,
            _ => self.place(new.order[at]),
        }
    }

    fn holds(&self, key: u64) -> bool {
        self.places().contains_key(&key)
    }

    /// Where each row that is in both these keys and `new`, at the same rank among the rows that are, stood and stands: every one of them unless rows were put in another order.
    fn in_rank<'a>(&'a self, new: &'a Keys) -> impl Iterator<Item = (usize, usize)> + 'a {
        let (old_end, new_end) = (self.order.len(), new.order.len());
        let (before, after) = unchanged_ends(&self.order, &new.order);
        let left = (before..old_end - after).filter(|&at| new.holds(self.order[at]));
        let right = (before..new_end - after).filter(|&at| self.holds(new.order[at]));
        let between = left.zip(right);
        let between = between.filter(|&(was, now)| self.order[was] == new.order[now]);
        (0..before).map(|at| (at, at)).chain(between).chain(
            (0..after)
                .rev()
                .map(move |from| (old_end - 1 - from, new_end - 1 - from)),
        )
    }
}

/// How many keys `old` and `new` start with alike, and how many more they end with alike.
fn unchanged_ends(old: &[u64], new: &[u64]) -> (usize, usize) {
    let before = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let rest = old[before..].iter().rev().zip(new[before..].iter().rev());
    (before, rest.take_while(|(a, b)| a == b).count())
}

/// The keys of the rows a list holds and of the runs of its groups, which a row built or no longer built is looked up in to tell whether its item came into the list or was taken out, or the window only moved.
#[derive(Default)]
struct Present {
    rows: Rc<Keys>,
    groups: HashSet<u64>,
}

/// Where the items a source lends stand: the key of each, and the run of a group it is in, rows next to each other in one group making one run, held in one box.
#[derive(Default)]
struct Standing {
    present: Rc<Present>,
    runs: Vec<Option<usize>>,
    groups: Vec<(u64, RowGroup)>,
}

impl Standing {
    /// `items`, following those whose keys were `old`, each with the key `key` gives it and in the group `group` says, the runs keyed by their group, its name and how many runs of that group come before, so a group a foreign row splits makes boxes of their own.
    fn of<Item>(
        items: &[Item],
        old: &Rc<Keys>,
        group: impl Fn(&Item) -> Option<RowGroup>,
        key: impl Fn(usize, &Item) -> u64,
    ) -> Self {
        let keys = items.iter().enumerate().map(|(at, item)| key(at, item));
        let keys = Keys::following(old, keys.collect());
        let mut runs = Vec::with_capacity(items.len());
        let mut groups: Vec<(u64, RowGroup)> = Vec::new();
        let mut seen: HashMap<u64, usize> = HashMap::new();
        let mut previous: Option<RowGroup> = None;
        for item in items {
            let current = group(item);
            match &current {
                Some(now) if previous.as_ref() == Some(now) => runs.push(Some(groups.len() - 1)),
                Some(now) => {
                    let before = seen.entry(now.key).or_default();
                    groups.push((hash_key(&(now.key, &now.name, *before)), now.clone()));
                    *before += 1;
                    runs.push(Some(groups.len() - 1));
                }
                None => runs.push(None),
            }
            previous = current;
        }
        let present = Rc::new(Present {
            rows: keys,
            groups: groups.iter().map(|(key, _)| *key).collect(),
        });
        Self {
            present,
            runs,
            groups,
        }
    }
}

/// The items a source last lent, and where they stand.
struct Stored<Item> {
    items: Rc<Vec<Item>>,
    standing: Standing,
}

impl<Item> Default for Stored<Item> {
    fn default() -> Self {
        Self {
            items: Rc::default(),
            standing: Standing::default(),
        }
    }
}

impl<Item: RowItem> Stored<Item> {
    /// Takes up what `lent` holds, which stands as `standing` says: the same items where they are shared, else copying only those that differ from the ones held under their keys.
    fn follow(&mut self, lent: LentRows<'_, Item>, standing: Standing) {
        let old = std::mem::replace(&mut self.standing, standing);
        if let LentRows::Shared(items) = lent {
            self.items = Rc::clone(items);
            return;
        }
        let (old, new) = (&old.present.rows, &self.standing.present.rows);
        if Rc::ptr_eq(old, new) && self.items.len() == lent.len() {
            for (held, item) in Rc::make_mut(&mut self.items).iter_mut().zip(&*lent) {
                if held != item {
                    *held = item.clone();
                }
            }
            return;
        }
        let held = std::mem::take(Rc::make_mut(&mut self.items));
        let mut held: Vec<Option<Item>> = held.into_iter().map(Some).collect();
        let stood = old.standing_before(new);
        let items = lent.iter().enumerate().map(|(at, item)| {
            stood(at)
                .and_then(|was| held[was].take())
                .filter(|held| held == item)
                .unwrap_or_else(|| item.clone())
        });
        self.items = Rc::new(items.collect());
    }
}

impl<Item> Stored<Item> {
    /// `slots` as the list holds them: the rows of one run of a group, with the spacers between them, held in that run's box, which `boxes` is told the slots of; every other slot held directly.
    fn placed(&self, slots: Vec<Slot<Item>>, boxes: &mut GroupSlots<Item>) -> Vec<Placed<Item>> {
        let mut placed = Vec::with_capacity(slots.len());
        let mut open: Option<(usize, Vec<Slot<Item>>)> = None;
        let mut between: Option<Slot<Item>> = None;
        let mut close = |open: &mut Option<(usize, Vec<Slot<Item>>)>,
                         placed: &mut Vec<Placed<Item>>| {
            if let Some((run, slots)) = open.take() {
                let (key, group) = self.standing.groups[run].clone();
                boxes.push((key, slots));
                placed.push(Placed::Group { key, group });
            }
        };
        for slot in slots {
            let run = match &slot {
                Slot::Gap { .. } if open.is_some() => {
                    between = Some(slot);
                    continue;
                }
                Slot::Gap { .. } => None,
                Slot::Row { at, .. } => self.standing.runs[*at],
            };
            match (&mut open, run) {
                (Some((held, slots)), Some(run)) if *held == run => {
                    slots.extend(between.take());
                    slots.push(slot);
                }
                (_, run) => {
                    close(&mut open, &mut placed);
                    placed.extend(between.take().map(Placed::Slot));
                    match run {
                        Some(run) => open = Some((run, vec![slot])),
                        None => placed.push(Placed::Slot(slot)),
                    }
                }
            }
        }
        close(&mut open, &mut placed);
        placed.extend(between.map(Placed::Slot));
        placed
    }
}

/// A keyed list that builds only the rows currently on screen.
///
/// [`ReactiveList`] builds every item it is given, which is right until the list is long: a wallpaper grid or a full application list pays for thousands of widgets to show a dozen. This builds the visible window plus a little overscan and represents the rest as spacer boxes, so the content keeps its true height and the scrollbar keeps telling the truth. The visible window is what its own scroll shows, cut by every scroll around that one and by the surface, so a list with no height of its own in a page that scrolls builds only the rows the page shows.
///
/// How tall its rows stand, and where, is what `rows` says, the list's handle: every one the same height, or each its own ([`VirtualRows::fixed`], [`VirtualRows::measured`]). A clone of the handle kept outside the list answers where any row stands, built or not, and brings one into view.
///
/// There are two kinds of row identity, as for [`ReactiveList`]: `new` and `grouped` key each row on its item, so a row goes wherever its item does, and `positional` on its index, so a row stays put while the items under it move. Either way a row is built from a signal of its item and one of its place, and follows whatever the item under its key or at its index now says and wherever it now stands: a row that stays in the window as others come, go and move around it is the same row, with the focus and whatever else it holds.
///
/// A row whose item came into the list or was taken out of it plays the entrance or the exit its boxes declare, while a row only scrolled into or out of the window comes and goes at once. A keyed list built with [`RunMotion::Unfold`] also opens each run of rows it gains next to each other from no height, and shuts each run it loses back to none, the rows after it moving along.
///
/// `source` still returns every item, but runs only when what it reads changes: every constructor keeps the list it last returned, and a scroll or a moved cursor cuts the new window from that, cloning just the rows it builds — which, with the comparison that tells a row whose item changed, is why the items must be [`RowItem`]s. Producing a `Vec` of plain data is cheap next to what this defers: constructing widgets, decoding images, laying out text.
///
/// The row holding the focus, and the one on each side of it, stay built wherever the view is scrolled, so typing goes on reaching it and Tab goes on to its neighbors; any other row that has to exist is kept built with [`VirtualRows::keep_built`].
pub struct VirtualList {
    list: ReactiveList,
}

impl VirtualList {
    /// A list of the items `source` returns, each a row under the key `key` gives it, building the rows on screen and `overscan` px more beyond each edge.
    ///
    /// `rows` is the list's handle onto where its rows stand and its viewport: make it before building the list, keep a clone wherever a row has to be brought into view, and give each handle to one list only. Rows are stacked as they come, each found by the heights of those before it, so a `container_style` that puts anything between them or lays them out any way but as a column is refused ([`LayoutError::Idle`]): spacing belongs inside the row, as its padding. `build` constructs one row from a signal of its place among all of them and one of its item: a row that says where it stands reads the first.
    ///
    /// Until the viewport is laid out it builds the rows a surface's height of it would show, and every row only where the surface's size is not known either.
    pub fn new<Item, Key, S, K, B>(
        container_style: LayoutStyle,
        rows: VirtualRows<Key>,
        overscan: f32,
        source: S,
        key: K,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Key: Hash + 'static,
        Item: RowItem,
        S: RowSource<Item>,
        K: Fn(&Item) -> Key + 'static,
        B: Fn(ReadSignal<usize>, ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError>
            + 'static,
    {
        Self::grouped(
            container_style,
            rows,
            overscan,
            source,
            key,
            |_| None,
            RunMotion::Instant,
            build,
        )
    }

    /// [`new`](Self::new), with each run of rows `group` puts in one [`RowGroup`] held in a box a reader hears as that group, around the rows of it that are built: the rows stack in it as they do in the list, so where each row stands is unchanged. A row that moves to another group is built again there. The runs of rows the list gains or loses come and go as `motion` says; a row opening or shutting is measured at its whole height.
    #[allow(clippy::too_many_arguments)]
    pub fn grouped<Item, Key, S, K, G, B>(
        container_style: LayoutStyle,
        rows: VirtualRows<Key>,
        overscan: f32,
        source: S,
        key: K,
        group: G,
        motion: RunMotion,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Key: Hash + 'static,
        Item: RowItem,
        S: RowSource<Item>,
        K: Fn(&Item) -> Key + 'static,
        G: Fn(&Item) -> Option<RowGroup> + 'static,
        B: Fn(ReadSignal<usize>, ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError>
            + 'static,
    {
        let key = move |_, item: &Item| hash_key(&key(item));
        Self::listed(
            container_style,
            rows.rows,
            overscan,
            source,
            group,
            key,
            motion,
            build,
        )
    }

    /// [`new`](Self::new) without a key: each row is keyed on its index, and its signal follows whatever item moves into its place. Measured heights are remembered by index too, and a row whose new item lays out taller or shorter is measured again.
    pub fn positional<Item, S, B>(
        container_style: LayoutStyle,
        rows: VirtualRows<usize>,
        overscan: f32,
        source: S,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Item: RowItem,
        S: RowSource<Item>,
        B: Fn(ReadSignal<usize>, ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError>
            + 'static,
    {
        Self::listed(
            container_style,
            rows.rows,
            overscan,
            source,
            |_| None,
            |at, _: &Item| hash_key(&at),
            RunMotion::Instant,
            build,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn listed<Item: RowItem>(
        container_style: LayoutStyle,
        rows: Rc<Rows>,
        overscan: f32,
        source: impl RowSource<Item>,
        group: impl Fn(&Item) -> Option<RowGroup> + 'static,
        key: impl Fn(usize, &Item) -> u64 + 'static,
        motion: RunMotion,
        build: impl Fn(ReadSignal<usize>, ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError>
        + 'static,
    ) -> Result<Self, LayoutError> {
        let folds = motion.folds();
        if let Some(folds) = &folds {
            rows.folds.get_or_init(|| Rc::clone(folds));
        }
        let items = adopted_items(&rows, source, group, key, folds.clone());
        let slots = window_slots(&rows, overscan, items, folds.clone());
        let handle = Rc::clone(&rows);
        let builder = SlotBuilder {
            rows,
            folds,
            items,
            before: RefCell::default(),
            latest: RefCell::default(),
            build: Box::new(build),
        };
        let list = reconciled(container_style, slots, builder)?;
        handle.stand_in(list.layout_node());
        crate::text_selection::register_rows(list.layout_node(), &handle);
        Ok(Self { list })
    }
}

impl LayoutItem for VirtualList {
    fn layout_node(&self) -> NodeId {
        self.list.layout_node()
    }
}

impl Component for VirtualList {
    fn view(&self) -> RenderNode {
        self.list.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.list.on_event(event)
    }

    fn debug_name(&self) -> &'static str {
        "VirtualList"
    }
}

/// The runs of rows to build among `count`: the `windows` and each of `kept`, in order, runs that touch or overlap joined into one.
fn built_runs(
    windows: impl IntoIterator<Item = Range<usize>>,
    count: usize,
    kept: Vec<usize>,
) -> Vec<Range<usize>> {
    let mut wanted: Vec<Range<usize>> = windows
        .into_iter()
        .map(|window| window.start.min(count)..window.end.min(count))
        .chain(
            kept.into_iter()
                .filter(|&at| at < count)
                .map(|at| at..at + 1),
        )
        .filter(|run| !run.is_empty())
        .collect();
    wanted.sort_unstable_by_key(|run| run.start);
    let mut runs: Vec<Range<usize>> = Vec::with_capacity(wanted.len());
    for run in wanted {
        match runs.last_mut() {
            Some(previous) if run.start <= previous.end => previous.end = previous.end.max(run.end),
            _ => runs.push(run),
        }
    }
    runs
}

/// The slots of a list of `total` rows that builds `runs`: each run's rows as `row` makes them, and for each stretch of rows around them a spacer as tall as `gap` says.
fn slots_around<Item>(
    runs: &[Range<usize>],
    total: usize,
    gap: impl Fn(Range<usize>) -> f32,
    row: impl Fn(usize) -> Slot<Item>,
) -> Vec<Slot<Item>> {
    let built: usize = runs.iter().map(ExactSizeIterator::len).sum();
    let mut slots = Vec::with_capacity(built + runs.len() + 1);
    let mut next = 0;
    for run in runs {
        if run.start > next {
            slots.push(Slot::Gap {
                height: gap(next..run.start),
            });
        }
        slots.extend(run.clone().map(&row));
        next = run.end;
    }
    if next < total {
        slots.push(Slot::Gap {
            height: gap(next..total),
        });
    }
    slots
}

/// The stretches of a list, by where its rows stand by index, that are drawn from `top` down `height`, as the runs `folds` plays leave them: the whole of it where nothing plays.
fn drawn_bands(
    folds: &Option<Rc<Folds>>,
    rows: &RowHeights,
    top: f32,
    height: f32,
) -> Vec<(f32, f32)> {
    match folds {
        Some(folds) => folds.bands(rows, top, height),
        None => vec![(top, height)],
    }
}

/// How much less than their whole height the rows `run` stand now, as the runs `folds` plays leave them.
fn collapsed(folds: &Option<Rc<Folds>>, rows: &RowHeights, run: Range<usize>) -> f32 {
    folds
        .as_ref()
        .map_or(0.0, |folds| folds.collapsed(rows, run))
}

/// The items `source` returns, their keys handed to `rows` so each row stands where its key says, and each change handed to `folds` to play.
fn adopted_items<Item: RowItem>(
    rows: &Rc<Rows>,
    source: impl RowSource<Item>,
    group: impl Fn(&Item) -> Option<RowGroup> + 'static,
    key: impl Fn(usize, &Item) -> u64 + 'static,
    folds: Option<Rc<Folds>>,
) -> RwSignal<Stored<Item>> {
    let rows = Rc::clone(rows);
    stored_items(source, group, key, move |old, new| {
        if old.is_some_and(|old| Rc::ptr_eq(old, new)) {
            return;
        }
        let change = folds.as_ref().zip(old).map(|(_, old)| {
            let heights = rows.heights.borrow();
            Change::between(&old.order, &new.order, |at| heights.height(at))
        });
        let shown = old.and_then(|_| rows.shown());
        rows.adopt(Rc::clone(new));
        if let (Some(old), Some(shown)) = (old, shown) {
            rows.stay_on(&shown, old);
        }
        if let (Some(folds), Some(change)) = (&folds, change) {
            let band = rows.band();
            folds.apply(change, &new.order, &rows.heights.borrow(), band);
        }
    })
}

/// The row at `at` and the one on each side of it, those past either end left to be passed over.
pub(crate) fn beside(at: usize) -> impl Iterator<Item = usize> {
    at.saturating_sub(1)..=at + 1
}

/// The window of a list, as the runs `folds` plays leave it, the rows its holders keep built and the one the focus is in, between the spacers standing for the rows around them, each run of a group's rows held in its box.
fn window_slots<Item: RowItem>(
    rows: &Rc<Rows>,
    overscan: f32,
    items: RwSignal<Stored<Item>>,
    folds: Option<Rc<Folds>>,
) -> impl Fn() -> (Vec<Placed<Item>>, GroupSlots<Item>) + 'static {
    let (_, offset_y) = rows.viewport.offset();
    let rows = Rc::clone(rows);
    let focused = rows.focused();
    move || {
        rows.revision.get();
        let start = offset_y.get() - (rows.origin.get() - rows.hidden()).max(0.0);
        let shown = shown_band(&rows.viewport);
        let kept = rows.kept();
        let focused = focused.get();
        items.with(|stored| {
            let items = &stored.items;
            let keys = &stored.standing.present.rows;
            let held: Vec<usize> = kept
                .into_iter()
                .filter_map(|key| keys.place(key))
                .chain(
                    focused
                        .and_then(|key| keys.place(key))
                        .into_iter()
                        .flat_map(beside),
                )
                .chain(folds.iter().flat_map(|folds| folds.anchors()))
                .collect();
            let heights = rows.heights.borrow();
            let count = items.len();
            let windows: Vec<Range<usize>> = match shown {
                Some(band) => drawn_bands(&folds, &heights, start + band.top, band.height)
                    .into_iter()
                    .map(|(top, height)| {
                        let (first, last) = heights.window(top, height, overscan);
                        first..last
                    })
                    .collect(),
                None => std::iter::once(0..count).collect(),
            };
            let slots = slots_around(
                &built_runs(windows, count, held),
                count,
                |skipped| {
                    heights.span(skipped.start, skipped.end) - collapsed(&folds, &heights, skipped)
                },
                |at| Slot::Row {
                    at,
                    key: stored.standing.present.rows.order[at],
                    item: items[at].clone(),
                },
            );
            let mut boxes = Vec::new();
            (stored.placed(slots, &mut boxes), boxes)
        })
    }
}

/// What builds one row, from a signal of its place and one of its item.
type BuildRow<Item> =
    Box<dyn Fn(ReadSignal<usize>, ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError>>;

/// What the rows of a list are built with, whether the list holds them directly or a group's box does.
struct SlotBuilder<Item: 'static> {
    /// Where the list's rows stand, for a row to be measured and to read how far the run it plays with has opened.
    rows: Rc<Rows>,
    /// The runs of rows the list opens and shuts, when it plays them.
    folds: Option<Rc<Folds>>,
    items: RwSignal<Stored<Item>>,
    /// The rows and groups the list held when it built its window before the build under way, which tell a row whose item came into the list from one scrolled into the window.
    before: RefCell<Rc<Present>>,
    /// The rows and groups the list holds as of the build under way.
    latest: RefCell<Rc<Present>>,
    build: BuildRow<Item>,
}

impl<Item: RowItem> SlotBuilder<Item> {
    /// Starts a build of the window: a row is new against the rows the list held at the build before this one.
    fn advance(&self) {
        let now = self
            .items
            .peek_with(|stored| Rc::clone(&stored.standing.present));
        let previous = self.latest.replace(now);
        self.before.replace(previous);
    }
}

/// The rows and spacers held in one box, the list's own or a group's, by what that box holds each under. Each box has its own, so a row moving from one to the other is a row of each while the first lets it go.
struct Held<Item: 'static> {
    builder: Rc<SlotBuilder<Item>>,
    /// What each row and group box was built for, so one no longer built can be told taken out from scrolled away.
    built: Rc<RefCell<HashMap<u64, Built>>>,
    items: KeyedValues<Item>,
    places: KeyedValues<usize>,
    gaps: KeyedValues<f32>,
}

impl<Item: RowItem> Held<Item> {
    fn new(builder: Rc<SlotBuilder<Item>>) -> Rc<Self> {
        Rc::new(Self {
            builder,
            built: Rc::default(),
            items: KeyedValues::new(),
            places: KeyedValues::new(),
            gaps: KeyedValues::new(),
        })
    }

    fn build(&self, slot: Slot<Item>, k: u64) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let builder = &self.builder;
        match slot {
            Slot::Gap { height } => spacer(self.gaps.hold(height, k)),
            Slot::Row { at, key, item } => {
                let row = (builder.build)(self.places.hold(at, k), self.items.hold(item, k))?;
                self.note(k, Built::Row(key));
                builder.rows.watch(key, row.layout_node());
                match &builder.folds {
                    Some(folds) => fold_cell(folds, &builder.rows, key, row),
                    None => Ok(row),
                }
            }
        }
    }

    fn sync(&self, slot: &Slot<Item>, k: u64) {
        match slot {
            Slot::Gap { height } => self.gaps.sync(height, k),
            Slot::Row { at, item, .. } => {
                self.places.sync(at, k);
                self.items.sync(item, k);
            }
        }
    }

    /// Records that the row or box held under `k` was built for `built`, until it is disposed.
    fn note(&self, k: u64, built: Built) {
        self.built.borrow_mut().insert(k, built);
        let record = Rc::clone(&self.built);
        on_cleanup(move || {
            record.borrow_mut().remove(&k);
        });
    }

    /// Whether the row about to be built for `slot` came into the list, and so plays its entrance, rather than into the window. A spacer has no entrance either way.
    fn arrived(&self, slot: &Slot<Item>) -> bool {
        match slot {
            Slot::Gap { .. } => false,
            Slot::Row { key, .. } => !self.builder.before.borrow().rows.holds(*key),
        }
    }

    /// Whether the box about to be built for the run of a group `key` names came into the list with that run, rather than into the window.
    fn group_arrived(&self, key: u64) -> bool {
        !self.builder.before.borrow().groups.contains(&key)
    }

    /// Whether the row or group box held under `k`, which the window no longer holds, went because its item or its group was taken out of the list, and so plays its exit, rather than because it was scrolled out of the window or moved to another group. A spacer has no exit either way, and in a list that plays its runs neither has a row taken out outside a run it plays.
    fn removed(&self, k: u64) -> bool {
        let Some(built) = self.built.borrow().get(&k).copied() else {
            return true;
        };
        let folds = &self.builder.folds;
        self.builder.items.peek_with(|stored| match built {
            Built::Row(key) => {
                !stored.standing.present.rows.holds(key)
                    && folds.as_ref().is_none_or(|folds| folds.plays_exit(key))
            }
            Built::Group(key) => !stored.standing.present.groups.contains(&key),
        })
    }
}

/// `row`, the row `key` names, held in a box of its own that the run it opens or shuts with lays out at a share of its height and cuts off there, while the row inside keeps its whole height, which is what is measured of it.
fn fold_cell(
    folds: &Rc<Folds>,
    rows: &Rc<Rows>,
    key: u64,
    row: Box<dyn LayoutItem>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let cell = Container::new(stacked(), vec![row])?;
    let node = cell.layout_node();
    let share = {
        let (folds, rows) = (Rc::clone(folds), Rc::clone(rows));
        memo(move || {
            folds
                .holds(key)
                .then(|| {
                    rows.revision.get();
                    folds.share(key, &rows.heights.borrow())
                })
                .flatten()
        })
    };
    effect(move || set_height_share(node, share.get()));
    if let Some(departure) = Departure::current() {
        folds.enroll(key, departure);
    }
    Ok(Box::new(ClippedItem::following(
        Box::new(cell),
        move || share.get().is_some(),
    )))
}

/// What a row or a group box of a windowed list was built for.
#[derive(Clone, Copy)]
enum Built {
    /// The item this key names.
    Row(u64),
    /// A run of the group with this key.
    Group(u64),
}

fn reconciled<Item: RowItem>(
    container_style: LayoutStyle,
    slots: impl Fn() -> (Vec<Placed<Item>>, GroupSlots<Item>) + 'static,
    builder: SlotBuilder<Item>,
) -> Result<ReactiveList, LayoutError> {
    let builder = Rc::new(builder);
    let held = Held::new(Rc::clone(&builder));
    let boxes: RwSignal<GroupSlots<Item>> = signal(Vec::new());
    let (made, synced, entered) = (Rc::clone(&held), Rc::clone(&held), Rc::clone(&held));
    let list = ReactiveList::build_with_sync(
        Occupancy::Windowed,
        container_style,
        move || {
            builder.advance();
            let (placed, grouped) = slots();
            boxes.set(grouped);
            Rc::new(placed)
        },
        move |placed, k| match placed {
            Placed::Slot(slot) => made.build(slot.clone(), k),
            Placed::Group { key, group } => {
                made.note(k, Built::Group(*key));
                group_box(*key, group.clone(), boxes, Rc::clone(&made.builder))
            }
        },
        |placed, _| match placed {
            Placed::Slot(slot) => slot_key(slot),
            Placed::Group { key, .. } => hash_key(&(2u8, *key)),
        },
        move |placed, k| {
            if let Placed::Slot(slot) = placed {
                synced.sync(slot, k);
            }
        },
        Churn {
            arrived: move |placed: &Placed<Item>| match placed {
                Placed::Slot(slot) => entered.arrived(slot),
                Placed::Group { key, .. } => entered.group_arrived(*key),
            },
            removed: move |k| held.removed(k),
        },
    )?;
    Ok(list)
}

/// The box of the run of `group`'s rows `key` names, heard as that group, holding the rows and spacers `boxes` holds under that key: a column with nothing between its rows, so each stands where it would in the list.
fn group_box<Item: RowItem>(
    key: u64,
    group: RowGroup,
    boxes: RwSignal<GroupSlots<Item>>,
    builder: Rc<SlotBuilder<Item>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let held = Held::new(builder);
    let (synced, entered, departing) = (Rc::clone(&held), Rc::clone(&held), Rc::clone(&held));
    let rows = ReactiveList::build_with_sync(
        Occupancy::Many,
        stacked(),
        move || {
            let slots = boxes.with(|boxes| {
                boxes
                    .iter()
                    .find(|(run, _)| *run == key)
                    .map(|(_, slots)| slots.clone())
            });
            Rc::new(slots.unwrap_or_default())
        },
        move |slot: &Slot<Item>, k| held.build(slot.clone(), k),
        |slot, _| slot_key(slot),
        move |slot, k| synced.sync(slot, k),
        Churn {
            arrived: move |slot: &Slot<Item>| entered.arrived(slot),
            removed: move |k| departing.removed(k),
        },
    )?;
    let RowGroup { name, role, .. } = group;
    let grouped = Container::new(stacked(), vec![Box::new(rows)])?
        .role(role)
        .a11y_label(move || name.clone());
    Ok(Box::new(grouped))
}

/// A column that keeps its height and lays its rows one under the next.
fn stacked() -> LayoutStyle {
    LayoutStyle::column().shrink(0.0)
}

/// What a row or a spacer is reconciled under: a row under its key, wherever it stands, and a spacer under nothing of its own, so the spacers of one box are told apart by their order and each keeps its box while its height follows the scroll.
fn slot_key<Item>(slot: &Slot<Item>) -> u64 {
    match slot {
        Slot::Gap { .. } => hash_key(&0u8),
        Slot::Row { key, .. } => hash_key(&(1u8, *key)),
    }
}

/// The items `source` returns, each with the key `key` gives it and in the group `group` says, taken again whenever what it reads changes, so a window moved by a scroll or a cursor is cut from them without running the source. Each time, `changed` is handed the items the list held, `None` the first time, and those it now holds, before the list sees them.
fn stored_items<Item: RowItem>(
    source: impl RowSource<Item>,
    group: impl Fn(&Item) -> Option<RowGroup> + 'static,
    key: impl Fn(usize, &Item) -> u64 + 'static,
    changed: impl Fn(Option<&Rc<Keys>>, &Rc<Keys>) + 'static,
) -> RwSignal<Stored<Item>> {
    let items = signal(Stored::default());
    let first = Cell::new(true);
    effect(move || {
        source.lend(|lent| {
            let old = items.peek_with(|held: &Stored<Item>| Rc::clone(&held.standing.present.rows));
            let standing = Standing::of(&lent, &old, &group, &key);
            batch(|| {
                let old = (!first.replace(false)).then_some(&old);
                untrack(|| changed(old, &standing.present.rows));
                items.update(|held| held.follow(lent, standing));
            });
        });
    });
    items
}

/// The stretch of a view down from its top edge that is on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Band {
    top: f32,
    height: f32,
}

/// What of `viewport`'s view is on screen, read reactively: the view cut by every scroll around it and by the surface, so a list in a page that scrolls builds only the rows the page shows. Until the view is laid out, a surface's height from its top, since nothing taller can be on screen at once; `None` while the surface's size is not known either, when there is no telling which rows show.
///
/// The view is cut by the surface as the pass that laid it out saw it: a window resized shorter moves the view only at the next pass, and cutting the view where it stood by the new edge would take out rows that pass keeps on screen.
fn shown_band(viewport: &ScrollViewport) -> Option<Band> {
    let view = viewport.rect().get();
    if view.height <= 0.0 {
        let surface = use_surface_size();
        return (surface.height > 0.0).then_some(Band {
            top: 0.0,
            height: surface.height,
        });
    }
    let surface = use_laid_out_surface_size();
    let (mut top, mut bottom) = (0.0f32, view.height);
    // Where the view's top edge stands in the content of the scroll around it, then of the one around that, out to the surface.
    let mut at = view.y;
    for outer in scroll_viewports_of(viewport.area()) {
        let (_, offset_y) = outer.offset();
        let (offset, outer_view) = (offset_y.get(), outer.rect().get());
        top = top.max(offset - at);
        bottom = bottom.min(offset + outer_view.height - at);
        at += outer_view.y - offset;
    }
    if surface.height > 0.0 {
        top = top.max(-at);
        bottom = bottom.min(surface.height - at);
    }
    Some(Band {
        top,
        height: (bottom - top).max(0.0),
    })
}

fn spacer(height: ReadSignal<f32>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let style = move || LayoutStyle::new().height(height.get()).shrink(0.0);
    let spacer = Container::new(style(), Vec::new())?.styled_by(style);
    Ok(Box::new(spacer))
}

/// The rows of a [`VirtualList`] keyed by `K`, as far as where they stand goes: where each one starts, built or not, and how to bring one into view. In a list keyed by place, `K` is `usize`.
///
/// - [`fixed`](Self::fixed): every row is the same height, so the rows on screen are found by division, with nothing to measure or remember. It is what a `.rsx` `virtual row_height:` loop makes, and the right choice whenever the rows are uniform.
/// - [`measured`](Self::measured): rows may each be a different height. One that has never been built stands at an estimate, which starts as the caller's and from then on is the mean height of the rows measured so far, so the scrollbar settles on the list's real length instead of drifting by the same error for every row. Each built row is measured once layout has placed it, and the measurement replaces the estimate in a [`HeightIndex`], so finding the rows on screen stays `O(log n)` however long the list. While the estimates are corrected, by a measurement or by the estimate itself moving, the first row on screen holds still: the scroll offset moves by however much the rows above it turned out taller or shorter than guessed.
///
/// A clone is the same handle. Reads answer what is known now without subscribing, so they are safe to call from the effect that follows a selection; in a measured list the positions they give move as rows are measured.
pub struct VirtualRows<K> {
    rows: Rc<Rows>,
    keyed_by: PhantomData<fn(K)>,
}

impl<K> Clone for VirtualRows<K> {
    fn clone(&self) -> Self {
        Self::over(Rc::clone(&self.rows))
    }
}

/// Where the rows of a list stand, whichever of them are built, and what is said of them by key.
pub(crate) struct Rows {
    viewport: ScrollViewport,
    /// The box of the list, once built.
    list: Cell<Option<NodeId>>,
    /// Where the list starts in the scroll's content, once laid out: everything a row is placed at is counted from it.
    origin: RwSignal<f32>,
    header: Cell<f32>,
    heights: RefCell<RowHeights>,
    keys: RefCell<Rc<Keys>>,
    /// The box of each row built, by its key.
    built: RefCell<HashMap<u64, NodeId>>,
    /// The keys of the rows kept built, by whoever keeps them, each under a number of its own.
    holders: RwSignal<Vec<(u64, Memo<Vec<u64>>)>>,
    /// What each row copies, by its key, one that repeats once for each row it names.
    copies: RefCell<Option<Rc<dyn Fn() -> Vec<(u64, ClipboardContent)>>>>,
    /// What has been measured of the rows, in a list whose rows differ.
    measured: Option<Measured>,
    /// Bumped whenever a height or how many rows there are changes, so what is worked out from where they stand is worked out again.
    revision: RwSignal<u64>,
    /// The runs of rows the list opens and shuts, when it plays them.
    folds: OnceCell<Rc<Folds>>,
    /// The row the view is on its way to.
    going: RwSignal<Option<Rc<Going>>>,
    settling: Cell<bool>,
}

/// The rows on screen before a change of the items, which the view stays on.
struct Shown {
    /// Where among the rows the view starts showing them.
    top: f32,
    /// The index of the first of them.
    first: usize,
    /// Where each of them starts.
    tops: Vec<f32>,
}

/// The heights a measured list has seen, and what it guesses from them for the rows it has not built.
struct Measured {
    seed: f32,
    estimate: Cell<f32>,
    /// The height of each row measured, by its key.
    heights: RefCell<HashMap<u64, f32>>,
    /// The height of all of them together, and how many take any: a row that is not shown says nothing of how tall one is.
    total: Cell<f64>,
    tall: Cell<usize>,
    estimating: Cell<bool>,
}

impl<K> VirtualRows<K> {
    /// Rows scrolled by `viewport`, the enclosing scroll area's live window (see [`crate::LayoutScrollArea::new_with`]), every one of them `row_height` px tall.
    pub fn fixed(viewport: ScrollViewport, row_height: f32) -> Self {
        let heights = RowHeights::Uniform {
            height: row_height.max(0.0),
            count: 0,
        };
        Self::over(Rows::new(viewport, heights, None))
    }

    /// Rows scrolled by `viewport`, the enclosing scroll area's live window (see [`crate::LayoutScrollArea::new_with`]), each standing `estimate` px tall until it is built and measured.
    ///
    /// `estimate` is where the unbuilt rows start: once rows have been measured they stand at the mean of those instead, so the closer it is to a typical row, the less the scrollbar moves while the first screenfuls are measured. The first row on screen holds still either way.
    ///
    /// A row's height is its laid-out box, margins excluded, and it is remembered by the row's key, so a row that leaves the window and comes back, or moves when the list is filtered, keeps the height it was measured at. A row whose content changes height after it was built is measured again.
    pub fn measured(viewport: ScrollViewport, estimate: f32) -> Self {
        let seed = estimate.max(0.0);
        let measured = Measured {
            seed,
            estimate: Cell::new(seed),
            heights: RefCell::default(),
            total: Cell::new(0.0),
            tall: Cell::new(0),
            estimating: Cell::new(false),
        };
        let heights = RowHeights::Each(HeightIndex::default());
        Self::over(Rows::new(viewport, heights, Some(measured)))
    }

    fn over(rows: Rc<Rows>) -> Self {
        Self {
            rows,
            keyed_by: PhantomData,
        }
    }

    /// The same handle for a list keyed by `Row`, a key of a holder's own that lists rows of its own among its caller's. A row standing for one of the caller's has to hash as the caller's key does, which is how the caller's handle goes on finding it.
    pub fn rekeyed<Row>(&self) -> VirtualRows<Row> {
        VirtualRows::over(Rc::clone(&self.rows))
    }

    /// Rows that scroll under a header `height` px tall held at the top of the view: a table's column headings. A row brought into view is brought below it; where a row stands is counted from the list's own top, as for any list, the header drawn above the list included.
    pub fn under_header(self, height: f32) -> Self {
        self.rows.header.set(height.max(0.0));
        self
    }

    /// The height every row stands at in a list of [`fixed`](Self::fixed) rows, `None` in one that measures them.
    pub fn row_height(&self) -> Option<f32> {
        match &*self.rows.heights.borrow() {
            RowHeights::Uniform { height, .. } => Some(*height),
            RowHeights::Each(_) => None,
        }
    }

    /// How many rows the list has.
    pub fn len(&self) -> usize {
        self.rows.heights.borrow().len()
    }

    /// Whether the list has no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Where row `index` starts in the scroll's content.
    pub fn offset_of(&self, index: usize) -> f32 {
        self.rows.top() + self.rows.heights.borrow().offset_of(index)
    }

    /// How tall row `index` is: measured once it has been built, the current estimate before.
    pub fn height_of(&self, index: usize) -> f32 {
        self.rows.heights.borrow().height(index)
    }

    /// The row standing at `offset` in the scroll's content, the first row for an offset in the header or above the list.
    pub fn row_at(&self, offset: f32) -> usize {
        self.rows.heights.borrow().row_at(offset - self.rows.top())
    }

    /// Where every row starts in the scroll's content and how tall it is, built or not, read reactively: the caller runs again whenever a row is measured, the estimate moves, rows come or go, or the list itself moves in the content. What a widget placing every row of a long list needs, a drop target among them among others.
    pub fn spans(&self) -> Vec<(f32, f32)> {
        let rows = &self.rows;
        rows.revision.get();
        let top = rows.origin.get().max(rows.header.get());
        let heights = rows.heights.borrow();
        (0..heights.len())
            .map(|index| (top + heights.offset_of(index), heights.height(index)))
            .collect()
    }

    /// The height of every row together: the content the scroll scrolls, less the header.
    pub fn total_height(&self) -> f32 {
        let heights = self.rows.heights.borrow();
        heights.offset_of(heights.len())
    }

    /// Whether how tall row `index` is is known rather than estimated: every row of a fixed list, and those a measured one has built.
    pub fn is_measured(&self, index: usize) -> bool {
        self.rows.is_measured(index)
    }

    /// Scrolls to the row `key` names, built or not, so it stands where `align` says with `margin` px left between it and the edge it is brought to, then brings the scroll the list is in the same way into every scroll around that one: whole, or as far as the row where it is taller than the view around it. Neither the focus nor any selection moves.
    ///
    /// The view goes no further than the content does, and stops below a [header](Self::under_header) and inside the [arrival margin](ScrollViewport::arrival_margin). A row taller than what is left shows its start, and the margin gives way where the row and it do not both fit.
    ///
    /// Answers `false` for a row the list does not have. One that comes into the list with the writes this is called among, in the same handler or [`batch`], is gone to as they land all the same.
    ///
    /// The row is held to until everything the view shows there has been measured: brought again as the rows around it are built and turn out taller or shorter than guessed, or as other rows come and go. It is let go of when the reader or the app scrolls, when another row is gone to and when the row leaves the list. Asked for before the list is laid out, it is where the view opens.
    ///
    /// Doesn't subscribe to the scroll offset, for the reason [`ScrollViewport::reveal_rect`] gives.
    pub fn go_to(&self, key: &K, align: RowAlign, margin: f32) -> bool
    where
        K: Hash,
    {
        self.ask(Asked::Key(hash_key(key)), align, margin)
    }

    /// [`go_to`](Self::go_to) for the row standing at `index`, held by its key from then on. Called among writes to the items, `index` counts the rows as those leave them.
    pub fn go_to_index(&self, index: usize, align: RowAlign, margin: f32) -> bool {
        self.ask(Asked::Index(index), align, margin)
    }

    /// [`go_to`](Self::go_to) for a row the list may not show yet, found by `seek` in what the list shows its rows from: read reactively until it answers a [row](Sought::Row), so one a branch hides is [shown](Sought::Shut) and one still loading is [waited for](Sought::Coming), and followed from then on under whatever key it answers. It is let go of as any row gone to is, by a scroll or by another row gone to, while it is waited for too.
    ///
    /// For a widget that names its rows by keys of its caller's and lists them by others, or not all of them at once. Answers `false` where `seek` finds none, now or on its way.
    pub fn go_to_sought(
        &self,
        seek: impl Fn() -> Sought<K> + 'static,
        align: RowAlign,
        margin: f32,
    ) -> bool
    where
        K: Hash,
    {
        let seek = Rc::new(move || match seek() {
            Sought::Row(key) => Sought::Row(hash_key(&key)),
            Sought::Shut(open) => Sought::Shut(open),
            Sought::Coming => Sought::Coming,
            Sought::Gone => Sought::Gone,
        });
        self.ask(Asked::Sought(seek), align, margin)
    }

    /// Whether the view is on its way to a row it was asked to go to, read reactively: until everything it shows there has been measured, or the row is let go of.
    pub fn is_going(&self) -> bool {
        self.rows.going.with(Option::is_some)
    }

    fn ask(&self, row: Asked, align: RowAlign, margin: f32) -> bool {
        self.rows.go(row.clone(), align, margin);
        self.rows.has(&row)
    }

    /// Keeps the rows `keys` names built wherever the view is scrolled, besides the rows on screen: what a control needs of the row it points a reader at, which has to exist for the reader to hear it, and an editor of the row it is open in. Called once for each thing that needs rows kept: every row any of them names is built, and each stops keeping its own as the owner it was made under is disposed.
    ///
    /// A kept row outside the window is built where it stands among all the rows, with a spacer for the rows between it and the window, so the content keeps its true height and the scrollbar its truth; in a measured list it is measured like any other row built. It goes wherever its key goes, and a key no row has keeps nothing. `keys` runs again whenever what it reads changes, and only then, so a scroll costs it nothing.
    pub fn keep_built(&self, keys: impl Fn() -> Vec<K> + 'static)
    where
        K: Hash,
    {
        self.rows
            .keep(memo(move || keys().iter().map(hash_key).collect()));
    }

    /// Says what the rows copy when a selection takes them whole, built or not: `words` gives the key of each row and its words, one row's cells with a tab between them, and is asked as a copy is made. With it every row is part of the [selectable](crate::Selectable::selectable) block the list is in, so a selection runs on through the rows scrolled away and all of the block is taken without building it; without it only the rows built are. A row the selection covers from its first word to its last copies these words, one it starts or ends inside copies what it shows from there, and one `words` says nothing of copies nothing.
    ///
    /// Words alone are formatted by what the list is: an item of a [list](renderer_core::Role::List), the cells of a row of a [table](renderer_core::Role::Table), a line of [code](crate::CopiedAs::Code), a paragraph anywhere else. A row that holds more than that hands a [`ClipboardContent`] with a formatted version of its own: what is in the item, or the cells of the row, or the whole of the paragraph.
    ///
    /// The row an end of the selection is in stays built until the selection goes, as if [kept](Self::keep_built).
    pub fn copies<Words>(&self, words: impl Fn() -> Vec<(K, Words)> + 'static)
    where
        K: Hash,
        Words: Into<ClipboardContent>,
    {
        let words = move || {
            let said = words().into_iter();
            said.map(|(key, words)| (hash_key(&key), words.into()))
                .collect()
        };
        *self.rows.copies.borrow_mut() = Some(Rc::new(words));
    }

    /// Makes rows of the list anchors a link can reach whether they are built or not, as [`PageAnchor::page_anchor`](crate::PageAnchor::page_anchor) makes a box one: `anchors` names each anchor and the key of the row it stands for, the key the list was given for that row (its index, in a list keyed by place), and is read again whenever what it reads changes.
    ///
    /// Following one, or arriving at an address that names one, brings its row to the top of the view, below the header and the arrival margin, then the view to the top of every scroll around it, and keeps it there while the rows around it are measured, until the reader moves the page. A name belongs to one row; the anchors are withdrawn when the owner that made them is disposed, so make them where the list is built.
    pub fn page_anchors<Name>(&self, anchors: impl Fn() -> Vec<(K, Name)> + 'static)
    where
        K: Hash,
        Name: Into<Arc<str>>,
    {
        let named: Rc<RefCell<HashMap<Arc<str>, u64>>> = Rc::default();
        let held: Rc<RefCell<HashMap<Arc<str>, PageAnchorRegistration>>> = Rc::default();
        {
            let (rows, named, held) = (Rc::clone(&self.rows), Rc::clone(&named), Rc::clone(&held));
            effect(move || {
                let fresh: HashMap<Arc<str>, u64> = anchors()
                    .into_iter()
                    .map(|(key, name)| (name.into(), hash_key(&key)))
                    .collect();
                let added: Vec<Arc<str>> = {
                    let held = held.borrow();
                    fresh
                        .keys()
                        .filter(|name| !held.contains_key(*name))
                        .cloned()
                        .collect()
                };
                *named.borrow_mut() = fresh;
                held.borrow_mut()
                    .retain(|name, _| named.borrow().contains_key(name));
                for name in added {
                    let reveal = {
                        let (rows, named, name) =
                            (Rc::clone(&rows), Rc::clone(&named), name.clone());
                        move || {
                            let key = named.borrow().get(&name).copied();
                            key.map(Asked::Key).is_some_and(|row| {
                                rows.go(row.clone(), RowAlign::Start, 0.0);
                                rows.has(&row)
                            })
                        }
                    };
                    let registration = register_page_anchor(&name, reveal);
                    held.borrow_mut().insert(name, registration);
                }
            });
        }
        {
            let (rows, named, held) = (Rc::clone(&self.rows), Rc::clone(&named), Rc::clone(&held));
            let placed: RefCell<HashMap<Arc<str>, (f32, f32, f32)>> = RefCell::default();
            effect(move || {
                rows.revision.get();
                rows.origin.get();
                let view = rows.viewport.rect().get().height;
                let margin = rows.viewport.arrival_margin().top;
                let moved = untrack(|| {
                    rows.moved_anchors(&named.borrow(), &mut placed.borrow_mut(), (view, margin))
                });
                let held = held.borrow();
                for name in moved {
                    if let Some(registration) = held.get(&name) {
                        registration.moved();
                    }
                }
            });
        }
        on_cleanup(move || held.borrow_mut().clear());
    }
}

impl Rows {
    fn new(viewport: ScrollViewport, heights: RowHeights, measured: Option<Measured>) -> Rc<Self> {
        Rc::new(Self {
            viewport,
            list: Cell::new(None),
            origin: signal(0.0),
            header: Cell::new(0.0),
            heights: RefCell::new(heights),
            keys: RefCell::default(),
            built: RefCell::default(),
            holders: signal(Vec::new()),
            copies: RefCell::default(),
            measured,
            revision: signal(0),
            folds: OnceCell::new(),
            going: signal(None),
            settling: Cell::new(false),
        })
    }

    /// Tells whoever read where the rows stand that they have moved.
    fn moved(&self) {
        self.revision.update(|n| *n = n.wrapping_add(1));
    }

    /// Where the first row starts in the scroll's content: the list's own top, below whatever the content draws above it, a header included, and below the header until the list is laid out.
    fn top(&self) -> f32 {
        self.origin.peek().max(self.header.get())
    }

    /// How far down the view the header held over its top reaches, from the scroll's padding, inside which it sticks; none without a header.
    fn covered(&self) -> f32 {
        match self.header.get() {
            0.0 => 0.0,
            header => header + self.viewport.padding().top,
        }
    }

    /// How far down the view no row is seen past the header held over its top: the header's height where it sticks to the view's own top, and nothing under a padding, where the rows are seen passing above it.
    fn hidden(&self) -> f32 {
        match self.viewport.padding().top > 0.0 {
            true => 0.0,
            false => self.header.get(),
        }
    }

    /// Where, among the rows, the view scrolled to `y` starts showing them: below the header held over its top, counted from the list's own top. Until the list is laid out its top is taken to be the header's bottom, where a list under a header stands.
    fn uncovered(&self, y: f32) -> f32 {
        y - (self.origin.peek() - self.covered()).max(0.0)
    }

    /// The stretch of the rows from the list's own top that is on screen now, top and bottom edge, read without subscribing.
    fn band(&self) -> Option<(f32, f32)> {
        untrack(|| {
            let band = shown_band(&self.viewport)?;
            let above = (self.origin.peek() - self.hidden()).max(0.0);
            let top = self.viewport.peek_offset().1 - above + band.top;
            Some((top, top + band.height))
        })
    }

    fn is_measured(&self, index: usize) -> bool {
        let keys = self.keys.borrow();
        keys.order.get(index).is_some_and(|key| {
            self.measured
                .as_ref()
                .is_none_or(|measured| measured.heights.borrow().contains_key(key))
        })
    }

    /// Takes the keys of the rows the source now returns. In a measured list the measurements of the keys still among them are kept: when the change is an edit around a few rows, only those rows are looked up and the index is spliced; when most rows changed, it is built over again.
    fn adopt(&self, keys: Rc<Keys>) {
        match (&mut *self.heights.borrow_mut(), &self.measured) {
            (RowHeights::Each(heights), Some(measured)) => {
                let old = self.keys.borrow();
                if !measured.splice_changes(heights, &old.order, &keys.order) {
                    measured.rebuild(heights, &keys.order);
                }
            }
            (RowHeights::Uniform { count, .. }, _) => *count = keys.order.len(),
            (RowHeights::Each(_), None) => unreachable!("only a measured list keeps each height"),
        }
        *self.keys.borrow_mut() = keys;
        self.moved();
    }

    /// Keeps the rows `held` names built until the owner this runs under is disposed.
    pub(crate) fn keep(&self, held: Memo<Vec<u64>>) {
        let holders = self.holders;
        let holder = holders.peek_with(|all| all.last().map_or(0, |(last, _)| last + 1));
        holders.update(|all| all.push((holder, held)));
        on_cleanup(move || {
            if holders.is_alive() {
                holders.update(|all| all.retain(|(at, _)| *at != holder));
            }
        });
    }

    pub(crate) fn keys(&self) -> Rc<Keys> {
        Rc::clone(&self.keys.borrow())
    }

    /// The box of each row built and the place it stands at, in order, those whose item is gone from the list left out.
    pub(crate) fn built_in_order(&self) -> Vec<(usize, NodeId)> {
        let keys = self.keys.borrow();
        let built = self.built.borrow();
        let placed = built
            .iter()
            .filter_map(|(key, &node)| Some((keys.place(*key)?, node)));
        let mut placed: Vec<(usize, NodeId)> = placed.collect();
        placed.sort_unstable_by_key(|(at, _)| *at);
        placed
    }

    pub(crate) fn says_copies(&self) -> bool {
        self.copies.borrow().is_some()
    }

    /// What each row copies now, by its key.
    pub(crate) fn copied(&self) -> FxHashMap<u64, ClipboardContent> {
        let copies = self.copies.borrow().clone();
        let words = copies.map(|copies| copies()).unwrap_or_default();
        let mut occurrences = Occurrences::new();
        let named = words.into_iter();
        named
            .map(|(key, words)| (occurrences.identify(key), words))
            .collect()
    }

    /// The keys of every row kept built, read now.
    fn kept(&self) -> Vec<u64> {
        let holders = self.holders.get();
        let held = holders.iter().filter_map(|(_, keys)| keys.try_get());
        held.flatten().collect()
    }

    /// The key of the row the focused control stands in, or was opened from, while there is one.
    fn focused(self: &Rc<Self>) -> Memo<Option<u64>> {
        let rows = Rc::clone(self);
        memo(move || {
            let focused = focus::current().and_then(focus::use_node_of)?;
            let built = rows.built.borrow();
            crate::input_region::lineage(focused).find_map(|at| {
                let row = built.iter().find(|(_, node)| **node == at);
                row.map(|(key, _)| *key)
            })
        })
    }

    /// The rows on screen, where the list is what the view's top edge shows and the view is the list's to keep: not at the start of the scroll, which is read from its top whatever arrives there, unless it is a scroll that follows its end; nor while it follows it, or rests at snap points.
    fn shown(&self) -> Option<Shown> {
        let viewport = &self.viewport;
        let place = viewport.place();
        let (_, down) = viewport.placed_travels()?;
        let (_, y) = viewport.peek_offset();
        let at_start = down.along(y) <= 0.0 && !place.follows();
        if !place.opened() || place.is_following() || viewport.snaps() || at_start {
            return None;
        }
        let heights = self.heights.borrow();
        let top = self.uncovered(y);
        if top <= -TOP_EDGE_SLACK || top >= heights.offset_of(heights.len()) {
            return None;
        }
        let first = heights.row_at(top);
        let last = heights.row_at(top + viewport.rect().peek().height - self.covered());
        Some(Shown {
            top,
            first,
            tops: (first..=last).map(|at| heights.offset_of(at)).collect(),
        })
    }

    /// Takes `list` for the box the rows stand in, and follows where it starts in the scroll's content: a list drawn below a heading or anything else in the same scroll finds the rows on screen from its own top, not from the content's.
    fn stand_in(self: &Rc<Self>, list: NodeId) {
        self.list.set(Some(list));
        let origin = self.origin;
        let Some(rect) = layout_signal(list) else {
            return;
        };
        self.keep_going(list);
        effect(move || {
            let padding = layout_reactive::box_model(list).map_or(0.0, |list| list.padding.top);
            let top = rect.get().y + padding;
            if origin.peek() != top {
                origin.set(top);
            }
        });
    }

    /// Moves the view by `by`, along with the rows on screen.
    fn carry(&self, by: f32) {
        if let Some(list) = self.list.get() {
            self.viewport.carry(list, by);
        }
    }

    /// Moves the view by however far the row it is on moved as the items changed from the rows `old` names to those there are now, `shown` being what it showed: the row across its top edge, else the first one starting in it. One taken out leaves its place to the next row that stayed, else to the bottom of the one before; one put somewhere else among the others is passed over for the next on screen, and the view is left alone where all of them were, as by a sort.
    fn stay_on(&self, shown: &Shown, old: &Keys) {
        let new = Rc::clone(&self.keys.borrow());
        let on_screen = shown.first..shown.first + shown.tops.len();
        let next = old.in_rank(&new).find(|(was, _)| *was >= on_screen.start);
        let across = shown.tops[0] < shown.top;
        let anchor = match next {
            Some((was, _)) if was == on_screen.start => was,
            _ => on_screen.start + usize::from(across),
        };
        let top_of = |at: usize| shown.tops.get(at - on_screen.start).copied();
        let freed = top_of(anchor).unwrap_or(shown.top).max(shown.top);
        let taken_out = old.order.get(anchor).is_none_or(|key| !new.holds(*key));
        let heights = self.heights.borrow();
        let kept = match next {
            Some((was, now)) if on_screen.contains(&was) => {
                let stood = match taken_out {
                    true => freed,
                    false => shown.tops[was - on_screen.start],
                };
                Some((now, heights.offset_of(now) - stood))
            }
            _ if on_screen.clone().any(|at| new.holds(old.order[at])) => None,
            Some((_, now)) => Some((now, heights.offset_of(now) - freed)),
            None => {
                let before = old
                    .in_rank(&new)
                    .take_while(|(was, _)| *was < on_screen.start);
                let last = before.last().map(|(_, now)| now);
                last.map(|now| (now, heights.offset_of(now) + heights.height(now) - freed))
            }
        };
        let node = kept.and_then(|(now, by)| {
            if by != 0.0 {
                self.carry(by);
            }
            let built = self.built.borrow().get(&new.order[now]).copied();
            built.map(|node| (node, self.top() + heights.offset_of(now)))
        });
        if let Some(list) = self.list.get() {
            self.viewport.keep(list, node);
        }
    }

    /// Notes `node`, the row built for `key`, until it is disposed, and in a list whose rows differ measures it whenever layout places it.
    fn watch(self: &Rc<Self>, key: u64, node: NodeId) {
        self.built.borrow_mut().insert(key, node);
        let rows = Rc::downgrade(self);
        on_cleanup(move || {
            if let Some(rows) = rows.upgrade()
                && rows.built.borrow().get(&key) == Some(&node)
            {
                rows.built.borrow_mut().remove(&key);
            }
        });
        let (Some(rect), Some(_)) = (layout_signal(node), &self.measured) else {
            return;
        };
        let rows = Rc::clone(self);
        effect(move || {
            let placed = rect.get();
            if layout_reactive::use_display_none(node) {
                rows.record(key, 0.0);
            } else if placed.width > 0.0 || placed.height > 0.0 {
                let height = layout_reactive::use_unrounded_height(node).unwrap_or(placed.height);
                rows.record(key, height);
            }
        });
    }

    fn record(self: &Rc<Self>, key: u64, height: f32) {
        let Some(measured) = &self.measured else {
            return;
        };
        let Some(at) = self.keys.borrow().place(key) else {
            return;
        };
        measured.record(key, height);
        let (_, y) = self.viewport.peek_offset();
        let (delta, anchor) = {
            let mut heights = self.heights.borrow_mut();
            let anchor = match self.uncovered(y) {
                top if top <= 0.0 => 0,
                top => heights.row_at(top),
            };
            (heights.set(at, height), anchor)
        };
        if delta != 0.0 {
            batch(|| {
                if at < anchor {
                    self.carry(delta);
                }
                self.moved();
            });
        }
        self.follow_going();
        self.follow_estimate();
    }

    /// Re-estimates the unbuilt rows once the measurements landing now have all been taken, so a screenful of rows measured together moves the scrollbar once rather than once each.
    fn follow_estimate(self: &Rc<Self>) {
        let Some(measured) = &self.measured else {
            return;
        };
        if measured.estimating.replace(true) {
            return;
        }
        let rows = Rc::clone(self);
        after_settle(move || {
            if rows.going.is_alive() {
                rows.retarget();
                rows.follow_going();
            }
        });
    }

    /// Stands every unmeasured row at the mean of the measured ones to the whole pixel, which is where layout puts a gap so the index and the layout keep agreeing, moving the offset by however far that moved the rows above the first one on screen, so that row stays put. A mean that has moved less than [`ESTIMATE_TOLERANCE`] (and a pixel) from the estimate is left, which is what keeps measuring the rows this brings on screen from nudging the estimate back and forth.
    fn retarget(&self) {
        let Some(measured) = &self.measured else {
            return;
        };
        measured.estimating.set(false);
        let mean = measured.mean();
        let current = measured.estimate.get();
        if (mean - current).abs() < (current * ESTIMATE_TOLERANCE).max(1.0) {
            return;
        }
        measured.estimate.set(mean.round());
        let (_, y) = self.viewport.peek_offset();
        let (before, after) = {
            let mut heights = self.heights.borrow_mut();
            let anchor = heights.row_at(self.uncovered(y));
            let before = heights.offset_of(anchor);
            *heights = RowHeights::Each(measured.index(&self.keys.borrow().order));
            (before, heights.offset_of(anchor))
        };
        batch(|| {
            if after != before {
                self.carry(after - before);
            }
            self.moved();
        });
    }

    /// The anchors in `named` whose rows stand somewhere else in the content than `placed` remembers, or in a view of another height or margin, `view`, remembering where each stands now: the ones an arrival at them has to follow.
    fn moved_anchors(
        &self,
        named: &HashMap<Arc<str>, u64>,
        placed: &mut HashMap<Arc<str>, (f32, f32, f32)>,
        (height, margin): (f32, f32),
    ) -> Vec<Arc<str>> {
        let keys = self.keys.borrow();
        let heights = self.heights.borrow();
        placed.retain(|name, _| named.contains_key(name));
        named
            .iter()
            .filter_map(|(name, key)| {
                let index = keys.place(*key)?;
                let place = (self.top() + heights.offset_of(index), height, margin);
                (placed.insert(name.clone(), place) != Some(place)).then(|| name.clone())
            })
            .collect()
    }

    /// Has the runs of rows opening and shutting stand where they were going to at once: a view that moves is not one to watch them in.
    fn settle_folds(&self) {
        if let Some(folds) = self.folds.get() {
            folds.settle();
        }
    }
}

impl Measured {
    /// Takes the rows that changed between the keys `old` and `new` out of `heights` and puts those now there in their place, forgetting what was measured of the rows gone; `false`, with nothing done, where most rows changed.
    fn splice_changes(&self, heights: &mut HeightIndex, old: &[u64], new: &[u64]) -> bool {
        let (prefix, suffix) = unchanged_ends(old, new);
        let removed = &old[prefix..old.len() - suffix];
        let added = &new[prefix..new.len() - suffix];
        if removed.len().max(added.len()) * 2 > old.len().max(new.len()) {
            return false;
        }
        let still_there: HashSet<u64> = added.iter().copied().collect();
        for key in removed.iter().filter(|key| !still_there.contains(key)) {
            if let Some(height) = self.heights.borrow_mut().remove(key) {
                self.recount(height, 0.0);
            }
        }
        let known = self.heights.borrow();
        let standing = added.iter().map(|key| self.standing(&known, key));
        heights.splice(prefix, removed.len(), standing);
        true
    }

    fn rebuild(&self, heights: &mut HeightIndex, keys: &[u64]) {
        let kept: HashMap<u64, f32> = {
            let known = self.heights.borrow();
            let still = |key: &u64| known.get(key).map(|height| (*key, *height));
            keys.iter().filter_map(still).collect()
        };
        self.total
            .set(kept.values().map(|height| f64::from(*height)).sum());
        self.tall
            .set(kept.values().filter(|height| **height > 0.0).count());
        *self.heights.borrow_mut() = kept;
        self.estimate.set(self.mean().round());
        *heights = self.index(keys);
    }

    /// Where the rows `keys` name stand: each at the height measured of it, else at the estimate.
    fn index(&self, keys: &[u64]) -> HeightIndex {
        let known = self.heights.borrow();
        HeightIndex::new(keys.iter().map(|key| self.standing(&known, key)))
    }

    fn standing(&self, known: &HashMap<u64, f32>, key: &u64) -> f32 {
        known.get(key).copied().unwrap_or(self.estimate.get())
    }

    /// The mean height of the rows measured that take any, or before one has been, the caller's estimate.
    fn mean(&self) -> f32 {
        match self.tall.get() {
            0 => self.seed,
            count => (self.total.get() / count as f64) as f32,
        }
    }

    fn record(&self, key: u64, height: f32) {
        let previous = self.heights.borrow_mut().insert(key, height);
        self.recount(previous.unwrap_or(0.0), height);
    }

    /// Counts a row that stood `before` tall, `0.0` for one not measured, at `now`.
    fn recount(&self, before: f32, now: f32) {
        self.total
            .set(self.total.get() + f64::from(now) - f64::from(before));
        self.tall
            .set(self.tall.get() + usize::from(now > 0.0) - usize::from(before > 0.0));
    }
}

#[cfg(test)]
#[path = "virtual_list.kept.test.rs"]
mod kept_tests;

#[cfg(test)]
#[path = "virtual_list.place.test.rs"]
mod place_tests;

#[cfg(test)]
#[path = "virtual_list.test.rs"]
mod tests;

#[cfg(test)]
#[path = "virtual_list.grouped.test.rs"]
mod grouped;

#[cfg(test)]
#[path = "virtual_list.exit.test.rs"]
mod exit;

#[cfg(test)]
#[path = "virtual_list.unfold.test.rs"]
mod unfold;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "virtual_list.model.test.rs"]
mod model_tests;

//! [`VirtualList`]: a reactive list that builds only the rows inside its viewport, plus an overscan band.

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle, NodeId};
use motion_core::Tween;
use platform_core::Event;
use reactive_core::{
    Memo, ReadSignal, RwSignal, after_settle, batch, effect, memo, on_cleanup, signal, untrack,
};
use renderer_core::{RectStyle, Role};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use ui_tree::{Component, EventResult, RenderNode};

use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{set_height_share, track_layout, use_laid_out_surface_size, use_surface_size};
use crate::folds::{Change, Folds, Heights, Uniform};
use crate::height_index::HeightIndex;
use crate::keyed_values::KeyedValues;
use crate::layout_item::{ClippedItem, LayoutItem};
use crate::link::{AnchorRegistration, register_anchor};
use crate::presence::Departure;
use crate::reactive_list::{Churn, ReactiveList};
use crate::scroll_area::ScrollViewport;
use crate::scroll_viewports::scroll_viewports_of;
use crate::styled_container::StyledContainer;

/// Which slice of a long list is worth building, given where the viewport currently is.
///
/// Returned as a half-open `[first, last)` over item indices. `overscan` rows are added on each side so a scroll reveals a row that already exists rather than one built during the frame it appears — the difference between a list that scrolls and one that hitches at every boundary.
///
/// A viewport with no height shows no row, so none is worth building; a row height of zero yields the whole range, as there is no telling which rows fit.
///
/// [`HeightIndex::window`] is the same question for rows of differing heights.
pub fn visible_window(
    offset: f32,
    viewport_height: f32,
    row_height: f32,
    count: usize,
    overscan: usize,
) -> (usize, usize) {
    if viewport_height <= 0.0 || count == 0 {
        return (0, 0);
    }
    if row_height <= 0.0 {
        return (0, count);
    }
    let first_visible = (offset / row_height).floor().max(0.0) as usize;
    let rows_on_screen = (viewport_height / row_height).ceil() as usize + 1;
    let first = first_visible.saturating_sub(overscan);
    let last = first_visible
        .saturating_add(rows_on_screen)
        .saturating_add(overscan)
        .min(count);
    (first.min(count), last)
}

/// How far, as a fraction of the current estimate, the mean of the measured rows has to move before the unbuilt rows are re-estimated.
const ESTIMATE_TOLERANCE: f32 = 0.01;

/// What a keyed [`VirtualList`] tells its rows by: who a row is, which says whether it came into the list or was taken out of it, and what it is built from, which builds it again in place when it changes; any `Hash` value is both at once, and an [`Identified`] key names them apart.
pub trait ListKey {
    /// Who the row is.
    fn identity(&self) -> u64;
    /// What the row is built from.
    fn key(&self) -> u64;
}

impl<T: Hash> ListKey for T {
    fn identity(&self) -> u64 {
        hash_key(self)
    }

    fn key(&self) -> u64 {
        hash_key(self)
    }
}

/// A row key in two parts: `id`, who the row is, and `shown`, what it shows. A row whose `shown` changes is built again where it stands, rather than taken out and brought in as another row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identified<Id, Shown> {
    /// Who the row is.
    pub id: Id,
    /// What it shows.
    pub shown: Shown,
}

impl<Id: Hash, Shown: Hash> ListKey for Identified<Id, Shown> {
    fn identity(&self) -> u64 {
        hash_key(&self.id)
    }

    fn key(&self) -> u64 {
        hash_key(&(&self.id, &self.shown))
    }
}

/// A row's identity and key, as a [`ListKey`] gives them.
fn keyed(key: &impl ListKey) -> (u64, u64) {
    (key.identity(), key.key())
}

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
    /// A run of skipped rows, from the row at index `from` up to the next row built, as a single box of their combined height. Keeping the scrollable content the full height is what makes the scrollbar and the wheel behave as if every row were there — which, as far as the user is concerned, they are.
    Gap { from: usize, height: f32 },
    /// The row at index `at`, which is `id` among the list's items and is built from what `key` names.
    Row {
        at: usize,
        id: u64,
        key: u64,
        item: Item,
    },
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

/// The identities of the items a list holds and the keys of the runs of its groups, which a row built or no longer built is looked up in to tell whether its item came into the list or was taken out, or the window only moved.
#[derive(Default)]
struct Present {
    rows: HashSet<u64>,
    groups: HashSet<u64>,
}

/// The items a source last returned, with the run of a group each stands in: rows next to each other in one group make one run, held in one box.
struct Stored<Item> {
    items: Vec<Item>,
    /// The identity of each item, by its index.
    ids: Vec<u64>,
    /// The key of each item, by its index.
    keys: Vec<u64>,
    present: Rc<Present>,
    runs: Vec<Option<usize>>,
    groups: Vec<(u64, RowGroup)>,
}

impl<Item> Default for Stored<Item> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            ids: Vec::new(),
            keys: Vec::new(),
            present: Rc::default(),
            runs: Vec::new(),
            groups: Vec::new(),
        }
    }
}

impl<Item> Stored<Item> {
    /// `items`, each with the identity and the key `key` gives it and in the group `group` says, the runs keyed by their group, its name and how many runs of that group come before, so a group a foreign row splits makes boxes of their own.
    fn new(
        items: Vec<Item>,
        group: impl Fn(&Item) -> Option<RowGroup>,
        key: impl Fn(usize, &Item) -> (u64, u64),
    ) -> Self {
        let (ids, keys): (Vec<u64>, Vec<u64>) = items
            .iter()
            .enumerate()
            .map(|(at, item)| key(at, item))
            .unzip();
        let mut runs = Vec::with_capacity(items.len());
        let mut groups: Vec<(u64, RowGroup)> = Vec::new();
        let mut seen: HashMap<u64, usize> = HashMap::new();
        let mut previous: Option<RowGroup> = None;
        for item in &items {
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
            rows: ids.iter().copied().collect(),
            groups: groups.iter().map(|(key, _)| *key).collect(),
        });
        Self {
            items,
            ids,
            keys,
            present,
            runs,
            groups,
        }
    }

    /// `slots` as the list holds them: the rows of one run of a group, with the spacers between them, held in that run's box, which `boxes` is told the slots of; every other slot held directly.
    fn placed(&self, slots: Vec<Slot<Item>>, boxes: &mut GroupSlots<Item>) -> Vec<Placed<Item>> {
        let mut placed = Vec::with_capacity(slots.len());
        let mut open: Option<(usize, Vec<Slot<Item>>)> = None;
        let mut between: Option<Slot<Item>> = None;
        let mut close = |open: &mut Option<(usize, Vec<Slot<Item>>)>,
                         placed: &mut Vec<Placed<Item>>| {
            if let Some((run, slots)) = open.take() {
                let (key, group) = self.groups[run].clone();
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
                Slot::Row { at, .. } => self.runs[*at],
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
/// Two kinds of row height:
///
/// - [`new`](Self::new) and [`positional`](Self::positional) — **fixed row height**, the fast path. Every row must be `row_height` tall, and the window is worked out by division, with nothing to measure or remember. It is what a `.rsx` `virtual row_height:` loop builds, and the right choice whenever the rows are uniform.
/// - [`measured`](Self::measured) and [`measured_positional`](Self::measured_positional) — **variable row height**. Rows that have never been built stand at an estimate, which starts as the caller's and from then on is the mean height of the rows measured so far, so the scrollbar settles on the list's real length instead of drifting by the same error for every row. Each built row is measured once layout has placed it, and the measurement replaces the estimate in a [`HeightIndex`], so finding the rows on screen stays `O(log n)` however long the list. While the estimates are corrected, by a measurement or by the estimate itself moving, the first row on screen holds still: the scroll offset moves by however much the rows above it turned out taller or shorter than guessed. Bringing a row into view goes through the list's [`VirtualRows`] handle, which knows where unbuilt rows stand.
///
/// And two kinds of row identity, as for [`ReactiveList`]: `new` and `measured` key each row on its item, by a [`ListKey`], and build it from an owned copy, while `positional` and `measured_positional` key it on its index and hand it a live handle on the item now at that index, so a row stays put while the items under it move or change.
///
/// A row whose item came into the list or was taken out of it plays the entrance or the exit its boxes declare, while a row only scrolled into or out of the window comes and goes at once. A keyed list built with [`RunMotion::Unfold`] also opens each run of rows it gains next to each other from no height, and shuts each run it loses back to none, the rows after it moving along.
///
/// `source` still returns every item, but runs only when what it reads changes: every constructor keeps the list it last returned, and a scroll or a moved cursor cuts the new window from that, cloning just the rows it builds — which is why the items must be [`VirtualItem`], any `Clone` type. Producing a `Vec` of plain data is cheap next to what this defers: constructing widgets, decoding images, laying out text.
///
/// A row that has to exist wherever the view is scrolled, the row a keyboard cursor rests on above all, is kept built with [`keep_built`](Self::keep_built).
pub struct VirtualList {
    list: ReactiveList,
    kept: RwSignal<KeptRows>,
}

/// The indexes of the rows a [`VirtualList`] builds wherever the view is, worked out again only when what the caller's set reads changes, so a scroll cuts its window from the set as it last stood.
type KeptRows = Option<Memo<Vec<usize>>>;

impl VirtualList {
    /// A list whose every row is `row_height` tall, building the rows on screen and `overscan` more on each side: until the viewport is laid out, the rows a surface's height of it would show, and every row only where the surface's size is not known either.
    ///
    /// `viewport` is the enclosing scroll area's live window (see [`crate::LayoutScrollArea::new_with`]). `build` constructs one row and receives its index alongside the item, since a virtualized row often wants to know where it sits.
    pub fn new<Item, Key, S, K, B>(
        container_style: LayoutStyle,
        viewport: ScrollViewport,
        row_height: f32,
        overscan: usize,
        source: S,
        key: K,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Key: ListKey + 'static,
        Item: VirtualItem,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        B: Fn(usize, Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        Self::grouped(
            container_style,
            viewport,
            row_height,
            overscan,
            source,
            key,
            |_| None,
            RunMotion::Instant,
            build,
        )
    }

    /// [`new`](Self::new), with each run of rows `group` puts in one [`RowGroup`] held in a box a reader hears as that group, around the rows of it that are built: the rows stack in it as they do in the list, so where each row stands is unchanged. The runs of rows the list gains or loses come and go as `motion` says.
    #[allow(clippy::too_many_arguments)]
    pub fn grouped<Item, Key, S, K, G, B>(
        container_style: LayoutStyle,
        viewport: ScrollViewport,
        row_height: f32,
        overscan: usize,
        source: S,
        key: K,
        group: G,
        motion: RunMotion,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Key: ListKey + 'static,
        Item: VirtualItem,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        G: Fn(&Item) -> Option<RowGroup> + 'static,
        B: Fn(usize, Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        let origin = signal(0.0);
        let kept = signal(None);
        let folds = motion.folds();
        let changed = {
            let (viewport, folds) = (viewport.clone(), folds.clone());
            move |old: Option<&Stored<Item>>, new: &Stored<Item>| {
                if let (Some(folds), Some(old)) = (&folds, old) {
                    let change = Change::between(&old.ids, &new.ids, |_| row_height);
                    let band = fixed_band(&viewport, origin);
                    folds.apply(change, &new.ids, &Uniform(row_height), band);
                }
            }
        };
        let items = stored_items(source, group, move |_, item| keyed(&key(item)), changed);
        let slots = fixed_slots(
            viewport,
            origin,
            kept,
            row_height,
            overscan,
            items,
            folds.clone(),
        );
        let measure = Measure::Fixed(row_height);
        let list = by_value(container_style, slots, origin, measure, folds, items, build)?;
        Ok(Self { list, kept })
    }

    /// [`new`](Self::new) without a key: each row is keyed on its index, and `build` receives a handle on the item now at that index rather than a copy, so the row follows whatever moves into its place.
    pub fn positional<Item, S, B>(
        container_style: LayoutStyle,
        viewport: ScrollViewport,
        row_height: f32,
        overscan: usize,
        source: S,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Item: VirtualItem,
        S: Fn() -> Vec<Item> + 'static,
        B: Fn(usize, ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        let items = stored_items(source, |_| None, |at, _| (at as u64, at as u64), |_, _| {});
        let origin = signal(0.0);
        let kept = signal(None);
        let slots = fixed_slots(viewport, origin, kept, row_height, overscan, items, None);
        let measure = Measure::Fixed(row_height);
        let list = by_handle(container_style, slots, origin, measure, items, build)?;
        Ok(Self { list, kept })
    }

    /// A list whose rows may each be a different height, building the rows on screen and `overscan` px more beyond each edge.
    ///
    /// `rows` is the list's handle onto its heights and its viewport: make it with [`VirtualRows::new`] before building the list, keep a clone wherever a row has to be brought into view, and give each handle to one list only. Rows are stacked as they come, so the column `container_style` lays out should have no `gap` — spacing belongs inside the row, where measuring it counts it.
    ///
    /// A row's height is its laid-out box, margins excluded, and it is remembered by the row's key, so a row that leaves the window and comes back, or moves when the list is filtered, keeps the height it was measured at. A row whose content changes height after it was built is measured again.
    ///
    /// Until the viewport is laid out it builds a surface's height of rows rather than every row, as [`new`](Self::new) does, and only where the surface's size is not known either does it build them all.
    pub fn measured<Item, Key, S, K, B>(
        container_style: LayoutStyle,
        rows: VirtualRows,
        overscan: f32,
        source: S,
        key: K,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Key: ListKey + 'static,
        Item: VirtualItem,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        B: Fn(usize, Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        Self::measured_grouped(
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

    /// [`measured`](Self::measured), with each run of rows `group` puts in one [`RowGroup`] held in a box as [`grouped`](Self::grouped) holds it, and the runs of rows the list gains or loses coming and going as `motion` says. A row opening or shutting is measured at its whole height.
    #[allow(clippy::too_many_arguments)]
    pub fn measured_grouped<Item, Key, S, K, G, B>(
        container_style: LayoutStyle,
        rows: VirtualRows,
        overscan: f32,
        source: S,
        key: K,
        group: G,
        motion: RunMotion,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Key: ListKey + 'static,
        Item: VirtualItem,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        G: Fn(&Item) -> Option<RowGroup> + 'static,
        B: Fn(usize, Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        let kept = signal(None);
        let folds = motion.folds();
        let items = measured_items(
            &rows.0,
            source,
            group,
            move |_, item| keyed(&key(item)),
            folds.clone(),
        );
        let slots = measured_slots(&rows.0, overscan, kept, items, folds.clone());
        let list = by_value(
            container_style,
            slots,
            rows.0.origin,
            Measure::Measured(rows.0),
            folds,
            items,
            build,
        )?;
        Ok(Self { list, kept })
    }

    /// [`measured`](Self::measured) without a key: each row is keyed on its index, and `build` receives a handle on the item now at that index rather than a copy. Heights are remembered by index too, and a row whose new item lays out taller or shorter is measured again.
    pub fn measured_positional<Item, S, B>(
        container_style: LayoutStyle,
        rows: VirtualRows,
        overscan: f32,
        source: S,
        build: B,
    ) -> Result<Self, LayoutError>
    where
        Item: VirtualItem,
        S: Fn() -> Vec<Item> + 'static,
        B: Fn(usize, ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        let kept = signal(None);
        let items = measured_items(
            &rows.0,
            source,
            |_| None,
            |at, _| (hash_key(&at), hash_key(&at)),
            None,
        );
        let slots = measured_slots(&rows.0, overscan, kept, items, None);
        let list = by_handle(
            container_style,
            slots,
            rows.0.origin,
            Measure::Measured(rows.0),
            items,
            build,
        )?;
        Ok(Self { list, kept })
    }

    /// Builds the rows at the indexes `rows` answers wherever the view is scrolled, besides the rows on screen: what a control needs of the row it points a reader at, which has to exist for the reader to hear it.
    ///
    /// A kept row outside the window is built where it stands among all the rows, with a spacer for the rows between it and the window, so the content keeps its true height and the scrollbar its truth; in a measured list it is measured like any other row built. Indexes past the last row, and rows already on screen, are passed over, so `rows` may answer whatever it likes while the items change.
    ///
    /// Rows are named by index rather than by key because a positional list has no key, and a caller following a row by an id of its own finds that row's index among the items it hands the list. `rows` runs again whenever what it reads changes, and only then, so a set that follows a cursor or the items moves with them while a scroll costs it nothing.
    pub fn keep_built(self, rows: impl Fn() -> Vec<usize> + 'static) -> Self {
        self.kept.set(Some(memo(rows)));
        self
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

/// The indexes of the rows `kept` keeps built, read now.
fn kept_rows(kept: RwSignal<KeptRows>) -> Vec<usize> {
    kept.get().map_or_else(Vec::new, |rows| rows.get())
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
                from: next,
                height: gap(next..run.start),
            });
        }
        slots.extend(run.clone().map(&row));
        next = run.end;
    }
    if next < total {
        slots.push(Slot::Gap {
            from: next,
            height: gap(next..total),
        });
    }
    slots
}

/// The stretches of a list, by where its rows stand by index, that are drawn from `top` down `height`, as the runs `folds` plays leave them: the whole of it where nothing plays.
fn drawn_bands(
    folds: &Option<Rc<Folds>>,
    rows: &dyn Heights,
    top: f32,
    height: f32,
) -> Vec<(f32, f32)> {
    match folds {
        Some(folds) => folds.bands(rows, top, height),
        None => vec![(top, height)],
    }
}

/// How much less than their whole height the rows `run` stand now, as the runs `folds` plays leave them.
fn collapsed(folds: &Option<Rc<Folds>>, rows: &dyn Heights, run: Range<usize>) -> f32 {
    folds
        .as_ref()
        .map_or(0.0, |folds| folds.collapsed(rows, run))
}

/// The rows `kept` keeps built and those the runs `folds` plays shut after.
fn held_rows(kept: RwSignal<KeptRows>, folds: &Option<Rc<Folds>>) -> Vec<usize> {
    let mut held = kept_rows(kept);
    if let Some(folds) = folds {
        held.extend(folds.anchors());
    }
    held
}

/// The window of a list whose every row is `row_height` tall, as the runs `folds` plays leave it, and the rows `kept` keeps built, between the spacers standing for the rows around them, each run of a group's rows held in its box.
fn fixed_slots<Item: VirtualItem>(
    viewport: ScrollViewport,
    origin: RwSignal<f32>,
    kept: RwSignal<KeptRows>,
    row_height: f32,
    overscan: usize,
    items: RwSignal<Stored<Item>>,
    folds: Option<Rc<Folds>>,
) -> impl Fn() -> (Vec<Placed<Item>>, GroupSlots<Item>) + 'static {
    let (_, offset_y) = viewport.offset();
    move || {
        let shown = shown_band(&viewport);
        let held = held_rows(kept, &folds);
        let rows = Uniform(row_height);
        items.with(|stored| {
            let items = &stored.items;
            let count = items.len();
            let windows: Vec<Range<usize>> = match shown {
                Some(band) => {
                    let top = offset_y.get() + band.top - origin.get();
                    drawn_bands(&folds, &rows, top, band.height)
                        .into_iter()
                        .map(|(top, height)| {
                            let (first, last) =
                                visible_window(top, height, row_height, count, overscan);
                            first..last
                        })
                        .collect()
                }
                None => std::iter::once(0..count).collect(),
            };
            let slots = slots_around(
                &built_runs(windows, count, held),
                count,
                |skipped| skipped.len() as f32 * row_height - collapsed(&folds, &rows, skipped),
                |at| Slot::Row {
                    at,
                    id: stored.ids[at],
                    key: stored.keys[at],
                    item: items[at].clone(),
                },
            );
            let mut boxes = Vec::new();
            (stored.placed(slots, &mut boxes), boxes)
        })
    }
}

/// The stretch of a fixed list from its own top that is on screen now, top and bottom edge, read without subscribing.
fn fixed_band(viewport: &ScrollViewport, origin: RwSignal<f32>) -> Option<(f32, f32)> {
    untrack(|| {
        let band = shown_band(viewport)?;
        let top = viewport.peek_offset().1 + band.top - origin.peek();
        Some((top, top + band.height))
    })
}

/// The items of a measured list, their keys handed to `rows` so each row's height is remembered under its key, and each change handed to `folds` to play.
fn measured_items<Item: 'static>(
    rows: &Rc<Rows>,
    source: impl Fn() -> Vec<Item> + 'static,
    group: impl Fn(&Item) -> Option<RowGroup> + 'static,
    key: impl Fn(usize, &Item) -> (u64, u64) + 'static,
    folds: Option<Rc<Folds>>,
) -> RwSignal<Stored<Item>> {
    let rows = Rc::clone(rows);
    stored_items(source, group, key, move |old, new| {
        let change = folds.as_ref().zip(old).map(|(_, old)| {
            let heights = rows.heights.borrow();
            Change::between(&old.ids, &new.ids, |at| heights.height(at))
        });
        rows.adopt(new.keys.clone());
        if let (Some(folds), Some(change)) = (&folds, change) {
            let band = rows.band();
            folds.apply(change, &new.ids, &*rows.heights.borrow(), band);
        }
    })
}

/// The window of a list whose rows are measured, as the runs `folds` plays leave it, and the rows `kept` keeps built, between the spacers standing for the rows around them, each run of a group's rows held in its box.
fn measured_slots<Item: VirtualItem>(
    rows: &Rc<Rows>,
    overscan: f32,
    kept: RwSignal<KeptRows>,
    items: RwSignal<Stored<Item>>,
    folds: Option<Rc<Folds>>,
) -> impl Fn() -> (Vec<Placed<Item>>, GroupSlots<Item>) + 'static {
    let (_, offset_y) = rows.viewport.offset();
    let rows = Rc::clone(rows);
    move || {
        rows.revision.get();
        let start = offset_y.get() - (rows.origin.get() - rows.header.get()).max(0.0);
        let shown = shown_band(&rows.viewport);
        let held = held_rows(kept, &folds);
        items.with(|stored| {
            let items = &stored.items;
            let heights = rows.heights.borrow();
            let keys = rows.keys.borrow();
            let count = items.len().min(heights.len());
            let windows: Vec<Range<usize>> = match shown {
                Some(band) => drawn_bands(&folds, &*heights, start + band.top, band.height)
                    .into_iter()
                    .map(|(top, height)| {
                        let (first, last) = heights.window(top, height, overscan);
                        let last = last.min(count);
                        first.min(last)..last
                    })
                    .collect(),
                None => std::iter::once(0..count).collect(),
            };
            let slots = slots_around(
                &built_runs(windows, count, held),
                heights.len(),
                |skipped| {
                    heights.span(skipped.start, skipped.end) - collapsed(&folds, &*heights, skipped)
                },
                |at| Slot::Row {
                    at,
                    id: stored.ids[at],
                    key: keys[at],
                    item: items[at].clone(),
                },
            );
            let mut boxes = Vec::new();
            (stored.placed(slots, &mut boxes), boxes)
        })
    }
}

/// How a list's rows stand by index, for a row to read how far the run it plays with has opened.
#[derive(Clone)]
enum Measure {
    /// Every row this tall.
    Fixed(f32),
    /// Each row as it was measured, read reactively.
    Measured(Rc<Rows>),
}

impl Measure {
    fn read<R>(&self, read: impl FnOnce(&dyn Heights) -> R) -> R {
        match self {
            Self::Fixed(height) => read(&Uniform(*height)),
            Self::Measured(rows) => {
                rows.revision.get();
                read(&*rows.heights.borrow())
            }
        }
    }
}

/// Rows built from an owned copy of their item: a row whose key and index persist is kept as it was built.
fn by_value<Item: VirtualItem>(
    container_style: LayoutStyle,
    slots: impl Fn() -> (Vec<Placed<Item>>, GroupSlots<Item>) + 'static,
    origin: RwSignal<f32>,
    measure: Measure,
    folds: Option<Rc<Folds>>,
    items: RwSignal<Stored<Item>>,
    build: impl Fn(usize, Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<ReactiveList, LayoutError> {
    reconciled(
        container_style,
        slots,
        origin,
        SlotBuilder {
            measure,
            folds,
            items,
            built: Rc::default(),
            before: RefCell::default(),
            latest: RefCell::default(),
            build: Box::new(move |at, item, _| build(at, item)),
            sync: Box::new(|_, _| {}),
        },
    )
}

/// Rows built from a handle on their item, which a kept row's handle follows to the item now in its place.
fn by_handle<Item: VirtualItem>(
    container_style: LayoutStyle,
    slots: impl Fn() -> (Vec<Placed<Item>>, GroupSlots<Item>) + 'static,
    origin: RwSignal<f32>,
    measure: Measure,
    items: RwSignal<Stored<Item>>,
    build: impl Fn(usize, ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<ReactiveList, LayoutError> {
    let values = KeyedValues::new();
    let held = values.clone();
    reconciled(
        container_style,
        slots,
        origin,
        SlotBuilder {
            measure,
            folds: None,
            items,
            built: Rc::default(),
            before: RefCell::default(),
            latest: RefCell::default(),
            build: Box::new(move |at, item, k| build(at, held.hold(item, k))),
            sync: Box::new(move |item, k| values.sync(item, k)),
        },
    )
}

/// How the rows and spacers of a list are built and kept up to date, whether the list holds them directly or a group's box does.
struct SlotBuilder<Item: 'static> {
    measure: Measure,
    /// The runs of rows the list opens and shuts, when it plays them.
    folds: Option<Rc<Folds>>,
    items: RwSignal<Stored<Item>>,
    /// What each row and group box the list holds was built for, by the key the list holds it under, so one no longer built can be told taken out from scrolled away.
    built: Rc<RefCell<HashMap<u64, Built>>>,
    /// The identities the list held when it built its window before the build under way, which tell a row whose item came into the list from one scrolled into the window.
    before: RefCell<Rc<Present>>,
    /// The identities the list holds as of the build under way.
    latest: RefCell<Rc<Present>>,
    build: Box<dyn Fn(usize, Item, u64) -> Result<Box<dyn LayoutItem>, LayoutError>>,
    sync: Box<dyn Fn(&Item, u64)>,
}

impl<Item: VirtualItem> SlotBuilder<Item> {
    fn build(&self, slot: Slot<Item>, k: u64) -> Result<Box<dyn LayoutItem>, LayoutError> {
        match slot {
            Slot::Gap { height, .. } => spacer(height),
            Slot::Row { at, id, key, item } => {
                let row = (self.build)(at, item, k)?;
                self.note(k, Built::Row(id));
                if let Measure::Measured(rows) = &self.measure {
                    rows.watch(at, key, row.layout_node());
                }
                match &self.folds {
                    Some(folds) => fold_cell(folds, &self.measure, id, row),
                    None => Ok(row),
                }
            }
        }
    }

    fn sync(&self, slot: &Slot<Item>, k: u64) {
        if let Slot::Row { item, .. } = slot {
            (self.sync)(item, k);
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

    /// Starts a build of the window: a row is new against the identities the list held at the build before this one.
    fn advance(&self) {
        let now = self.items.peek_with(|stored| Rc::clone(&stored.present));
        let previous = self.latest.replace(now);
        self.before.replace(previous);
    }

    /// Whether the row about to be built for `slot` came into the list, and so plays its entrance, rather than into the window. A spacer has no entrance either way.
    fn arrived(&self, slot: &Slot<Item>) -> bool {
        match slot {
            Slot::Gap { .. } => false,
            Slot::Row { id, .. } => !self.before.borrow().rows.contains(id),
        }
    }

    /// Whether the box about to be built for the run of a group `key` names came into the list with that run, rather than into the window.
    fn group_arrived(&self, key: u64) -> bool {
        !self.before.borrow().groups.contains(&key)
    }

    /// Whether the row or group box held under `k`, which the window no longer holds, went because its item or its group was taken out of the list, and so plays its exit, rather than because it was scrolled out of the window. A spacer has no exit either way, and in a list that plays its runs neither has a row taken out outside a run it plays.
    fn removed(&self, k: u64) -> bool {
        let Some(built) = self.built.borrow().get(&k).copied() else {
            return true;
        };
        self.items.peek_with(|stored| match built {
            Built::Row(id) => {
                !stored.present.rows.contains(&id)
                    && self.folds.as_ref().is_none_or(|folds| folds.plays_exit(id))
            }
            Built::Group(key) => !stored.present.groups.contains(&key),
        })
    }
}

/// `row`, the row `id`, held in a box of its own that the run it opens or shuts with lays out at a share of its height and cuts off there, while the row inside keeps its whole height, which is what is measured of it.
fn fold_cell(
    folds: &Rc<Folds>,
    measure: &Measure,
    id: u64,
    row: Box<dyn LayoutItem>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let cell = Container::new(stacked(), vec![row])?;
    let node = cell.layout_node();
    let share = {
        let (folds, measure) = (Rc::clone(folds), measure.clone());
        memo(move || {
            folds
                .holds(id)
                .then(|| measure.read(|rows| folds.share(id, rows)))
                .flatten()
        })
    };
    effect(move || set_height_share(node, share.get()));
    if let Some(departure) = Departure::current() {
        folds.enroll(id, departure);
    }
    Ok(Box::new(ClippedItem::following(
        Box::new(cell),
        move || share.get().is_some(),
    )))
}

/// What a row or a group box of a windowed list was built for.
#[derive(Clone, Copy)]
enum Built {
    /// The item with this identity.
    Row(u64),
    /// A run of the group with this key.
    Group(u64),
}

fn reconciled<Item: VirtualItem>(
    container_style: LayoutStyle,
    slots: impl Fn() -> (Vec<Placed<Item>>, GroupSlots<Item>) + 'static,
    origin: RwSignal<f32>,
    builder: SlotBuilder<Item>,
) -> Result<ReactiveList, LayoutError> {
    let builder = Rc::new(builder);
    let boxes: RwSignal<GroupSlots<Item>> = signal(Vec::new());
    let (window, made, synced, entered) = (
        Rc::clone(&builder),
        Rc::clone(&builder),
        Rc::clone(&builder),
        Rc::clone(&builder),
    );
    let list = ReactiveList::build_with_sync(
        container_style,
        move || {
            window.advance();
            let (placed, held) = slots();
            boxes.set(held);
            placed
        },
        move |placed, k| match placed {
            Placed::Slot(slot) => made.build(slot, k),
            Placed::Group { key, group } => {
                made.note(k, Built::Group(key));
                group_box(key, group, boxes, Rc::clone(&made))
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
            removed: move |k| builder.removed(k),
        },
    )?;
    follow_origin(origin, list.layout_node());
    Ok(list)
}

/// The box of the run of `group`'s rows `key` names, heard as that group, holding the rows and spacers `boxes` holds under that key: a column with nothing between its rows, so each stands where it would in the list.
fn group_box<Item: VirtualItem>(
    key: u64,
    group: RowGroup,
    boxes: RwSignal<GroupSlots<Item>>,
    builder: Rc<SlotBuilder<Item>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (synced, entered, departing) = (
        Rc::clone(&builder),
        Rc::clone(&builder),
        Rc::clone(&builder),
    );
    let rows = ReactiveList::build_with_sync(
        stacked(),
        move || {
            boxes.with(|boxes| {
                boxes
                    .iter()
                    .find(|(run, _)| *run == key)
                    .map(|(_, slots)| slots.clone())
                    .unwrap_or_default()
            })
        },
        move |slot, k| builder.build(slot, k),
        |slot, _| slot_key(slot),
        move |slot, k| synced.sync(slot, k),
        Churn {
            arrived: move |slot: &Slot<Item>| entered.arrived(slot),
            removed: move |k| departing.removed(k),
        },
    )?;
    let RowGroup { name, role, .. } = group;
    let held = Container::new(stacked(), vec![Box::new(rows)])?
        .role(role)
        .a11y_label(move || name.clone());
    Ok(Box::new(held))
}

/// A column that keeps its height and lays its rows one under the next.
fn stacked() -> LayoutStyle {
    LayoutStyle::column().flex_shrink(0.0)
}

/// Keeps `origin` at where the list `node` starts in the scroll's content: a list drawn below a heading or anything else in the same scroll finds the rows on screen from its own top, not from the content's.
fn follow_origin(origin: RwSignal<f32>, node: NodeId) {
    let Some(rect) = track_layout(node) else {
        return;
    };
    effect(move || {
        let top = rect.get().y;
        if origin.peek() != top {
            origin.set(top);
        }
    });
}

/// What a row or a spacer is reconciled under. A spacer keys on the row it starts at and its height, so a scroll that changes either rebuilds the spacer; a row keys on its index as well as its key, because the same item at a new index sits at a new height.
fn slot_key<Item>(slot: &Slot<Item>) -> u64 {
    match slot {
        Slot::Gap { from, height } => hash_key(&(0u8, *from, height.to_bits())),
        Slot::Row { at, key, .. } => hash_key(&(1u8, *at, *key)),
    }
}

/// What [`VirtualList`] asks of its items: the list the source last returned is kept and each row is built from a clone of its item, so the source runs only when what it reads changes rather than on every scroll. A trait of its own so that a type without `Clone` is told what the list needed it for.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the item of a `virtual` list: its rows are built from clones of the items, so it must implement `Clone`",
    label = "add `#[derive(Clone)]` to this type, or iterate a `Clone` projection of it"
)]
pub trait VirtualItem: Clone + 'static {}

impl<Item: Clone + 'static> VirtualItem for Item {}

/// The items `source` returns, each with the identity and the key `key` gives it and in the group `group` says, taken again whenever what it reads changes, so a window moved by a scroll or a cursor is cut from them without running the source. Each time, `changed` is handed the items the list held, `None` the first time, and those it now holds, before the list sees them.
fn stored_items<Item: 'static>(
    source: impl Fn() -> Vec<Item> + 'static,
    group: impl Fn(&Item) -> Option<RowGroup> + 'static,
    key: impl Fn(usize, &Item) -> (u64, u64) + 'static,
    changed: impl Fn(Option<&Stored<Item>>, &Stored<Item>) + 'static,
) -> RwSignal<Stored<Item>> {
    let items = signal(Stored::default());
    let first = Cell::new(true);
    effect(move || {
        let stored = Stored::new(source(), &group, &key);
        batch(|| {
            untrack(|| match first.replace(false) {
                true => changed(None, &stored),
                false => items.peek_with(|old| changed(Some(old), &stored)),
            });
            items.set(stored);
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

fn hash_key<Key: Hash>(key: &Key) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

fn spacer(height: f32) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(Box::new(StyledContainer::new(
        LayoutStyle::new().height(height).flex_shrink(0.0),
        |_: Rect| RectStyle::default(),
        Vec::new(),
    )?))
}

/// The rows of a [`VirtualList::measured`] list as far as their heights go: where each one stands, built or not, and how to bring one into view.
///
/// A clone is the same handle. Reads answer what is known now — measured heights for rows that have been built, the running estimate for the rest — without subscribing, so they are safe to call from the effect that follows a selection; the positions they give move as rows are measured.
#[derive(Clone)]
pub struct VirtualRows(Rc<Rows>);

struct Rows {
    viewport: ScrollViewport,
    /// Where the list starts in the scroll's content, once laid out: everything a row is placed at is counted from it.
    origin: RwSignal<f32>,
    seed: f32,
    estimate: Cell<f32>,
    header: Cell<f32>,
    heights: RefCell<HeightIndex>,
    keys: RefCell<Vec<u64>>,
    measured: RefCell<HashMap<u64, f32>>,
    measured_total: Cell<f64>,
    /// Bumped whenever a height changes, so the window is worked out again.
    revision: RwSignal<u64>,
    /// A row asked to be brought into view before it had been measured, and the margin it asked for.
    pending: Cell<Option<(usize, f32)>>,
    settling: Cell<bool>,
    estimating: Cell<bool>,
}

impl VirtualRows {
    /// Rows scrolled by `viewport`, the enclosing scroll area's live window (see [`crate::LayoutScrollArea::new_with`]), each standing `estimate` px tall until it is built and measured.
    ///
    /// `estimate` is where the unbuilt rows start: once rows have been measured they stand at the mean of those instead, so the closer it is to a typical row, the less the scrollbar moves while the first screenfuls are measured. The first row on screen holds still either way.
    pub fn new(viewport: ScrollViewport, estimate: f32) -> Self {
        Self(Rc::new(Rows {
            viewport,
            origin: signal(0.0),
            seed: estimate.max(0.0),
            estimate: Cell::new(estimate.max(0.0)),
            header: Cell::new(0.0),
            heights: RefCell::default(),
            keys: RefCell::default(),
            measured: RefCell::default(),
            measured_total: Cell::new(0.0),
            revision: signal(0),
            pending: Cell::new(None),
            settling: Cell::new(false),
            estimating: Cell::new(false),
        }))
    }

    /// Rows that scroll under a header `height` px tall held at the top of the view: a table's column headings. A row brought into view is brought below it; where a row stands is counted from the list's own top, as for any list, the header drawn above the list included.
    pub fn under_header(self, height: f32) -> Self {
        self.0.header.set(height.max(0.0));
        self
    }

    /// How many rows the list has.
    pub fn len(&self) -> usize {
        self.0.heights.borrow().len()
    }

    /// Whether the list has no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Where row `index` starts in the scroll's content.
    pub fn offset_of(&self, index: usize) -> f32 {
        self.0.top() + self.0.heights.borrow().offset_of(index)
    }

    /// How tall row `index` is: measured once it has been built, the current estimate before.
    pub fn height_of(&self, index: usize) -> f32 {
        self.0.heights.borrow().height(index)
    }

    /// The row standing at `offset` in the scroll's content, the first row for an offset in the header or above the list.
    pub fn row_at(&self, offset: f32) -> usize {
        self.0.heights.borrow().row_at(offset - self.0.top())
    }

    /// Where every row starts in the scroll's content and how tall it is, built or not, read reactively: the caller runs again whenever a row is measured, the estimate moves or the list itself moves in the content. What a widget placing every row of a long list needs, a drop target among them among others.
    pub fn spans(&self) -> Vec<(f32, f32)> {
        let rows = &self.0;
        rows.revision.get();
        let top = rows.origin.get().max(rows.header.get());
        let heights = rows.heights.borrow();
        (0..heights.len())
            .map(|index| (top + heights.offset_of(index), heights.height(index)))
            .collect()
    }

    /// The height of every row together: the content the scroll scrolls, less the header.
    pub fn total_height(&self) -> f32 {
        self.0.heights.borrow().total()
    }

    /// Whether row `index` has been measured rather than estimated.
    pub fn is_measured(&self, index: usize) -> bool {
        self.0.is_measured(index)
    }

    /// Scrolls the least distance that brings row `index` fully into view, leaving `margin` px at the edge it arrived from — [`ScrollViewport::reveal`] for a row that may not be built.
    ///
    /// A row not yet measured is brought to where its estimate puts it, and brought into view again once it has been built and measured, so a row taller than guessed does not end up half below the edge. A reveal asked for before the viewport is laid out waits for the first measurement.
    ///
    /// Doesn't subscribe to the scroll offset, for the reason [`ScrollViewport::reveal_rect`] gives.
    pub fn reveal(&self, index: usize, margin: f32) {
        let rows = &self.0;
        if index >= self.len() {
            rows.pending.set(None);
            return;
        }
        rows.pending
            .set((!rows.is_measured(index)).then_some((index, margin)));
        rows.bring_into_view(index, margin);
    }

    /// Makes rows of the list anchors a link can reach whether they are built or not, as [`PageAnchor::page_anchor`](crate::PageAnchor::page_anchor) makes a box one: `anchors` names each anchor and the key of the row it stands for, the key the list was given for that row (its index, in a list keyed by place), and is read again whenever what it reads changes.
    ///
    /// Following one, or arriving at an address that names one, brings its row to the top of the view, below the header and the arrival margin, then the view to the top of every scroll around it, and keeps it there while the rows around it are measured, until the reader moves the page. A name belongs to one row; the anchors are withdrawn when the owner that made them is disposed, so make them where the list is built.
    pub fn page_anchors<Key, Name>(&self, anchors: impl Fn() -> Vec<(Key, Name)> + 'static)
    where
        Key: Hash,
        Name: Into<Arc<str>>,
    {
        let named: Rc<RefCell<HashMap<Arc<str>, u64>>> = Rc::default();
        let held: Rc<RefCell<HashMap<Arc<str>, AnchorRegistration>>> = Rc::default();
        {
            let (rows, named, held) = (Rc::clone(&self.0), Rc::clone(&named), Rc::clone(&held));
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
                            key.is_some_and(|key| rows.reveal_key_at_start(key))
                        }
                    };
                    let registration = register_anchor(&name, reveal);
                    held.borrow_mut().insert(name, registration);
                }
            });
        }
        {
            let (rows, named, held) = (Rc::clone(&self.0), Rc::clone(&named), Rc::clone(&held));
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
    /// Where the first row starts in the scroll's content: the list's own top, below whatever the content draws above it, a header included, and below the header until the list is laid out.
    fn top(&self) -> f32 {
        self.origin.peek().max(self.header.get())
    }

    /// Where, among the rows, the view scrolled to `y` starts showing them: below the header held over its top, counted from the list's own top. Until the list is laid out its top is taken to be the header's bottom, where a list under a header stands.
    fn uncovered(&self, y: f32) -> f32 {
        y - (self.origin.peek() - self.header.get()).max(0.0)
    }

    /// The stretch of the rows from the list's own top that is on screen now, top and bottom edge, read without subscribing.
    fn band(&self) -> Option<(f32, f32)> {
        untrack(|| {
            let band = shown_band(&self.viewport)?;
            let top = self.uncovered(self.viewport.peek_offset().1) + band.top;
            Some((top, top + band.height))
        })
    }

    fn is_measured(&self, index: usize) -> bool {
        let keys = self.keys.borrow();
        keys.get(index)
            .is_some_and(|key| self.measured.borrow().contains_key(key))
    }

    /// Takes the keys of the rows the source now returns, keeping the measurements of the keys still among them. When the change is an edit around a few rows, only those rows are looked up and the index is spliced; when most rows changed, it is built over again. The items arriving after them are what works the window out again.
    fn adopt(&self, keys: Vec<u64>) {
        let spliced = {
            let old = self.keys.borrow();
            self.splice_changes(&old, &keys)
        };
        if !spliced {
            self.rebuild(&keys);
        }
        *self.keys.borrow_mut() = keys;
        self.pending.set(None);
    }

    fn splice_changes(&self, old: &[u64], new: &[u64]) -> bool {
        let shared = old.len().min(new.len());
        let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(new[prefix..].iter().rev())
            .take(shared - prefix)
            .take_while(|(a, b)| a == b)
            .count();
        let removed = &old[prefix..old.len() - suffix];
        let added = &new[prefix..new.len() - suffix];
        if removed.len().max(added.len()) * 2 > old.len().max(new.len()) {
            return false;
        }
        let estimate = self.estimate.get();
        let mut measured = self.measured.borrow_mut();
        let still_there: HashSet<u64> = added.iter().copied().collect();
        for key in removed.iter().filter(|key| !still_there.contains(key)) {
            if let Some(height) = measured.remove(key) {
                self.measured_total
                    .set(self.measured_total.get() - f64::from(height));
            }
        }
        let heights = added
            .iter()
            .map(|key| measured.get(key).copied().unwrap_or(estimate));
        self.heights
            .borrow_mut()
            .splice(prefix, removed.len(), heights);
        true
    }

    fn rebuild(&self, keys: &[u64]) {
        let mut measured = self.measured.borrow_mut();
        let mut kept = HashMap::with_capacity(measured.len().min(keys.len()));
        let mut total = 0.0f64;
        for key in keys {
            if let Some(&height) = measured.get(key)
                && kept.insert(*key, height).is_none()
            {
                total += f64::from(height);
            }
        }
        *measured = kept;
        self.measured_total.set(total);
        let estimate = self.mean_height(measured.len()).round();
        self.estimate.set(estimate);
        *self.heights.borrow_mut() = HeightIndex::new(
            keys.iter()
                .map(|key| measured.get(key).copied().unwrap_or(estimate)),
        );
    }

    fn mean_height(&self, count: usize) -> f32 {
        match count {
            0 => self.seed,
            _ => (self.measured_total.get() / count as f64) as f32,
        }
    }

    /// Measures the row built for `key` at `at` whenever layout places it.
    fn watch(self: &Rc<Self>, at: usize, key: u64, node: NodeId) {
        let Some(rect) = track_layout(node) else {
            return;
        };
        let rows = Rc::clone(self);
        effect(move || {
            let placed = rect.get();
            if placed.width > 0.0 || placed.height > 0.0 {
                let height = layout_reactive::unrounded_height(node).unwrap_or(placed.height);
                rows.record(at, key, height);
            }
        });
    }

    fn record(self: &Rc<Self>, at: usize, key: u64, height: f32) {
        if self.keys.borrow().get(at) != Some(&key) {
            return;
        }
        let previous = self.measured.borrow_mut().insert(key, height);
        self.measured_total.set(
            self.measured_total.get() + f64::from(height) - f64::from(previous.unwrap_or(0.0)),
        );
        let (x, y) = self.viewport.peek_offset();
        let (delta, anchor) = {
            let mut heights = self.heights.borrow_mut();
            let anchor = heights.row_at(self.uncovered(y));
            (heights.set(at, height), anchor)
        };
        if delta != 0.0 {
            batch(|| {
                if at < anchor {
                    self.viewport.scroll_to(x, y + delta);
                }
                self.revision.update(|n| *n = n.wrapping_add(1));
            });
        }
        self.follow_pending();
        self.follow_estimate();
    }

    /// Re-estimates the unbuilt rows once the measurements landing now have all been taken, so a screenful of rows measured together moves the scrollbar once rather than once each.
    fn follow_estimate(self: &Rc<Self>) {
        if self.estimating.replace(true) {
            return;
        }
        let rows = Rc::clone(self);
        after_settle(move || {
            rows.estimating.set(false);
            rows.retarget();
        });
    }

    /// Stands every unmeasured row at the mean of the measured ones to the whole pixel, which is where layout puts a gap so the index and the layout keep agreeing, moving the offset by however far that moved the rows above the first one on screen, so that row stays put. A mean that has moved less than [`ESTIMATE_TOLERANCE`] (and a pixel) from the estimate is left, which is what keeps measuring the rows this brings on screen from nudging the estimate back and forth.
    fn retarget(&self) {
        let mean = self.mean_height(self.measured.borrow().len());
        let current = self.estimate.get();
        if (mean - current).abs() < (current * ESTIMATE_TOLERANCE).max(1.0) {
            return;
        }
        let target = mean.round();
        self.estimate.set(target);
        let (x, y) = self.viewport.peek_offset();
        let (anchor, before) = {
            let heights = self.heights.borrow();
            let anchor = heights.row_at(self.uncovered(y));
            (anchor, heights.offset_of(anchor))
        };
        let after = {
            let measured = self.measured.borrow();
            let keys = self.keys.borrow();
            let mut heights = self.heights.borrow_mut();
            *heights = HeightIndex::new(
                keys.iter()
                    .map(|key| measured.get(key).copied().unwrap_or(target)),
            );
            heights.offset_of(anchor)
        };
        batch(|| {
            if after != before {
                self.viewport.scroll_to(x, y + after - before);
            }
            self.revision.update(|n| *n = n.wrapping_add(1));
        });
        if let Some((index, margin)) = self.pending.get() {
            self.bring_into_view(index, margin);
        }
    }

    /// Brings a pending row into view again once the measurements landing now have all reached it.
    fn follow_pending(self: &Rc<Self>) {
        if self.pending.get().is_none() || self.settling.replace(true) {
            return;
        }
        let rows = Rc::clone(self);
        after_settle(move || {
            rows.settling.set(false);
            if let Some((index, margin)) = rows.pending.get() {
                if rows.is_measured(index) {
                    rows.pending.set(None);
                }
                rows.bring_into_view(index, margin);
            }
        });
    }

    /// The anchors in `named` whose rows stand somewhere else in the content than `placed` remembers, or in a view of another height or margin, `view`, remembering where each stands now: the ones an arrival at them has to follow.
    fn moved_anchors(
        &self,
        named: &HashMap<Arc<str>, u64>,
        placed: &mut HashMap<Arc<str>, (f32, f32, f32)>,
        (height, margin): (f32, f32),
    ) -> Vec<Arc<str>> {
        let at: HashMap<u64, usize> = self
            .keys
            .borrow()
            .iter()
            .enumerate()
            .map(|(index, key)| (*key, index))
            .collect();
        let heights = self.heights.borrow();
        placed.retain(|name, _| named.contains_key(name));
        named
            .iter()
            .filter_map(|(name, key)| {
                let index = *at.get(key)?;
                let place = (self.top() + heights.offset_of(index), height, margin);
                (placed.insert(name.clone(), place) != Some(place)).then(|| name.clone())
            })
            .collect()
    }

    /// Brings the row whose key hashes to `key` to the top of the view, below the header and the arrival margin, then the view to the top of every scroll around it. `false` while the row is not among the rows or the views have not been laid out.
    fn reveal_key_at_start(&self, key: u64) -> bool {
        let Some(index) = self.keys.borrow().iter().position(|at| *at == key) else {
            return false;
        };
        let top = self.top() + self.heights.borrow().offset_of(index) - self.header.get();
        self.viewport.reveal_top_at_start(top).is_some()
            && crate::page_anchor::reveal(self.viewport.area())
    }

    fn bring_into_view(&self, index: usize, margin: f32) {
        if self.viewport.rect().peek().height <= 0.0 {
            return;
        }
        let (top, height) = {
            let heights = self.heights.borrow();
            (
                self.top() + heights.offset_of(index) - self.header.get(),
                heights.height(index),
            )
        };
        let (x, y) = self.viewport.peek_offset();
        if let Some(furthest) = self.viewport.max_offset_y()
            && y > furthest
        {
            self.viewport.scroll_to(x, furthest);
        }
        self.viewport
            .reveal_rect(Rect::new(x, top, 0.0, height + self.header.get()), margin);
    }
}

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

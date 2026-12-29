//! What every list that builds only the rows on screen and walks them with a cursor shares: the controls of the rows that are built, for the cursor to point a reader at, its own row built wherever the view is, and where its rows stand, built or not, for scrolling one into view and paging, and what a list or a table shows while it has no rows.

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use telar::{
    LayoutError, LayoutItem, LayoutStyle, OwnerCell, ReadSignal, RowAlign, RowGroup, RowItem,
    RunMotion, RwSignal, ScrollViewport, Sought, VirtualList, VirtualRows, effect, focus::FocusId,
    on_cleanup, signal,
};

use crate::collections::rows_handle::RowsHandle;
use crate::shared;
use telar::ControlSize;

pub(crate) use empty::with_empty_state;
pub(crate) use paint::{RowState, cursor_ring, row_fill, row_wash};

/// How many rows past each edge of the view are built.
const OVERSCAN: f32 = 4.0;

/// How far past the view's edge a row may end and still count as shown whole when paging: rows are drawn snapped to whole pixels, and the offsets a page is worked out from are sums of fractional heights, so a run of rows that exactly fills the view would otherwise fit or not by rounding noise.
const WHOLE_SLACK: f32 = 0.5;

/// What a list of rows, or a tree of nodes, names each one by: the caller's own id, an enum of the ids it has, anything it can compare and hash, so it never writes its ids out as text for a widget to hand back.
pub trait RowKey: Clone + Eq + Hash + 'static {}

impl<K: Clone + Eq + Hash + 'static> RowKey for K {}

/// Where a cursor stands among rows that may have a head before them, such as a table's column headers: on the head, or on a row named by `T`, its index by default or its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Line<T = usize> {
    /// The head before the first row.
    Head,
    /// The row this names.
    Entry(T),
}

impl<T> Line<T> {
    /// What names the row it stands on, or nothing on the head.
    pub(crate) fn entry(self) -> Option<T> {
        match self {
            Self::Head => None,
            Self::Entry(row) => Some(row),
        }
    }

    /// The same line, naming its row by reference.
    pub(crate) fn as_ref(&self) -> Line<&T> {
        match self {
            Self::Head => Line::Head,
            Self::Entry(row) => Line::Entry(row),
        }
    }
}

/// The presented control of each row that is built, by the key the list names its rows by: what a cursor resting on a row names to a reader, and nothing for a row out of the built window, which the cursor's row never is, since [`RowPlaces::list`] keeps it built.
pub(crate) struct BuiltRows<K: 'static>(RwSignal<HashMap<K, FocusId>>);

impl<K: 'static> Clone for BuiltRows<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: 'static> Copy for BuiltRows<K> {}

impl<K: Clone + Eq + Hash + 'static> BuiltRows<K> {
    pub(crate) fn new() -> Self {
        Self(signal(HashMap::new()))
    }

    /// The control of the row `key` names, while it is built, subscribing the caller to the rows coming and going.
    pub(crate) fn get(&self, key: &K) -> Option<FocusId> {
        self.0.with(|built| built.get(key).copied())
    }

    /// Records `row` as the control of the row `key` names, until the row is dropped. Call it while the row is built, so the withdrawal belongs to it.
    pub(crate) fn track(&self, key: K, row: FocusId) {
        self.0.update(|built| {
            built.insert(key.clone(), row);
        });
        let built = *self;
        on_cleanup(move || built.dropped(&key, row));
    }

    /// A row rebuilt under the same key registers before the old one drops, so only the control recorded now is withdrawn.
    fn dropped(&self, key: &K, row: FocusId) {
        if self.0.is_alive() && self.0.peek_with(|built| built.get(key) == Some(&row)) {
            self.0.update(|built| {
                built.remove(key);
            });
        }
    }
}

/// How far past the edges of the view a list builds its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Overscan {
    /// As far as this many rows of the list's row height take.
    Rows(usize),
    /// All of them, with the list off screen too: a table's, whose reader walks only the rows that exist.
    All,
}

/// Where the rows of a list that builds only those on screen stand in its scroll, built or not: each at the list's row height, or, for rows that may differ, each at the height it was measured at once built and at the row height until then.
///
/// Fixed rows are exact: every row stands where multiplying puts it, built or not, so a page or a reveal lands where it says and the scrollbar never moves under the reader, with nothing to watch or remember. Measured rows know a row's height only once it is built, so a page over rows not yet built is counted at the row height and the scrollbar moves as rows are measured, and each built row is watched; a tree or a table measures only when its rows can be taller than one line, and a list always does, since the rules between its rows are not a row tall.
#[derive(Clone, Copy)]
pub(crate) struct RowPlaces {
    scroll: Scroll,
    /// The size of the list the rows are drawn at, which a wrapping row's padding follows.
    size: ControlSize,
    row_height: f32,
    header: f32,
    /// Whether each row stands at the height it was measured at rather than at the row height.
    measured: bool,
    /// Made as they are first asked for, once the scroll is built.
    rows: OwnerCell<Option<VirtualRows<()>>>,
    /// Whether a row may run onto more lines than one, growing to hold them.
    wraps: bool,
    /// How the rows the list gains or loses next to each other come and go.
    runs: RunMotion,
}

/// The scroll the rows stand in.
#[derive(Clone, Copy)]
enum Scroll {
    Built(OwnerCell<ScrollViewport>),
    /// Written as the scroll is built, before the rows in it are.
    Awaited(RwSignal<Option<ScrollViewport>>),
}

impl RowPlaces {
    /// Rows of `viewport` in a list of `size`, every one `row_height` tall.
    pub(crate) fn fixed(viewport: ScrollViewport, size: ControlSize, row_height: f32) -> Self {
        Self::over(
            Scroll::Built(OwnerCell::new(viewport)),
            size,
            row_height,
            false,
        )
    }

    fn over(scroll: Scroll, size: ControlSize, row_height: f32, measured: bool) -> Self {
        Self {
            scroll,
            size,
            row_height,
            header: 0.0,
            measured,
            rows: OwnerCell::new(None),
            wraps: false,
            runs: RunMotion::Instant,
        }
    }

    /// Rows of `viewport` in a list of `size`, at least `row_height` tall, wrapping and measured when `varying`, else [`fixed`](Self::fixed).
    pub(crate) fn new(
        viewport: ScrollViewport,
        size: ControlSize,
        row_height: f32,
        varying: bool,
    ) -> Self {
        match varying {
            true => Self::measured(viewport, size, row_height, true),
            false => Self::fixed(viewport, size, row_height),
        }
    }

    /// Rows of `viewport` in a list of `size`, each measured once built and standing at `row_height` until then, so rows of different kinds may differ: a row the cursor stops on is `row_height` tall, or at least that when it `wraps` onto more lines, and a rule is as tall as it draws.
    pub(crate) fn measured(
        viewport: ScrollViewport,
        size: ControlSize,
        row_height: f32,
        wraps: bool,
    ) -> Self {
        Self {
            wraps,
            ..Self::over(
                Scroll::Built(OwnerCell::new(viewport)),
                size,
                row_height,
                true,
            )
        }
    }

    /// Rows as [`measured`](Self::measured) stands them, of the scroll `view` receives as it is built, for a state made before the view it is drawn in.
    pub(crate) fn awaiting(
        view: RwSignal<Option<ScrollViewport>>,
        size: ControlSize,
        row_height: f32,
        wraps: bool,
    ) -> Self {
        Self {
            wraps,
            ..Self::over(Scroll::Awaited(view), size, row_height, true)
        }
    }

    /// Rows under a header `height` px tall held at the top of the view: a table's column headings.
    pub(crate) fn under_header(self, height: f32) -> Self {
        Self {
            rows: OwnerCell::new(None),
            header: height,
            ..self
        }
    }

    /// Rows whose runs gained or lost together, a branch's children as it opens or shuts, open their height and shut it again at the pace of a body under a header, as [`RunMotion::Unfold`] says.
    pub(crate) fn unfolding(self) -> Self {
        Self {
            runs: RunMotion::Unfold(shared::motion::unfolding()),
            ..self
        }
    }

    pub(crate) fn viewport(&self) -> ScrollViewport {
        match self.scroll {
            Scroll::Built(viewport) => viewport.get(),
            Scroll::Awaited(view) => view
                .peek()
                .expect("rows are asked where they stand once the scroll they are in is built"),
        }
    }

    /// Whether the scroll the rows stand in is built, subscribing the caller to it.
    pub(crate) fn is_built(&self) -> bool {
        match self.scroll {
            Scroll::Built(_) => true,
            Scroll::Awaited(view) => view.with(Option::is_some),
        }
    }

    fn rows(&self) -> VirtualRows<()> {
        if let Some(rows) = self.rows.get() {
            return rows;
        }
        let viewport = self.viewport();
        let rows = match self.measured {
            true => VirtualRows::measured(viewport, self.row_height),
            false => VirtualRows::fixed(viewport, self.row_height),
        };
        let rows = match self.header > 0.0 {
            true => rows.under_header(self.header),
            false => rows,
        };
        self.rows.update(|held| *held = Some(rows.clone()));
        rows
    }

    /// The size of the list the rows are drawn at.
    pub(crate) fn size(&self) -> ControlSize {
        self.size
    }

    /// Whether the rows are measured, and so may each be a different height.
    pub(crate) fn is_measured(&self) -> bool {
        self.measured
    }

    /// How tall a row stands, for rows on one line: exactly the list's row height. `None` for rows that wrap, which stand at least as tall as it ([`min_height`](Self::min_height)) and grow to hold what runs onto more lines, kept off the row's top and bottom edges by [`pad_y`](Self::pad_y).
    pub(crate) fn height(&self) -> Option<f32> {
        (!self.wraps).then_some(self.row_height)
    }

    /// The least a row stands at, for rows that wrap.
    pub(crate) fn min_height(&self) -> Option<f32> {
        self.wraps.then_some(self.row_height)
    }

    /// The space between a row's top and bottom edges and what it says, for rows that wrap: the step between rows.
    pub(crate) fn pad_y(&self) -> f32 {
        match self.wraps {
            false => 0.0,
            true => shared::gap_sm(self.size),
        }
    }

    /// How far past the edges of the view rows are built, so a step of the wheel or of the cursor finds them there.
    pub(crate) fn overscan(&self) -> f32 {
        OVERSCAN * self.row_height
    }

    /// A row's box at the list's row height: exactly it for rows on one line, and at least it for rows that wrap, which grow to hold what runs onto more lines, kept off the row's top and bottom edges by the step between rows.
    pub(crate) fn sized(&self, style: LayoutStyle) -> LayoutStyle {
        match self.wraps {
            false => style.height(self.row_height),
            true => style
                .min_height(self.row_height)
                .pad_y(shared::gap_sm(self.size)),
        }
    }

    /// The list of `source`'s items, building only those on screen and what `overscan` says beyond each edge, and the row `cursor` names wherever the view is, so the cursor always points a reader at a row that exists. Each run of rows `group` puts in one group is held in a box a reader hears as that group, however few of its rows are built.
    pub(crate) fn list<Item, Key, S, K, G, B>(
        &self,
        overscan: Overscan,
        source: S,
        key: K,
        group: G,
        build: B,
        cursor: impl Fn() -> Option<Key> + 'static,
    ) -> Result<VirtualList, LayoutError>
    where
        Key: Hash + 'static,
        Item: RowItem,
        S: Fn() -> Vec<Item> + 'static,
        K: Fn(&Item) -> Key + 'static,
        G: Fn(&Item) -> Option<RowGroup> + 'static,
        B: Fn(ReadSignal<Item>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    {
        let rows = self.keyed();
        let (source, key) = (Rc::new(source), Rc::new(key));
        let beyond = match overscan {
            Overscan::Rows(beyond) => {
                rows.keep_built(move || cursor().into_iter().collect());
                beyond as f32 * self.row_height
            }
            Overscan::All => {
                let (source, key) = (Rc::clone(&source), Rc::clone(&key));
                rows.keep_built(move || source().iter().map(|item| key(item)).collect());
                0.0
            }
        };
        VirtualList::grouped(
            LayoutStyle::column(),
            rows,
            beyond,
            move || source(),
            move |item: &Item| key(item),
            group,
            self.runs,
            move |_, item| build(item),
        )
    }

    /// Scrolls the least distance down or up that brings row `index` fully into view below the header, built or not.
    pub(crate) fn show(&self, index: usize) {
        self.rows().go_to_index(index, RowAlign::Nearest, 0.0);
    }

    /// The rows, named by the keys [`list`](Self::list) lists them by: what brings one into view, or keeps one built.
    pub(crate) fn keyed<Key: Hash + 'static>(&self) -> VirtualRows<Key> {
        self.rows().rekeyed()
    }

    /// Goes to each row `handle` is asked for, wherever `seek` finds it in what the list shows its rows from.
    pub(crate) fn led_by<K: RowKey, Key: Hash + 'static>(
        &self,
        handle: Option<RowsHandle<K>>,
        seek: impl Fn(&K) -> Sought<Key> + 'static,
    ) {
        let Some(handle) = handle else {
            return;
        };
        let (places, seek) = (*self, Rc::new(seek));
        effect(move || {
            if !places.is_built() {
                return;
            }
            if let Some(wanted) = handle.take() {
                let (seek, row) = (Rc::clone(&seek), wanted.row);
                places
                    .keyed()
                    .go_to_sought(move || seek(&row), wanted.align, wanted.margin);
            }
        });
    }

    /// Where Page Down (`forward`) or Page Up takes the cursor from `from` among `count` rows: on by as many rows as the view shows whole under the header, counting a row not yet built at the row height, and at least one. Going up from a row a page or less below the header reaches the header, and a list without one stops at its first row; `None` while there are no rows.
    pub(crate) fn page(&self, from: Line, count: usize, forward: bool) -> Option<Line> {
        let last = count.checked_sub(1)?;
        let view = self.viewport().rect().peek().height - self.header;
        if forward {
            let reach = match from {
                Line::Head => self.header,
                Line::Entry(at) => self.top(at) + self.height_of(at),
            } + view;
            let at = self.rows().row_at(reach);
            let at = match self.top(at) + self.height_of(at) > reach + WHOLE_SLACK {
                true => at.checked_sub(1),
                false => Some(at),
            };
            let next = from.entry().map_or(0, |from| from + 1);
            return Some(Line::Entry(at.map_or(next, |at| at.max(next)).min(last)));
        }
        let Line::Entry(from) = from else {
            return Some(Line::Head);
        };
        let from = from.min(last);
        let reach = self.top(from) - view;
        if from == 0 || reach <= 0.0 {
            return Some(match self.header > 0.0 {
                true => Line::Head,
                false => Line::Entry(0),
            });
        }
        let at = self.rows().row_at(reach);
        let at = match self.top(at) < reach - WHOLE_SLACK {
            true => at + 1,
            false => at,
        };
        Some(Line::Entry(at.min(from - 1)))
    }

    /// How tall a one-line row's content stands: the whole row for rows on one line, and for rows that wrap what [`sized`](Self::sized) leaves inside its padding.
    pub(crate) fn line_height(&self) -> f32 {
        match self.wraps {
            false => self.row_height,
            true => (self.row_height - shared::gap_sm(self.size) * 2.0).max(0.0),
        }
    }

    /// How a row's text breaks: onto more lines for rows that wrap, which grow to hold them, and on one line cut off where the row ends otherwise.
    pub(crate) fn text_wrap(&self) -> telar::TextWrap {
        match self.wraps {
            true => telar::TextWrap::Wrap,
            false => telar::TextWrap::NoWrap,
        }
    }

    /// Where row `index` starts below the first row's top, and how tall it is, built or not: a measured row not yet built stands at the estimate.
    pub(crate) fn span(&self, index: usize) -> (f32, f32) {
        (self.top(index) - self.header, self.height_of(index))
    }

    fn top(&self, index: usize) -> f32 {
        self.rows().offset_of(index)
    }

    fn height_of(&self, index: usize) -> f32 {
        self.rows().height_of(index)
    }
}

mod paint {
    use telar::{BorderRadius, Color, FocusRing, Reactive, RectStyle, ShapeStyle, Tone};

    use crate::collections::list::item::{tint, tinted};
    use crate::shared::{self, Wash};

    /// What a row of a list walked by a cursor is showing: chosen, and under the pointer.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) struct RowState {
        pub(crate) selected: bool,
        pub(crate) hovered: bool,
    }

    /// A row's paint, in a corner of `radius`: the selection's wash, else the pointer's, at the theme's strengths and in the list's `tone`, the theme's own washes for `ink`.
    pub(crate) fn row_wash(radius: f32, tone: &Reactive<Tone>, state: RowState) -> RectStyle {
        let style = RectStyle::default().with_radius(BorderRadius::all(radius));
        match row_fill(tone, state) {
            Some(fill) => style.with_fill(fill),
            None => style,
        }
    }

    /// What a row is washed with: the selection's wash, else the pointer's, at the theme's strengths and in the list's `tone`, the theme's own washes for `ink`; nothing on a row neither chosen nor under the pointer.
    pub(crate) fn row_fill(tone: &Reactive<Tone>, state: RowState) -> Option<Color> {
        match state {
            RowState { selected: true, .. } => Some(tinted(tone, Wash::Held)),
            RowState { hovered: true, .. } => Some(tinted(tone, Wash::Hover)),
            _ => None,
        }
    }

    /// The ring round the row the keyboard's cursor rests on, its band in the list's `tone` unless that is `ink`, so the cursor and the selection read apart when they are on different rows.
    pub(crate) fn cursor_ring(tone: &Reactive<Tone>) -> FocusRing {
        let ring = shared::focus_ring();
        ring.with_band(tint(tone).unwrap_or(ring.band))
    }
}

mod empty {
    use std::cell::Cell;

    use telar::{Children, ControlSize, LayoutError, LayoutItem, Reactive};

    use crate::EmptyContent;
    use crate::feedback::empty_state::rows_or_empty::{RowsOrEmptyProps, rows_or_empty};

    /// `scroll`, a list or a table of `size`, beside the empty state [`rows_or_empty`] shows while `no_rows` answers `true`.
    pub(crate) fn with_empty_state(
        size: ControlSize,
        scroll: Box<dyn LayoutItem>,
        no_rows: impl Fn() -> bool + 'static,
        kept: f32,
        empty: EmptyContent,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let scroll = Cell::new(Some(scroll));
        rows_or_empty(
            RowsOrEmptyProps::props()
                .size(size)
                .nothing(Reactive::of(no_rows))
                .kept(kept)
                .empty(empty)
                .children(Children::one(move || {
                    Ok(scroll.take().expect("a list's scroll is placed once"))
                }))
                .build(),
        )
    }
}

#[cfg(test)]
#[path = "rows.test.rs"]
mod tests;

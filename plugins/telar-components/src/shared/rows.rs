//! What every list that builds only the rows on screen and walks them with a cursor shares: the controls of the rows that are built, for the cursor to point a reader at, its own row built wherever the view is, and where its rows stand, built or not, for scrolling one into view and paging, and what a list or a table shows while it has no rows.

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use telar::{
    LayoutError, LayoutItem, LayoutStyle, ReadSignal, RowAlign, RowGroup, RowItem, RunMotion,
    RwSignal, ScrollViewport, Sought, VirtualList, VirtualRows, effect, focus::FocusId, on_cleanup,
    signal,
};

use crate::collections::rows_handle::RowsHandle;
use crate::shared;
use telar::ControlSize;

pub(crate) use empty::with_empty_state;
pub(crate) use paint::{RowState, cursor_ring, row_wash};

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
#[derive(Clone)]
pub(crate) struct RowPlaces {
    viewport: ScrollViewport,
    /// The size of the list the rows are drawn at, which a wrapping row's padding follows.
    size: ControlSize,
    row_height: f32,
    header: f32,
    rows: VirtualRows<()>,
    /// Whether a row may run onto more lines than one, growing to hold them.
    wraps: bool,
    /// How the rows the list gains or loses next to each other come and go.
    runs: RunMotion,
}

impl RowPlaces {
    /// Rows of `viewport` in a list of `size`, every one `row_height` tall.
    pub(crate) fn fixed(viewport: ScrollViewport, size: ControlSize, row_height: f32) -> Self {
        let rows = VirtualRows::fixed(viewport.clone(), row_height);
        Self::over(rows, viewport, size, row_height)
    }

    fn over(
        rows: VirtualRows<()>,
        viewport: ScrollViewport,
        size: ControlSize,
        row_height: f32,
    ) -> Self {
        Self {
            viewport,
            size,
            row_height,
            header: 0.0,
            rows,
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
        let rows = VirtualRows::measured(viewport.clone(), row_height);
        Self {
            wraps,
            ..Self::over(rows, viewport, size, row_height)
        }
    }

    /// Rows under a header `height` px tall held at the top of the view: a table's column headings.
    pub(crate) fn under_header(self, height: f32) -> Self {
        Self {
            rows: self.rows.under_header(height),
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

    pub(crate) fn viewport(&self) -> &ScrollViewport {
        &self.viewport
    }

    /// The size of the list the rows are drawn at.
    pub(crate) fn size(&self) -> ControlSize {
        self.size
    }

    /// Whether the rows are measured, and so may each be a different height.
    pub(crate) fn is_measured(&self) -> bool {
        self.rows.row_height().is_none()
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
        self.rows.go_to_index(index, RowAlign::Nearest, 0.0);
    }

    /// The rows, named by the keys [`list`](Self::list) lists them by: what brings one into view, or keeps one built.
    pub(crate) fn keyed<Key: Hash + 'static>(&self) -> VirtualRows<Key> {
        self.rows.rekeyed()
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
        let (rows, seek) = (self.keyed(), Rc::new(seek));
        effect(move || {
            if let Some(wanted) = handle.take() {
                let (seek, row) = (Rc::clone(&seek), wanted.row);
                rows.go_to_sought(move || seek(&row), wanted.align, wanted.margin);
            }
        });
    }

    /// Where Page Down (`forward`) or Page Up takes the cursor from `from` among `count` rows: on by as many rows as the view shows whole under the header, counting a row not yet built at the row height, and at least one. Going up from a row a page or less below the header reaches the header, and a list without one stops at its first row; `None` while there are no rows.
    pub(crate) fn page(&self, from: Line, count: usize, forward: bool) -> Option<Line> {
        let last = count.checked_sub(1)?;
        let view = self.viewport.rect().peek().height - self.header;
        if forward {
            let reach = match from {
                Line::Head => self.header,
                Line::Entry(at) => self.top(at) + self.height_of(at),
            } + view;
            let at = self.rows.row_at(reach);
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
        let at = self.rows.row_at(reach);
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
        self.rows.offset_of(index)
    }

    fn height_of(&self, index: usize) -> f32 {
        self.rows.height_of(index)
    }
}

mod paint {
    use telar::{BorderRadius, FocusRing, Reactive, RectStyle, ShapeStyle, Tone};

    use crate::collections::list::list::{tint, tinted};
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
        if state.selected {
            style.with_fill(tinted(tone, Wash::Held))
        } else if state.hovered {
            style.with_fill(tinted(tone, Wash::Hover))
        } else {
            style
        }
    }

    /// The ring round the row the keyboard's cursor rests on, its band in the list's `tone` unless that is `ink`, so the cursor and the selection read apart when they are on different rows.
    pub(crate) fn cursor_ring(tone: &Reactive<Tone>) -> FocusRing {
        let ring = shared::focus_ring();
        ring.with_band(tint(tone).unwrap_or(ring.band))
    }
}

mod empty {
    use std::rc::Rc;

    use telar::{
        AlignItems, Container, JustifyContent, LayoutError, LayoutItem, LayoutStyle, box_item,
    };

    use crate::feedback::empty_state::host::{EmptyContent, hosted};
    use telar::ControlSize;

    /// What a list or a table of `size` that has no rows is wrapped in to say so: `scroll`, the list itself, and under it, while `no_rows` answers `true`, the empty state `empty` holds, else one titled by the localized `telar_components.nothing_to_show`, beside the status that says its title.
    ///
    /// While empty, the list keeps only `kept` px, its header row or for a list without one a row's height, so it still has a box to hold focus in, and the empty state takes the rest, centered. Beside the list rather than over it, since a list box or a grid holds nothing but its rows; and the status is there all along, so a reader hears the title when the last row goes.
    pub(crate) fn with_empty_state(
        size: ControlSize,
        scroll: Box<dyn LayoutItem>,
        no_rows: impl Fn() -> bool + 'static,
        kept: f32,
        empty: EmptyContent,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let no_rows: Rc<dyn Fn() -> bool> = Rc::new(no_rows);
        let frame = {
            let no_rows = no_rows.clone();
            move || match no_rows() {
                true => LayoutStyle::column().height(kept).shrink(0.0),
                false => LayoutStyle::column().grow(1.0).min_height(0.0),
            }
        };
        let rows = Container::new(frame(), vec![scroll])?.styled_by(frame);
        let shown = no_rows.clone();
        let (status, message) = hosted(size, move || shown(), empty)?;
        let place = move || match no_rows() {
            true => LayoutStyle::column()
                .grow(1.0)
                .align(AlignItems::CENTER)
                .justify(JustifyContent::CENTER),
            false => LayoutStyle::column(),
        };
        let place = Container::new(place(), vec![status, message])?.styled_by(place);
        let root = Container::new(
            LayoutStyle::column().grow(1.0).min_height(0.0),
            vec![box_item(rows), box_item(place)],
        )?;
        Ok(box_item(root))
    }
}

#[cfg(test)]
#[path = "rows.test.rs"]
mod tests;

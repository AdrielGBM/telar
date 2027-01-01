//! What every list that builds only the rows on screen and walks them with a cursor shares: the controls of the rows that are built, for the cursor to point a reader at, its own row built wherever the view is, and where its rows stand, built or not, for scrolling one into view and paging.

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use telar::{
    Chord, Key, NodeId, OwnerCell, OwnerId, RowAlign, RunMotion, RwSignal, ScrollViewport, Sought,
    VirtualRows, chord_pressed, effect, focus::FocusId, on_cleanup, owner_in_force, signal,
    with_owner,
};

use crate::collections::rows_handle::RowsHandle;
use crate::shared;
use telar::ControlSize;

pub(crate) use paint::{RowState, cursor_ring, row_fill};

/// How many rows past each edge of the view are built.
const OVERSCAN: f32 = 4.0;

/// Whether the key being pressed asks a list of several choices to choose them all: A with the primary modifier alone held.
pub(crate) fn selects_all() -> bool {
    chord_pressed(&Chord::new(Key::Char('a')).with_primary())
}

/// How far past the view's edge a row may end and still count as shown whole when paging: rows are drawn snapped to whole pixels, and the offsets a page is worked out from are sums of fractional heights, so a run of rows that exactly fills the view would otherwise fit or not by rounding noise.
const WHOLE_SLACK: f32 = 0.5;

/// What a list of rows, or a tree of nodes, names each one by: the caller's own id, an enum of the ids it has, anything it can compare and hash, so it never writes its ids out as text for a widget to hand back.
pub trait RowKey: Clone + Eq + Hash + 'static {}

impl<K: Clone + Eq + Hash + 'static> RowKey for K {}

/// What the rows of a grid of columns are named by.
pub(crate) trait GridRow: RowKey {
    /// Whether the row is one cell, the same whichever column the cursor comes along.
    fn is_one_cell(&self) -> bool;
}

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

/// What holds the presented control of each row that is built, by the key the list names its rows by: what a cursor resting on a row names to a reader, and nothing for a row out of the built window, which the cursor's row never is, since a list keeps it built.
pub(crate) struct BuiltRows<K: 'static>(RwSignal<HashMap<K, RwSignal<Option<FocusId>>>>);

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
        self.0.with(|built| built.get(key).copied())?.get()
    }

    /// Records `control` as what holds the control of the row `key` names, until the row is dropped. Call it while the row is built, so the withdrawal belongs to it.
    pub(crate) fn track(&self, key: K, control: RwSignal<Option<FocusId>>) {
        self.0.update(|built| {
            built.insert(key.clone(), control);
        });
        let built = *self;
        on_cleanup(move || built.dropped(&key, control));
    }

    /// A row rebuilt under the same key registers before the old one drops, so only the control recorded now is withdrawn.
    fn dropped(&self, key: &K, control: RwSignal<Option<FocusId>>) {
        if self.0.is_alive() && self.0.peek_with(|built| built.get(key) == Some(&control)) {
            self.0.update(|built| {
                built.remove(key);
            });
        }
    }
}

/// How tall the rows of a list stand, and what is held over them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Stance {
    /// How tall a row on one line is, and the least any other the cursor stops on is.
    pub(crate) row_height: f32,
    /// How tall the header held at the top of the view is.
    pub(crate) header: f32,
    /// How tall the footer held at the bottom of the view is. What brings a row into view stops clear of it by the [arrival margin](ScrollViewport::arrival_margin) of the scroll.
    pub(crate) footer: f32,
    /// Whether each row stands at the height it was measured at rather than at the row height.
    pub(crate) measured: bool,
    /// Whether a row may run onto more lines than one, growing to hold them.
    pub(crate) wraps: bool,
}

/// Where the rows of a list that builds only those on screen stand in its scroll, built or not: each at the list's row height, or, for rows that may differ, each at the height it was measured at once built and at the row height until then.
///
/// Fixed rows are exact: every row stands where multiplying puts it, built or not, so a page or a reveal lands where it says and the scrollbar never moves under the reader, with nothing to watch or remember. Measured rows know a row's height only once it is built, so a page over rows not yet built is counted at the row height and the scrollbar moves as rows are measured, and each built row is watched; a tree or a table measures only when its rows can be taller than one line, and a list always does, since the rules between its rows are not a row tall.
#[derive(Clone, Copy)]
pub(crate) struct RowPlaces {
    /// The scroll the rows stand in, written as it is built, before the rows in it are.
    view: RwSignal<Option<ScrollViewport>>,
    /// The size of the list the rows are drawn at, which a wrapping row's padding follows.
    size: ControlSize,
    stance: OwnerCell<Stance>,
    /// Made as they are first asked for, once the scroll is built, beside the box of that scroll: one built anew holds others.
    rows: OwnerCell<Option<(NodeId, VirtualRows<()>)>>,
    /// What the list is built under, which its places go with rather than with the loop of rows that first asks for them.
    owner: Option<OwnerId>,
    /// How the rows the list gains or loses next to each other come and go.
    runs: RunMotion,
}

impl RowPlaces {
    /// Rows in a list of `size`, every one `row_height` tall, of the scroll `view` receives as it is built, before the rows in it are.
    pub(crate) fn fixed(
        view: RwSignal<Option<ScrollViewport>>,
        size: ControlSize,
        row_height: f32,
    ) -> Self {
        let stance = Stance {
            row_height,
            ..Stance::default()
        };
        Self::standing(view, size, stance)
    }

    /// Rows in a list of `size` standing as `stance` says in the scroll `view` receives as it is built.
    pub(crate) fn standing(
        view: RwSignal<Option<ScrollViewport>>,
        size: ControlSize,
        stance: Stance,
    ) -> Self {
        Self {
            view,
            size,
            stance: OwnerCell::new(stance),
            rows: OwnerCell::new(None),
            owner: owner_in_force(),
            runs: RunMotion::Instant,
        }
    }

    /// Rows at least `row_height` tall, wrapping and [`measured`](Self::measured) when `varying`, else [`fixed`](Self::fixed).
    pub(crate) fn new(
        view: RwSignal<Option<ScrollViewport>>,
        size: ControlSize,
        row_height: f32,
        varying: bool,
    ) -> Self {
        match varying {
            true => Self::measured(view, size, row_height, true),
            false => Self::fixed(view, size, row_height),
        }
    }

    /// Rows each measured once built and standing at `row_height` until then, so rows of different kinds may differ: a row the cursor stops on is `row_height` tall, or at least that when it `wraps` onto more lines, and a rule is as tall as it draws.
    pub(crate) fn measured(
        view: RwSignal<Option<ScrollViewport>>,
        size: ControlSize,
        row_height: f32,
        wraps: bool,
    ) -> Self {
        let stance = Stance {
            row_height,
            measured: true,
            wraps,
            ..Stance::default()
        };
        Self::standing(view, size, stance)
    }

    /// Stands the rows as `stance` says from now on, for a list whose loop of rows is built again right after: rows that stand so already stay as they are. The view goes on showing what it showed, the row at its top, or where the keyboard's row `held` is in view, that one as far down as it was.
    pub(crate) fn stand(&self, stance: Stance, held: Option<usize>) {
        let before = self.stance.get();
        if before == stance {
            return;
        }
        // Rows that only come to be measured count as tall as they stood until they are, and move nothing.
        let moves = (before.row_height, before.header) != (stance.row_height, stance.header);
        let built = moves && telar::untrack(|| self.is_built());
        let shown = built.then(|| self.shown(held)).flatten();
        self.stance.update(|now| *now = stance);
        self.rows.update(|rows| *rows = None);
        if let Some((row, align, margin)) = shown {
            self.rows().go_to_index(row, align, margin);
        }
    }

    /// The row that keeps the view where it is as the rows come to stand another way, and where in the view it is, `None` where nothing needs to be brought anywhere.
    fn shown(&self, held: Option<usize>) -> Option<(usize, RowAlign, f32)> {
        let (_, scrolled) = self.viewport().peek_offset();
        let stance = self.stance.get();
        let top = scrolled + stance.header;
        let end = scrolled + self.viewport().rect().peek().height - stance.footer;
        let in_view = |row: &usize| {
            let start = self.top(*row);
            start + WHOLE_SLACK >= top && start + self.height_of(*row) <= end + WHOLE_SLACK
        };
        let held = held.filter(in_view);
        match (held, scrolled > 0.0) {
            (Some(row), true) => Some((row, RowAlign::Start, self.top(row) - top)),
            (Some(row), false) => Some((row, RowAlign::Nearest, 0.0)),
            (None, true) => Some((self.rows().row_at(top), RowAlign::Start, 0.0)),
            (None, false) => None,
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
        self.view
            .peek()
            .expect("rows are asked where they stand once the scroll they are in is built")
    }

    /// Whether the scroll the rows stand in is built, subscribing the caller to it.
    pub(crate) fn is_built(&self) -> bool {
        self.view.with(Option::is_some)
    }

    fn rows(&self) -> VirtualRows<()> {
        let viewport = self.viewport();
        let scroll = viewport.area();
        if let Some((_, rows)) = self.rows.get().filter(|(within, _)| *within == scroll) {
            return rows;
        }
        let stance = self.stance.get();
        let rows = with_owner(self.owner, || match stance.measured {
            true => VirtualRows::measured(viewport, stance.row_height),
            false => VirtualRows::fixed(viewport, stance.row_height),
        });
        let rows = match stance.header > 0.0 {
            true => rows.under_header(stance.header),
            false => rows,
        };
        self.rows
            .update(|held| *held = Some((scroll, rows.clone())));
        rows
    }

    /// The size of the list the rows are drawn at.
    pub(crate) fn size(&self) -> ControlSize {
        self.size
    }

    /// How tall a row stands, for rows on one line: exactly the list's row height. `None` for rows that wrap, which stand at least as tall as it ([`min_height`](Self::min_height)) and grow to hold what runs onto more lines, kept off the row's top and bottom edges by [`pad_y`](Self::pad_y).
    pub(crate) fn height(&self) -> Option<f32> {
        let stance = self.stance.get();
        (!stance.wraps).then_some(stance.row_height)
    }

    /// The least a row stands at, for rows that wrap.
    pub(crate) fn min_height(&self) -> Option<f32> {
        let stance = self.stance.get();
        stance.wraps.then_some(stance.row_height)
    }

    /// The space between a row's top and bottom edges and what it says, for rows that wrap: the step between rows.
    pub(crate) fn pad_y(&self) -> f32 {
        match self.stance.get().wraps {
            false => 0.0,
            true => shared::gap_sm(self.size),
        }
    }

    /// How the rows the list gains or loses next to each other come and go.
    pub(crate) fn runs(&self) -> RunMotion {
        self.runs
    }

    /// How far past the edges of the view rows are built, so a step of the wheel or of the cursor finds them there.
    pub(crate) fn overscan(&self) -> f32 {
        OVERSCAN * self.stance.get().row_height
    }

    /// Scrolls the least distance down or up that brings row `index` fully into view below the header, built or not.
    pub(crate) fn show(&self, index: usize) {
        self.rows().go_to_index(index, RowAlign::Nearest, 0.0);
    }

    /// The rows, named by the keys their loop lists them by: what brings one into view, or keeps one built.
    pub(crate) fn keyed<Key: Hash + 'static>(&self) -> VirtualRows<Key> {
        self.rows().rekeyed()
    }

    /// The row of `count` in view nearest `y` in what the scroll holds, clear of the header and the footer held over them. `None` while there are none.
    pub(crate) fn in_view_at(&self, y: f32, count: usize) -> Option<usize> {
        let viewport = self.viewport();
        let Stance { header, footer, .. } = self.stance.get();
        let (_, top) = viewport.peek_offset();
        let end = top + viewport.rect().peek().height - footer - WHOLE_SLACK;
        let at = self.rows().row_at(y.min(end).max(top + header));
        Some(at.min(count.checked_sub(1)?))
    }

    /// Scrolls the rows back to where they start, once they are built.
    pub(crate) fn go_to_top(&self) {
        if telar::untrack(|| self.is_built()) {
            self.rows().go_to_index(0, RowAlign::Start, 0.0);
        }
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

    /// Where Page Down (`forward`) or Page Up takes the cursor from `from` among `count` rows: on by as many rows as the view shows whole between the header and the footer, counting a row not yet built at the row height, and at least one. Going up from a row a page or less below the header reaches the header, and a list without one stops at its first row; `None` while there are no rows.
    pub(crate) fn page(&self, from: Line, count: usize, forward: bool) -> Option<Line> {
        let last = count.checked_sub(1)?;
        let Stance { header, footer, .. } = self.stance.get();
        let view = self.viewport().rect().peek().height - header - footer;
        if forward {
            let reach = match from {
                Line::Head => header,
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
            return Some(match header > 0.0 {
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

    /// How tall a one-line row's content stands: the whole row for rows on one line, and for rows that wrap what [`pad_y`](Self::pad_y) leaves of it.
    pub(crate) fn line_height(&self) -> f32 {
        let stance = self.stance.get();
        match stance.wraps {
            false => stance.row_height,
            true => (stance.row_height - shared::gap_sm(self.size) * 2.0).max(0.0),
        }
    }

    /// How a row's text breaks: onto more lines for rows that wrap, which grow to hold them, and on one line cut off where the row ends otherwise.
    pub(crate) fn text_wrap(&self) -> telar::TextWrap {
        match self.stance.get().wraps {
            true => telar::TextWrap::Wrap,
            false => telar::TextWrap::NoWrap,
        }
    }

    /// The most lines a row's text is drawn on, ending in an ellipsis where it is cut: one, and as many as it takes for rows that wrap.
    pub(crate) fn max_lines(&self) -> Option<std::num::NonZeroU16> {
        (!self.stance.get().wraps).then_some(std::num::NonZeroU16::MIN)
    }

    /// Where row `index` starts below the first row's top, and how tall it is, built or not: a measured row not yet built stands at the estimate.
    pub(crate) fn span(&self, index: usize) -> (f32, f32) {
        (
            self.top(index) - self.stance.get().header,
            self.height_of(index),
        )
    }

    fn top(&self, index: usize) -> f32 {
        self.rows().offset_of(index)
    }

    fn height_of(&self, index: usize) -> f32 {
        self.rows().height_of(index)
    }
}

mod paint {
    use telar::{Color, FocusRing, Reactive, Tone};

    use crate::collections::list::item::{tint, tinted};
    use crate::shared::{self, Wash};

    /// What a row of a list walked by a cursor is showing: chosen, and under the pointer.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) struct RowState {
        pub(crate) selected: bool,
        pub(crate) hovered: bool,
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

#[cfg(test)]
#[path = "rows.test.rs"]
mod tests;

//! Going to a row of a list, built or not: the row is held by its key and brought where it was asked for again as heights land, until everything the view shows there has been measured.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::NodeId;
use reactive_core::{after_settle, batch, effect, untrack};

use super::{Keys, Rows};
use crate::context::layout_signal;
use crate::scroll_area::{ScrollViewport, Travel};
use crate::scroll_place::Heading;
use crate::scroll_viewports::scroll_viewports_of;

/// How far a laid-out length may stray from the one reckoned before they are two lengths: rows are drawn on whole pixels, and what is reckoned is a sum of fractions of one.
const PIXEL: f32 = 1.0;

/// Where in the view a row [gone to](super::VirtualRows::go_to) is brought. A row taller than the view shows its start whatever is asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowAlign {
    /// The least distance that shows it whole, and nowhere when it is in view: to whichever edge it is past.
    #[default]
    Nearest,
    /// At the top of the view, below a header held there.
    Start,
    /// In the middle of what a header and the [arrival margin](ScrollViewport::arrival_margin) leave of the view.
    Center,
    /// At the bottom of the view.
    End,
}

#[derive(Clone, Copy)]
enum Edge {
    Start,
    Center,
    End,
}

/// What stands now for a row [sought](super::VirtualRows::go_to_sought) in what the list shows.
pub enum Sought<K> {
    /// The row keyed so, which is gone to.
    Row(K),
    /// A row held where the list does not show it, inside something shut: run once, this has the list show it, and one still not shown after that is let go of.
    Shut(Rc<dyn Fn()>),
    /// No row yet, but one that may still arrive, among rows being loaded: it is waited for.
    Coming,
    /// No row, now or on its way: it is let go of.
    Gone,
}

/// The row a list is asked to go to, by the key it is hashed to, by its place among the rows once every write made with the asking has landed, or as whoever lists the rows finds it.
#[derive(Clone)]
pub(super) enum Asked {
    Key(u64),
    Index(usize),
    Sought(Rc<dyn Fn() -> Sought<u64>>),
}

/// Where the row being gone to stands among the rows.
enum Place {
    At(usize),
    Awaited,
    Lost,
}

/// The row the view is on its way to.
pub(super) struct Going {
    row: RefCell<Asked>,
    /// Whether what the row was shut in has been opened for it.
    opened: Cell<bool>,
    align: RowAlign,
    margin: f32,
    legs: RefCell<Vec<Rc<Leg>>>,
}

/// What going to a row does in one of the scrolls it is in.
struct Leg {
    area: NodeId,
    heading: Heading,
    /// The edge a row brought the least distance arrives at, picked the first time it has to move, so it does not change sides as heights land.
    edge: Cell<Option<Edge>>,
}

/// Where along a scroll's content something stands.
#[derive(Clone, Copy)]
struct Span {
    top: f32,
    height: f32,
}

impl Span {
    fn of(rect: Rect) -> Self {
        Self {
            top: rect.y,
            height: rect.height,
        }
    }
}

/// What of a view something brought into it may stand in, down from its top edge.
#[derive(Clone, Copy)]
struct Room {
    before: f32,
    height: f32,
}

impl Room {
    /// What `viewport` leaves of its view under `covered` px and inside its arrival margin.
    fn of(viewport: &ScrollViewport, covered: f32) -> Self {
        let margin = viewport.peek_arrival_margin();
        let before = covered + margin.top;
        let view = viewport.rect().peek().height;
        Self {
            before,
            height: (view - before - margin.bottom).max(0.0),
        }
    }

    /// The offset that shows `item` at `edge` of the room, `margin` px short of it as far as the item leaves any.
    fn offset(self, item: Span, edge: Edge, margin: f32) -> f32 {
        let margin = self.margin(item, margin);
        let start = item.top - self.before;
        match edge {
            Edge::Start => start - margin,
            Edge::Center => start + (item.height - self.height) / 2.0,
            Edge::End => start + item.height - self.height + margin,
        }
    }

    fn margin(self, item: Span, margin: f32) -> f32 {
        margin.min((self.height - item.height).max(0.0))
    }

    /// The edge `item` is past in a view scrolled to `from`, or `None` while it is in view.
    fn past(self, item: Span, from: f32, margin: f32) -> Option<Edge> {
        if self.offset(item, Edge::Start, margin) < from {
            return Some(Edge::Start);
        }
        (self.offset(item, Edge::End, margin) > from + PIXEL).then_some(Edge::End)
    }
}

impl Going {
    fn new(row: Asked, align: RowAlign, margin: f32) -> Self {
        Self {
            row: RefCell::new(row),
            opened: Cell::new(false),
            align,
            margin,
            legs: RefCell::default(),
        }
    }

    /// Where the row stands among `keys`, known by its key from the first time it is asked on.
    fn place(&self, keys: &RefCell<Rc<Keys>>) -> Place {
        let of = |key: u64| {
            let at = keys.borrow().place(key);
            at.map_or(Place::Lost, Place::At)
        };
        let row = self.row.borrow().clone();
        match row {
            Asked::Key(key) => of(key),
            Asked::Index(at) => {
                let Some(key) = keys.borrow().order().get(at).copied() else {
                    return Place::Lost;
                };
                *self.row.borrow_mut() = Asked::Key(key);
                Place::At(at)
            }
            Asked::Sought(seek) => match untrack(|| seek()) {
                Sought::Row(key) => of(key),
                Sought::Shut(open) if !self.opened.replace(true) => {
                    batch(|| open());
                    self.place(keys)
                }
                Sought::Coming => Place::Awaited,
                Sought::Shut(_) | Sought::Gone => Place::Lost,
            },
        }
    }

    /// Reads what the row is sought in, so whoever is on its way there runs again as that changes.
    fn follow(&self) {
        let seek = match &*self.row.borrow() {
            Asked::Sought(seek) => Rc::clone(seek),
            Asked::Key(_) | Asked::Index(_) => return,
        };
        seek();
    }

    fn leg(&self, viewport: &ScrollViewport) -> Option<Rc<Leg>> {
        let legs = self.legs.borrow();
        legs.iter().find(|leg| leg.area == viewport.area()).cloned()
    }

    /// Whether `viewport` is still where going to the row left it, or has yet to be moved for it.
    fn holds(&self, viewport: &ScrollViewport) -> bool {
        self.leg(viewport)
            .is_none_or(|leg| viewport.is_heading(&leg.heading))
    }

    /// Takes over where `viewport` goes, from where it is now, unless it has already.
    fn head(&self, viewport: &ScrollViewport) -> Rc<Leg> {
        self.leg(viewport).unwrap_or_else(|| {
            let leg = Rc::new(Leg {
                area: viewport.area(),
                heading: viewport.head(),
                edge: Cell::new(None),
            });
            self.legs.borrow_mut().push(Rc::clone(&leg));
            leg
        })
    }

    /// The edge of `room` that `item` is brought to, `margin` px short of it, in a view scrolled to `from`, or `None` where it is in view and asked to be no more than that.
    fn edge(&self, leg: &Leg, item: Span, room: Room, from: f32, margin: f32) -> Option<Edge> {
        if item.height > room.height {
            return Some(Edge::Start);
        }
        match self.align {
            RowAlign::Start => Some(Edge::Start),
            RowAlign::Center => Some(Edge::Center),
            RowAlign::End => Some(Edge::End),
            RowAlign::Nearest => {
                let picked = leg.edge.get().or_else(|| room.past(item, from, margin));
                leg.edge.set(picked);
                picked
            }
        }
    }
}

impl Rows {
    /// Whether the list has the row `row` names.
    pub(super) fn has(&self, row: &Asked) -> bool {
        match row {
            Asked::Key(key) => self.keys.borrow().holds(*key),
            Asked::Index(at) => *at < self.keys.borrow().order().len(),
            Asked::Sought(seek) => !matches!(untrack(|| seek()), Sought::Gone),
        }
    }

    /// Sets off for `row`, in place of any row the view was on its way to: at once, or as the batch or the flush this runs in closes, which is when a row its own writes put in the list is there to go to.
    pub(super) fn go(self: &Rc<Self>, row: Asked, align: RowAlign, margin: f32) {
        if !self.going.is_alive() {
            return;
        }
        let going = Going::new(row, align, margin);
        going.head(&self.viewport);
        self.going.set(Some(Rc::new(going)));
        self.follow_going();
    }

    /// Goes on toward the row the view is on its way to whenever where anything stands changes.
    pub(super) fn keep_going(self: &Rc<Self>, list: NodeId) {
        let rows = Rc::clone(self);
        let laid = layout_signal(list);
        effect(move || {
            let Some(going) = rows.going.get() else {
                return;
            };
            going.follow();
            rows.revision.get();
            rows.origin.get();
            if let Some(laid) = laid {
                laid.get();
            }
            for viewport in rows.scrolls() {
                viewport.follow_layout();
            }
            rows.follow_going();
        });
    }

    /// The scrolls a row of the list is in, the list's own first.
    fn scrolls(&self) -> impl Iterator<Item = ScrollViewport> {
        std::iter::once(self.viewport.clone()).chain(scroll_viewports_of(self.viewport.area()))
    }

    /// Goes on toward the row once the measurements landing now have all been taken.
    pub(super) fn follow_going(self: &Rc<Self>) {
        if self.going.peek_with(Option::is_none) || self.settling.replace(true) {
            return;
        }
        let rows = Rc::clone(self);
        after_settle(move || {
            rows.settling.set(false);
            if !rows.going.is_alive() {
                return;
            }
            if let Some(going) = rows.going.peek()
                && !rows.go_on(&going)
            {
                rows.going.set(None);
            }
        });
    }

    /// Brings the row where it was asked for, in the list's own scroll and in every one around that, answering whether there is still something to wait for: a view not laid out yet, or a row not measured among those the view shows.
    fn go_on(&self, going: &Going) -> bool {
        if !self.scrolls().all(|viewport| going.holds(&viewport)) {
            return false;
        }
        let placed = self.scrolls().map(|viewport| {
            let (_, down) = viewport.placed_travels()?;
            Some((viewport, down))
        });
        let Some(scrolls) = placed.collect::<Option<Vec<_>>>() else {
            return true;
        };
        let at = match going.place(&self.keys) {
            Place::At(at) => at,
            Place::Awaited => return true,
            Place::Lost => return false,
        };
        let growth = self.growth();
        batch(|| self.bring(going, at, &scrolls, growth));
        let estimating = (self.measured.as_ref()).is_some_and(|measured| measured.estimating.get());
        growth > 0.0 || estimating || !self.is_measured(at) || !self.shows_measured_rows()
    }

    fn bring(&self, going: &Going, at: usize, scrolls: &[(ScrollViewport, Travel)], growth: f32) {
        let mut covered = self.covered();
        let mut row = {
            let heights = self.heights.borrow();
            Span {
                top: self.top() + heights.offset_of(at),
                height: heights.height(at),
            }
        };
        let mut inside: Option<Rect> = None;
        for (viewport, down) in scrolls {
            let leg = going.head(viewport);
            let room = Room::of(viewport, covered);
            // A scroll that fits in the view of the one around it is shown whole there, and one that does not as far as the row it shows.
            let whole = inside.filter(|area| area.height <= room.height);
            let (item, margin) = match whole {
                Some(area) => (Span::of(area), 0.0),
                None => (row, going.margin),
            };
            let (x, y) = viewport.peek_offset();
            let within = |y: f32| y.clamp(down.lowest(), down.highest() + growth);
            let from = within(y);
            let edge = going.edge(&leg, item, room, from, margin);
            let to = (
                inside.map_or(x, |area| viewport.across_to(area)),
                edge.map_or(from, |edge| within(room.offset(item, edge, margin))),
            );
            viewport.place().forget_opening();
            if to != (x, y) {
                self.settle_folds();
                viewport.scroll_to(to.0, to.1);
            }
            leg.heading.reach(viewport.peek_offset().1);
            let Some(area) = layout_signal(viewport.area()).map(|area| area.peek()) else {
                return;
            };
            row = Span {
                top: area.y + (row.top - covered - to.1).clamp(0.0, area.height),
                height: row.height + covered,
            };
            covered = 0.0;
            inside = Some(area);
        }
    }

    /// How much taller the rows stand than the box last laid out around them: what the content has yet to grow by.
    fn growth(&self) -> f32 {
        let list = self.list.get();
        let laid = list.and_then(layout_signal).map(|laid| laid.peek().height);
        let padding = list
            .and_then(layout_reactive::box_model)
            .map_or(0.0, |list| list.padding.top + list.padding.bottom);
        let heights = self.heights.borrow();
        let growth = heights.offset_of(heights.len()) + padding - laid.unwrap_or(0.0);
        match growth > PIXEL {
            true => growth,
            false => 0.0,
        }
    }

    /// Whether every row on screen has been measured.
    fn shows_measured_rows(&self) -> bool {
        self.band().is_none_or(|(top, bottom)| {
            let (first, last) = self.heights.borrow().window(top, bottom - top, 0.0);
            (first..last).all(|at| self.is_measured(at))
        })
    }
}

#[cfg(test)]
#[path = "../virtual_list.going.test.rs"]
mod tests;

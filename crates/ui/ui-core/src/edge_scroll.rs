//! A scroll area that scrolls by itself while a stroke is held near its edge, so what is dragged goes on past what is in view.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use layout_core::NodeId;
use reactive_core::{Timer, clock_now, run_after};
use web_time::Instant;

use crate::Axis;
use crate::input_region::visible_rect;
use crate::scroll_area::{ScrollViewport, Travel};
use crate::scroll_viewports::scroll_viewports_of;

/// How far in from a scroll area's edge the pointer starts scrolling it, or a quarter of the area where that is less.
const EDGE: f32 = 40.0;

/// How fast a scroll area scrolls with the pointer at its very edge, in logical px a second; it slows to nothing at the inner side of the band.
const SPEED: f32 = 1200.0;

/// How often a scroll area held at its edge moves on.
const TICK: Duration = Duration::from_millis(16);

/// The most time one scroll step makes up for, so a loop that stalled does not jump the content by what the stall would have scrolled.
const MAX_STEP: Duration = Duration::from_millis(100);

/// Where a [held stroke](crate::HoldStroke) scrolls an area from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollEdge {
    /// One inside it, near an edge: what is carried may be dropped somewhere else, so one past the edge has left it.
    Inside,
    /// One past an edge too, as fast as at the edge itself: what is dragged belongs to the area wherever the pointer goes.
    AndPast,
    /// One at an edge or past it alone, faster the farther it goes: a mouse points at the last row in view without asking for the next.
    Past,
}

impl ScrollEdge {
    /// How much of the full speed a stroke `short` of an edge scrolls at, or past it where that is negative, in an area `extent` long.
    fn share(self, short: f32, extent: f32) -> f32 {
        let band = EDGE.min(extent / 4.0);
        match self {
            _ if band <= 0.0 => 0.0,
            Self::Inside | Self::AndPast => (1.0 - short.max(0.0) / band).max(0.0),
            Self::Past => ((1.0 - short) / EDGE).clamp(0.0, 1.0),
        }
    }

    /// How fast a scroll area `extent` long, scrolled to `offset` of `travel`, scrolls along one axis with the pointer `from_low` past its left or top edge and `from_high` short of its right or bottom one: toward the lower offset near the lower edge, toward the higher near the higher, faster the closer to the edge.
    fn speed(
        self,
        (from_low, from_high): (f32, f32),
        extent: f32,
        offset: f32,
        travel: Travel,
    ) -> f32 {
        let (back, on) = (self.share(from_low, extent), self.share(from_high, extent));
        if back > 0.0 && offset > travel.lowest() {
            -SPEED * back
        } else if on > 0.0 && offset < travel.highest() {
            SPEED * on
        } else {
            0.0
        }
    }
}

/// A stroke that may scroll what it is over, from where it asks to be [followed](Self::follow) until it is [let go](Self::stop) or this is dropped.
pub(crate) struct EdgeScroll {
    edge: ScrollEdge,
    /// The one way it scrolls, `None` for both.
    along: Option<Axis>,
    timer: RefCell<Option<Timer>>,
    at: Cell<(f32, f32)>,
    stepped_at: Cell<Instant>,
    /// The boxes whose scroll areas the stroke may scroll, the first asked first.
    within: Box<dyn Fn() -> Vec<NodeId>>,
    /// What the stroke is told once content moved under a pointer that did not.
    moved: Box<dyn Fn()>,
}

impl EdgeScroll {
    pub(crate) fn new(
        edge: ScrollEdge,
        along: Option<Axis>,
        within: impl Fn() -> Vec<NodeId> + 'static,
        moved: impl Fn() + 'static,
    ) -> Rc<Self> {
        Rc::new(Self {
            edge,
            along,
            timer: RefCell::new(None),
            at: Cell::new((0.0, 0.0)),
            stepped_at: Cell::new(clock_now()),
            within: Box::new(within),
            moved: Box::new(moved),
        })
    }

    /// Starts scrolling when the pointer at `at` holds a scroll area near its edge, and stops when it no longer does.
    pub(crate) fn follow(self: &Rc<Self>, at: (f32, f32)) {
        self.at.set(at);
        let wanted = self.held().is_some();
        let running = self.timer.borrow().is_some();
        match (wanted, running) {
            (true, false) => {
                self.stepped_at.set(clock_now());
                self.wait();
            }
            (false, true) => self.stop(),
            _ => {}
        }
    }

    pub(crate) fn stop(&self) {
        self.timer.borrow_mut().take();
    }

    fn wait(self: &Rc<Self>) {
        let scroll = Rc::downgrade(self);
        let timer = run_after(TICK, move || {
            if let Some(scroll) = scroll.upgrade() {
                scroll.step();
            }
        });
        *self.timer.borrow_mut() = Some(timer);
    }

    fn step(self: &Rc<Self>) {
        self.stop();
        let Some((viewport, (across, down))) = self.held() else {
            return;
        };
        let now = clock_now();
        let seconds = now
            .saturating_duration_since(self.stepped_at.get())
            .min(MAX_STEP)
            .as_secs_f32();
        let (x, y) = viewport.peek_offset();
        let Some((along_x, along_y)) = viewport.peek_travels() else {
            return;
        };
        viewport.scroll_to(
            along_x.clamp(x + across * seconds),
            along_y.clamp(y + down * seconds),
        );
        (self.moved)();
        self.follow(self.at.get());
    }

    /// The scroll area the pointer holds near an edge it can still scroll toward, innermost first, and how fast it scrolls across and down.
    fn held(&self) -> Option<(ScrollViewport, (f32, f32))> {
        let at = self.at.get();
        let only = |axis: Axis, speed: f32| match self.along {
            Some(along) if along != axis => 0.0,
            _ => speed,
        };
        let mut seen: Vec<NodeId> = Vec::new();
        for node in (self.within)() {
            for viewport in scroll_viewports_of(node) {
                if seen.contains(&viewport.area()) {
                    continue;
                }
                seen.push(viewport.area());
                let Some(rect) = visible_rect(viewport.area()) else {
                    continue;
                };
                if self.edge == ScrollEdge::Inside && !rect.contains(at.0, at.1) {
                    continue;
                }
                let Some((along_x, along_y)) = viewport.peek_travels() else {
                    continue;
                };
                let (x, y) = viewport.peek_offset();
                let across = self.edge.speed(
                    (at.0 - rect.x, rect.x + rect.width - at.0),
                    rect.width,
                    x,
                    along_x,
                );
                let down = self.edge.speed(
                    (at.1 - rect.y, rect.y + rect.height - at.1),
                    rect.height,
                    y,
                    along_y,
                );
                let (across, down) = (only(Axis::Horizontal, across), only(Axis::Vertical, down));
                if across != 0.0 || down != 0.0 {
                    return Some((viewport, (across, down)));
                }
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "edge_scroll.test.rs"]
mod tests;

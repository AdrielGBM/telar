//! [`Line`]: so many at a time, the rest in the order they came.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// A number of places, each held by one until it drops what it was given, and whoever waits for one.
pub(super) struct Line {
    places: usize,
    taken: Cell<usize>,
    is_open: Cell<bool>,
    arrivals: Cell<u64>,
    waiting: RefCell<BTreeMap<u64, Waker>>,
}

impl Line {
    pub(super) fn new(places: usize) -> Rc<Self> {
        Rc::new(Self {
            places: places.max(1),
            taken: Cell::new(0),
            is_open: Cell::new(true),
            arrivals: Cell::new(0),
            waiting: RefCell::default(),
        })
    }

    /// Whether places are given at all. Those already held stay so.
    pub(super) fn set_open(&self, is_open: bool) {
        self.is_open.set(is_open);
        self.call_next();
    }

    /// Waits for a place, in line from now.
    pub(super) fn enter(self: &Rc<Self>) -> Entering {
        let arrival = self.arrivals.get();
        self.arrivals.set(arrival + 1);
        self.waiting
            .borrow_mut()
            .insert(arrival, Waker::noop().clone());
        Entering {
            line: Rc::clone(self),
            arrival,
        }
    }

    fn has_place(&self) -> bool {
        self.is_open.get() && self.taken.get() < self.places
    }

    fn call_next(&self) {
        if !self.has_place() {
            return;
        }
        let next = self.waiting.borrow().values().next().cloned();
        if let Some(next) = next {
            next.wake();
        }
    }

    fn leave(&self, arrival: u64) {
        let left = self.waiting.borrow_mut().remove(&arrival);
        if left.is_some() {
            self.call_next();
        }
    }
}

/// Somebody in line, who leaves it as this is dropped.
pub(super) struct Entering {
    line: Rc<Line>,
    arrival: u64,
}

impl Future for Entering {
    type Output = Place;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Place> {
        let line = &self.line;
        let is_first = line.waiting.borrow().keys().next() == Some(&self.arrival);
        if !is_first || !line.has_place() {
            line.waiting
                .borrow_mut()
                .insert(self.arrival, context.waker().clone());
            return Poll::Pending;
        }
        line.taken.set(line.taken.get() + 1);
        line.leave(self.arrival);
        Poll::Ready(Place(Rc::clone(line)))
    }
}

impl Drop for Entering {
    fn drop(&mut self) {
        self.line.leave(self.arrival);
    }
}

/// A place that is held, given back as this is dropped.
pub(super) struct Place(Rc<Line>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.taken.set(self.0.taken.get() - 1);
        self.0.call_next();
    }
}

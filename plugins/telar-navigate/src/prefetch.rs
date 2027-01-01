//! What a stack asks for ahead of the pages that read it: see [`Navigator::prefetching`](crate::Navigator::prefetching).

use std::cell::RefCell;

use telar::{KeptHandler, untrack};

/// What an application starts for its pages, as a navigator holds it, whose own route type needs no more than `Clone`.
pub(crate) trait Prefetch<R> {
    /// Asks for what each of `open` reads, the entries of the stack whose page may be built, but for those asked for the last time.
    fn opened(&self, open: Vec<R>);

    /// Asks for what the page of `route` reads, which is on no stack yet.
    fn ahead_of(&self, route: R);
}

pub(crate) struct Prefetching<R: Clone + 'static> {
    ask: KeptHandler<fn(R)>,
    /// The entries asked for, in the order they have on the stack.
    asked: RefCell<Vec<R>>,
}

impl<R: Clone + 'static> Prefetching<R> {
    pub(crate) fn new(ask: impl Fn(&R) + 'static) -> Self {
        Self {
            ask: KeptHandler::from(move |route: R| ask(&route)),
            asked: RefCell::default(),
        }
    }
}

impl<R: Clone + PartialEq + 'static> Prefetch<R> for Prefetching<R> {
    fn opened(&self, open: Vec<R>) {
        let before = self.asked.replace(open.clone());
        let same = before.iter().zip(&open).take_while(|(a, b)| a == b);
        let kept = same.count();
        // Compared past the ones they share rather than as a whole, so a page opened again over itself is asked for, and one whose place moved is not.
        let left = &before[kept..];
        for route in open.into_iter().skip(kept) {
            if !left.contains(&route) {
                self.ahead_of(route);
            }
        }
    }

    fn ahead_of(&self, route: R) {
        untrack(|| self.ask.run(route));
    }
}

#[cfg(test)]
#[path = "prefetch.test.rs"]
mod tests;

//! [`PageParams`]: the parameters of a page, read and written where its entry on the stack holds them.

use std::cell::RefCell;
use std::rc::Rc;

use telar::{Binding, HoldsParams, Location, Memo, OwnerCell, Route, RouteParams, memo};

use crate::moves::Cause;
use crate::{PageEntry, PageIdentity};

/// The parameters of a page, as [`PageEntry::params`] hands them: a `Copy` handle that reads them as they change and changes them, whatever the route type they stand in.
///
/// They are the ones of the page's own entry, the topmost that shows it, so a page beneath another reads and changes its own. Nothing is copied: a read right after a change is of what was written. A page off the stack reads what it showed last, and changes nothing.
///
/// A change is one of two moves. An update edits the entry in place, as a filter does: back leaves the page. A visit opens an entry, as following a link does: back returns to what the page showed. Neither builds the page again, and one that changes nothing moves nothing.
///
/// A control is handed a binding of one parameter, `text_input value:(filters.bind_update(|f| f.search.clone(), |f, to| f.search = to))`, and a link the address with another value, `to:(filters.location_with(|f| f.page = 1))`. A control that writes as it is dragged or typed in takes [`bind_update`](Self::bind_update), since each write through [`bind_visit`](Self::bind_visit) is an entry.
pub struct PageParams<P: 'static> {
    /// What wakes a reader, and what a page off the stack showed last. Inside a batch it is behind the entry, which is why a read is of the entry.
    shown: Memo<P>,
    entry: OwnerCell<Rc<dyn Entry<P>>>,
}

// Hand-written, because `#[derive]` would bound these on `P`, which the handle names and never stores.
impl<P: 'static> Clone for PageParams<P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P: 'static> Copy for PageParams<P> {}

impl<P: RouteParams> PageParams<P> {
    pub(crate) fn new<R>(page: PageEntry<R>, held: P) -> Self
    where
        R: PageIdentity + Route + HoldsParams<P>,
    {
        let last = RefCell::new(held);
        let shown = memo(move || {
            let shown = page.navigator().with_stack(|stack| {
                let route = &stack[page.entry_in(stack)?];
                route.params().cloned()
            });
            if let Some(shown) = shown {
                last.replace(shown);
            }
            last.borrow().clone()
        });
        Self {
            shown,
            entry: OwnerCell::new(Rc::new(page)),
        }
    }

    /// The parameters now, subscribing the caller to them.
    pub fn get(&self) -> P {
        self.with(P::clone)
    }

    /// Lends the parameters to `f`, subscribing the caller to them.
    pub fn with<T>(&self, f: impl FnOnce(&P) -> T) -> T {
        self.shown.with(|_| ());
        f(&self.peek())
    }

    /// The parameters now, without subscribing the caller.
    pub fn peek(&self) -> P {
        self.entry.get().read().unwrap_or_else(|| self.shown.peek())
    }

    /// Changes them in the entry that holds them, which stays the one it is.
    pub fn update(&self, change: impl FnOnce(&mut P)) {
        self.write(Step::Update, changed(self.peek(), change));
    }

    /// Opens an entry of the page with them changed, for back to return from.
    pub fn visit(&self, change: impl FnOnce(&mut P)) {
        self.write(Step::Visit, changed(self.peek(), change));
    }

    /// One of them, or a value worked out of them, as a control's state: `read` takes it from the parameters and `write` puts a new one into them, as [`update`](Self::update) does.
    pub fn bind_update<T: 'static>(
        &self,
        read: impl Fn(&P) -> T + 'static,
        write: impl Fn(&mut P, T) + 'static,
    ) -> Binding<T> {
        self.bound(Step::Update).bind(read, write)
    }

    /// [`bind_update`](Self::bind_update) for a control whose every change back returns from, as [`visit`](Self::visit) opens one: a choice of page or of tab.
    pub fn bind_visit<T: 'static>(
        &self,
        read: impl Fn(&P) -> T + 'static,
        write: impl Fn(&mut P, T) + 'static,
    ) -> Binding<T> {
        self.bound(Step::Visit).bind(read, write)
    }

    /// The address of the page with them changed, subscribing the caller to them: where a link to it goes.
    pub fn location_with(&self, change: impl FnOnce(&mut P)) -> Location {
        self.entry.get().address(changed(self.get(), change))
    }

    fn write(&self, step: Step, params: P) {
        self.entry.get().write(step, params);
    }

    fn bound(self, step: Step) -> Binding<P> {
        self.entry.get().bound(self, step)
    }
}

fn changed<P>(mut params: P, change: impl FnOnce(&mut P)) -> P {
    change(&mut params);
    params
}

/// How a change of the parameters moves the stack.
#[derive(Clone, Copy)]
enum Step {
    Update,
    Visit,
}

/// The entry a page shows, as its parameters reach it with the route type left behind.
trait Entry<P: 'static> {
    /// The parameters the entry holds now, or `None` while the page is off the stack.
    fn read(&self) -> Option<P>;
    fn write(&self, step: Step, params: P);
    fn address(&self, params: P) -> Location;
    fn bound(&self, params: PageParams<P>, step: Step) -> Binding<P>;
}

impl<P: RouteParams, R: PageIdentity + Route + HoldsParams<P>> Entry<P> for PageEntry<R> {
    fn read(&self) -> Option<P> {
        self.navigator()
            .peek_stack(|stack| stack[self.entry_in(stack)?].params().cloned())
    }

    fn write(&self, step: Step, params: P) {
        let nav = self.navigator();
        let entry = nav.peek_stack(|stack| {
            let at = self.entry_in(stack)?;
            Some((at, stack[at].clone()))
        });
        let Some((at, mut route)) = entry else {
            #[cfg(debug_assertions)]
            tracing::warn!(route = ?self.route(), "the page is off the stack, so its parameters stay as they were");
            return;
        };
        match route.params_mut() {
            Some(held) if *held != params => *held = params,
            _ => return,
        }
        match step {
            Step::Update => nav.replace_at(at, route),
            Step::Visit => nav.visit(Cause::App, route),
        }
    }

    fn address(&self, params: P) -> Location {
        let shown = self
            .navigator()
            .peek_stack(|stack| Some(stack[self.entry_in(stack)?].clone()));
        let mut route = shown.unwrap_or_else(|| self.route());
        if let Some(held) = route.params_mut() {
            *held = params;
        }
        route.to_location()
    }

    fn bound(&self, params: PageParams<P>, step: Step) -> Binding<P> {
        let page = *self;
        Binding::over(
            page.navigator().signal(),
            move || params.get(),
            move |value| page.write(step, value),
        )
    }
}

#[cfg(test)]
#[path = "params.test.rs"]
mod tests;

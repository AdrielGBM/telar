//! [`Navigator`]: the route stack, and the push/pop/replace commands that move it.

use std::rc::{Rc, Weak};

use serde::{Deserialize, Serialize};
use telar::{
    Adoption, HistoryFollower, Location, OwnerCell, OwnerId, ReadSignal, RwSignal, ask_to_leave,
    effect, hot_signal, memo, signal, untrack,
};

use crate::guard::{Asked, Guard, Standing};
use crate::{PageIdentity, Passage, Route};

/// What shows the pages of a navigator's stack.
pub(crate) trait Shows<R> {
    /// The owners of the pages that have an entry in `now` and none in `next`, topmost first.
    fn leaving(&self, now: &[R], next: &[R]) -> Vec<OwnerId>;
}

/// A reactive navigation stack over an app-defined route type `R` (typically a small `Clone` enum).
///
/// The stack is never empty: the root route stays at the bottom, so [`current`](Self::current) always yields a page and [`pop`](Self::pop) is a no-op at the root. Reads ([`current`](Self::current), [`depth`](Self::depth), [`can_pop`](Self::can_pop), [`with_stack`](Self::with_stack)) subscribe the caller, so a widget that renders `nav.current()` re-renders on every navigation. `Copy`, a handle to its reactive state, and shared between the shell that reads it and the controls that push/pop it, exactly like the app-state signals threaded through a GUI.
pub struct Navigator<R: Clone + 'static> {
    stack: RwSignal<Vec<R>>,
    guard: RwSignal<Option<Guard<R>>>,
    hosts: OwnerCell<Vec<Weak<dyn Shows<R>>>>,
}

impl<R: Clone + 'static> Clone for Navigator<R> {
    fn clone(&self) -> Self {
        *self
    }
}

// A handle to signals and nothing more, so it moves into as many closures as a view has buttons.
impl<R: Clone + 'static> Copy for Navigator<R> {}

impl<R: Clone + 'static> Navigator<R> {
    /// Creates a navigator whose stack holds a single `root` page.
    pub fn new(root: R) -> Self {
        Self::over(signal(vec![root]))
    }

    fn over(stack: RwSignal<Vec<R>>) -> Self {
        Self {
            stack,
            guard: signal(None),
            hosts: OwnerCell::new(Vec::new()),
        }
    }

    /// Moves to the stack `change` makes of the one it is on, as the guard leaves it: the way it moves, whoever moves it. Where that takes away a page with [unsaved work](telar::hold_leave) it asks first, and makes the change, of the stack as it is by then, once the person has chosen to leave. `false` where the guard leaves nothing to move to.
    fn move_with(&self, change: impl Fn(&mut Vec<R>) + 'static) -> bool {
        self.move_past(Vec::new(), change)
    }

    /// [`move_with`](Self::move_with) once the person has answered for the pages `answered`.
    fn move_past(&self, answered: Vec<OwnerId>, change: impl Fn(&mut Vec<R>) + 'static) -> bool {
        let Some((next, leaving)) = self.moved(&change) else {
            return false;
        };
        // The pages asked about may have gone by another way since, which leaves nothing to take away.
        if !answered.is_empty() && !leaving.iter().any(|page| answered.contains(page)) {
            return false;
        }
        let unasked: Vec<OwnerId> = leaving
            .into_iter()
            .filter(|page| !answered.contains(page))
            .collect();
        if !self.asks(answered, unasked, change) {
            self.write(next);
        }
        true
    }

    /// Asks about the pages `unasked`, which `change` takes away as those `answered`, and makes the change once the person has chosen to leave. `false` where nothing on them would be lost.
    fn asks(
        &self,
        mut answered: Vec<OwnerId>,
        unasked: Vec<OwnerId>,
        change: impl Fn(&mut Vec<R>) + 'static,
    ) -> bool {
        answered.extend(&unasked);
        let nav = *self;
        ask_to_leave(unasked, move || {
            nav.move_past(answered, change);
        })
    }

    /// The stack `change` makes of the one it is on, as the guard leaves it, and the owners of the pages that takes away, topmost first.
    fn moved(&self, change: impl Fn(&mut Vec<R>)) -> Option<(Vec<R>, Vec<OwnerId>)> {
        let now = self.peek_stack(<[R]>::to_vec);
        let mut next = now.clone();
        change(&mut next);
        let next = self.settled(next)?;
        let hosts = self.hosts.with(Clone::clone);
        let leaving = hosts
            .iter()
            .filter_map(Weak::upgrade)
            .flat_map(|host| host.leaving(&now, &next))
            .collect();
        Some((next, leaving))
    }

    /// Has `host` asked about its pages before any of them leaves the stack, for as long as it lives.
    pub(crate) fn shown_by(&self, host: Weak<dyn Shows<R>>) {
        self.hosts.update(|hosts| {
            hosts.retain(|host| host.strong_count() > 0);
            hosts.push(host);
        });
    }

    /// Takes away what stands over the entry at `index`, whose person has answered for the work on it, and says whether there was anything.
    pub(crate) fn uncover(&self, index: usize) -> bool {
        let (under, depth) = self.peek_stack(|stack| (stack[..=index].to_vec(), stack.len()));
        let settled = self.settled(under).filter(|under| under.len() < depth);
        settled.map(|settled| self.write(settled)).is_some()
    }

    fn write(&self, settled: Vec<R>) {
        debug_assert!(!settled.is_empty(), "a navigator keeps at least one page");
        self.stack.set(settled);
    }

    /// What the guard leaves of `next`, subscribing nobody to what it reads.
    fn settled(&self, next: Vec<R>) -> Option<Vec<R>> {
        match self.guard.peek_with(Clone::clone) {
            Some(guard) => untrack(|| guard.settled(next)),
            None => Some(next),
        }
    }

    /// Where the guard leaves `route`, subscribing the caller to what it reads.
    pub(crate) fn standing(&self, route: &R) -> Standing {
        self.guard
            .with(Clone::clone)
            .map_or(Standing::Open, |guard| guard.standing(route))
    }

    /// Pushes a page onto the stack, making it the new current page (adds a history entry).
    pub fn push(&self, route: R) {
        self.move_with(move |stack| stack.push(route.clone()));
    }

    /// Pops the current page, returning to the one beneath. No-op returning `false` when already at the root (the stack always keeps at least the root). `true` too where the page [holds unsaved work](telar::hold_leave) and stays up while the person is asked.
    pub fn pop(&self) -> bool {
        let depth = self.peek_stack(<[R]>::len);
        depth > 1 && self.pop_to(depth - 2)
    }

    /// One "back" as the user means it: asks the frontmost open dialog or drawer to close if there is one, otherwise pops a page. Reports whether anything happened, so a caller wiring a hardware/gesture back can let the gesture fall through to the OS (exiting the app) when this returns `false` at the root with nothing open. A page that asks before it goes has answered the press, so that is `true` as well.
    ///
    /// Prefer this over [`pop`](Self::pop) for any general back affordance: popping directly would tear the page out from under an open dialog instead of closing the dialog the user is looking at.
    pub fn back(&self) -> bool {
        telar::dismiss_top(telar::CloseCause::Back) || self.pop()
    }

    /// Pops every page above the root in one step.
    pub fn pop_to_root(&self) {
        self.pop_to(0);
    }

    /// Pops every page above the one at `index`, counted from the root at 0, in one step, making it the current page: what a breadcrumb built from the stack does as one of its levels is pressed. No-op returning `false` when that page is the current one already or the stack holds no page there, and `true` too where a page above it [holds unsaved work](telar::hold_leave) and the person is asked first.
    pub fn pop_to(&self, index: usize) -> bool {
        if self.peek_stack(<[R]>::len) <= index + 1 {
            return false;
        }
        self.move_with(move |stack| stack.truncate(index + 1))
    }

    /// Replaces the current page in place, without adding a history entry, once the person has answered for any [unsaved work](telar::hold_leave) on it.
    pub fn replace(&self, route: R) {
        self.move_with(move |stack| {
            stack.pop();
            stack.push(route.clone());
        });
    }

    /// Puts `route` in place of the entry at `index`, one the stack holds, wherever it stands.
    pub(crate) fn replace_at(&self, index: usize, route: R) {
        self.move_with(move |stack| stack[index] = route.clone());
    }

    /// Clears the whole stack down to a single `root` page, once the person has answered for any [unsaved work](telar::hold_leave) on the pages that takes away.
    pub fn reset(&self, root: R) {
        self.move_with(move |stack| *stack = vec![root.clone()]);
    }

    /// Reactive read of the current (top) page.
    pub fn current(&self) -> R {
        self.stack
            .with(|s| s.last().expect("navigator stack is never empty").clone())
    }

    /// Reactive read of the stack depth (`1` at the root).
    pub fn depth(&self) -> usize {
        self.stack.with(|s| s.len())
    }

    /// Reactive read of whether there is a page to pop back to (`depth > 1`).
    pub fn can_pop(&self) -> bool {
        self.stack.with(|s| s.len() > 1)
    }

    /// Reactive read of the whole stack, root-first — for a breadcrumb, whose levels go back with [`pop_to`](Self::pop_to), or custom back logic.
    pub fn with_stack<T>(&self, f: impl FnOnce(&[R]) -> T) -> T {
        self.stack.with(|s| f(s))
    }

    /// Non-subscribing read of the whole stack, root-first.
    pub fn peek_stack<T>(&self, f: impl FnOnce(&[R]) -> T) -> T {
        self.stack.peek_with(|s| f(s))
    }

    /// The stack as a signal, root-first, for a caller that takes one to follow. It is moved through the navigator alone.
    pub fn signal(&self) -> ReadSignal<Vec<R>> {
        self.stack.read_only()
    }
}

impl<R: PageIdentity> Navigator<R> {
    /// Asks `guard` about every page before it is built: whether it opens, another stands in its place, or nothing can be said yet.
    ///
    /// ```ignore
    /// let nav = Navigator::new(Shop::Home)
    ///     .guarded(move |route| match (session.get(), route) {
    ///         (Session::Restoring, route) if route.is_private() => Passage::Wait,
    ///         (Session::Out, route) if route.is_private() => {
    ///             Passage::Redirect(Shop::SignIn(Next { to: route.to_location() }))
    ///         }
    ///         _ => Passage::Open,
    ///     })
    ///     .follow_location();
    /// ```
    ///
    /// Every entry of the stack is asked about at every move, so neither going back nor an address reaches a page the guard refuses, and again whenever what the guard reads changes, so signing out moves everyone off the private pages. An entry that comes to the same route as the one beneath it is folded into it. A redirect is asked about in turn, and a chain that never ends is an error in the log that leaves the stack as it was.
    ///
    /// A page the guard stops allowing is released by its host whatever its [`PagePolicy`](crate::PagePolicy), so the next person to sign in does not find what the last one left in it.
    ///
    /// The guard decides what is shown and protects no data. A later guard takes the place of an earlier one.
    pub fn guarded(self, guard: impl Fn(&R) -> Passage<R> + 'static) -> Self {
        let is_first = self.guard.peek_with(Option::is_none);
        self.guard.set(Some(Rc::new(Asked(guard))));
        if is_first {
            let settled = memo(move || {
                let stack = self.with_stack(<[R]>::to_vec);
                self.guard.with(Clone::clone)?.settled(stack)
            });
            effect(move || {
                let Some(settled) = settled.get() else {
                    return;
                };
                if self.peek_stack(|stack| stack != settled) {
                    self.write(settled);
                }
            });
        }
        self
    }

    /// Reactive read of whether the page on screen is the one `route` shows, whatever the parameters of either: what a link to that page reads for its `current:`.
    pub fn is_at(&self, route: &R) -> bool {
        self.stack
            .with(|stack| stack.last().is_some_and(|shown| shown.is_same_page(route)))
    }
}

impl<R: Clone + Serialize + Deserialize<'static> + 'static> Navigator<R> {
    /// A navigator whose stack survives a hot reload under `key`, as [`hot_signal`] keeps a value: it opens on the stack it had, or on `root` alone.
    ///
    /// One that [follows the address](Self::follow_location) needs no key, since the app's history is handed to every new library.
    pub fn kept(key: &str, root: R) -> Self {
        let stack = hot_signal(key, vec![root.clone()]);
        if stack.peek_with(Vec::is_empty) {
            stack.set(vec![root]);
        }
        Self::over(stack)
    }
}

impl<R: Route + 'static> Navigator<R> {
    /// Opens `route` as a link to it does: a new entry, unless it is the place already shown.
    pub(crate) fn visit(&self, route: R) {
        let address = route.to_location();
        let is_shown = self.peek_stack(|stack| {
            stack
                .last()
                .is_some_and(|shown| shown.to_location() == address)
        });
        if !is_shown {
            self.push(route);
        }
    }

    /// Reactive read of the current page's location — the address a platform's
    /// [`LocationSource`](telar::LocationSource) shows for it.
    pub fn location(&self) -> Location {
        self.current().to_location()
    }

    /// Reactive read of the whole stack as locations, root-first — what a target restores its native
    /// history from (a browser's session history, a desktop deep-link stack).
    pub fn locations(&self) -> Vec<Location> {
        self.with_stack(|s| s.iter().map(Route::to_location).collect())
    }

    /// Makes this stack the app's address, on every target: it opens on the location the app was launched or linked at, every push, pop and replace is reported to the platform's history, and the platform's own moves — a browser's back and forward, a link opened into the running app — become this stack.
    ///
    /// An address the route type knows no page for shows its [`not_found`](Route::not_found) page, in the address as it was given. A route type with none leaves the entry out rather than guess at it, and the platform's current entry is rewritten to what the stack shows instead, so a stale or hand-edited address settles on a real page without costing the user the entries before it. When nothing in the platform's history is recognized the stack stays as it was.
    ///
    /// The current route's [`title`](Route::title) becomes the page's part of the surface's title (see `telar::set_page_title`), and is derived again whenever the route — or anything its title reads, such as the active locale — moves.
    ///
    /// The route type's [`pages`](Route::pages) become the app's (`telar::location_pages`), which is how a prerender learns which addresses to write.
    ///
    /// One navigator follows the address at a time; a later call replaces an earlier one. The binding lasts as long as the reactive owner it was made under.
    pub fn follow_location(self) -> Self {
        let follower = Rc::new(Follower { nav: self });
        follower.adopt(&telar::pages_of(&telar::location_history()));
        let id = telar::follow_location_history(follower);
        let nav = self;
        telar::effect(move || telar::report_location_history(nav.locations()));
        telar::effect(move || {
            let title = nav.current().title();
            if telar::is_following_location_history(id) {
                telar::set_page_title(title);
            }
        });
        telar::on_cleanup(move || {
            if telar::is_following_location_history(id) {
                telar::set_page_title(None);
            }
            telar::unfollow_location_history(id);
        });
        self
    }
}

struct Follower<R: Route + 'static> {
    nav: Navigator<R>,
}

impl<R: Route + 'static> Follower<R> {
    /// Whether the stack is the one `history` writes.
    fn is_at(&self, history: &[Location]) -> bool {
        self.nav.peek_stack(|stack| {
            stack
                .iter()
                .map(Route::to_location)
                .eq(history.iter().cloned())
        })
    }
}

/// The page to show at `location`: the one it names, or the route type's own for an address it knows no page for.
fn route_at<R: Route>(location: &Location) -> Option<R> {
    R::from_location(location).or_else(|| R::not_found(location.clone()))
}

impl<R: Route + 'static> HistoryFollower for Follower<R> {
    fn adopt(&self, history: &[Location]) -> Adoption {
        let routes: Vec<R> = history.iter().filter_map(route_at).collect();
        let arrive = move |stack: &mut Vec<R>| {
            if !routes.is_empty() {
                stack.clone_from(&routes);
            }
        };
        let (routes, leaving) = self
            .nav
            .moved(&arrive)
            .unwrap_or_else(|| (self.nav.peek_stack(<[R]>::to_vec), Vec::new()));
        let shown: Vec<Location> = routes.iter().map(Route::to_location).collect();
        // An app that answers at once has left already, and is where the platform is.
        if self.nav.asks(Vec::new(), leaving, arrive) && !self.is_at(&shown) {
            return Adoption::Held;
        }
        // Before the stack moves, so the report its effect makes finds the platform already agreeing.
        if shown != history {
            telar::rewrite_location_history(shown.clone());
        }
        if !self.is_at(&shown) {
            self.nav.write(routes);
        }
        Adoption::Shown
    }

    fn push(&self, location: &Location) -> bool {
        route_at(location)
            .map(|route| self.nav.visit(route))
            .is_some()
    }

    fn replace(&self, location: &Location) -> bool {
        route_at(location)
            .map(|route| self.nav.replace(route))
            .is_some()
    }

    fn back(&self) -> bool {
        self.nav.pop()
    }

    fn can_back(&self) -> bool {
        self.nav.can_pop()
    }

    fn pages(&self) -> Vec<Location> {
        R::pages().iter().map(Route::to_location).collect()
    }

    fn has_page(&self, location: &Location) -> bool {
        R::from_location(location).is_some()
    }
}

#[cfg(test)]
#[path = "navigator.test.rs"]
mod tests;

#[cfg(test)]
#[path = "navigator.leaving.test.rs"]
mod leaving_tests;

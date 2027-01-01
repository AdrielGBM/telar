//! What keeps the pages of an app in step with its address, whether they stand on one stack or on one per tab.

use std::cell::RefCell;
use std::rc::Rc;

use telar::{Adoption, HistoryFollower, Location, LocationFormat, batch, untrack};

use crate::moves::Cause;
use crate::{Navigator, Route};

/// The stacks an app shows its pages on, one of them at a time on screen, as its address reaches them.
pub(crate) trait Stacks: Clone + 'static {
    /// What the pages are routed by.
    type Route: Route + 'static;
    /// Names one of the stacks.
    type Key: Clone + PartialEq + 'static;

    /// The stack on screen, subscribing the caller to which it is.
    fn on_screen(&self) -> Self::Key;

    /// The stack `key` names.
    fn navigator(&self, key: &Self::Key) -> Navigator<Self::Route>;

    /// The stack an address showing `routes`, one page or more, opens on, and what it then holds.
    fn place(&self, routes: Vec<Self::Route>) -> (Self::Key, Vec<Self::Route>);

    /// Puts the stack `key` on screen because the platform went there.
    fn bring(&self, key: &Self::Key);

    /// Whether the stack on screen was gone back to rather than chosen. Answers once for each time it was.
    fn take_went_back(&self) -> bool;

    /// Opens `route` as a link to it does.
    fn push(&self, route: Self::Route);

    /// Shows `route` in place of the page on screen.
    fn replace(&self, route: Self::Route);

    /// Asks for what the page a link to `route` opens reads, and opens nothing.
    fn prepare(&self, route: Self::Route);

    /// Goes back one page.
    fn back(&self) -> bool;

    /// Whether [`back`](Self::back) has a page to go to, subscribing the caller.
    fn can_back(&self) -> bool;
}

/// Makes the stack on screen the app's address, for as long as the reactive owner running now.
pub(crate) fn follow(stacks: impl Stacks) {
    let follower = Rc::new(Follower {
        stacks: stacks.clone(),
    });
    follower.adopt(&telar::pages_of(&telar::location_history()));
    let id = telar::follow_location_history(follower);
    let told = RefCell::new(untrack(|| stacks.on_screen()));
    let titled = stacks.clone();
    telar::effect(move || {
        let key = stacks.on_screen();
        let pages = stacks.navigator(&key).locations();
        let went_back = stacks.take_went_back();
        if !telar::is_following_location_history(id) {
            return;
        }
        if told.replace(key.clone()) == key {
            telar::report_location_history(pages);
        } else if went_back {
            telar::return_to_location_history(pages);
        } else {
            telar::visit_location_history(pages);
        }
    });
    telar::effect(move || {
        let title = titled.navigator(&titled.on_screen()).current().title();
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
}

pub(crate) struct Follower<S> {
    pub(crate) stacks: S,
}

/// The page to show at `location`: the one it names, or the route type's own for an address it knows no page for.
fn route_at<R: Route>(location: &Location) -> Option<R> {
    R::from_location(location).or_else(|| R::not_found(location.clone()))
}

impl<S: Stacks> Follower<S> {
    /// Tells the devtools of `location` where the routes know no page for it, whatever is shown there.
    fn tell_unknown(&self, cause: Cause, location: &Location) {
        if S::Route::from_location(location).is_none() {
            let shown = self.stacks.navigator(&untrack(|| self.stacks.on_screen()));
            shown
                .moves()
                .unknown(cause, || LocationFormat::root().format(location));
        }
    }
}

impl<S: Stacks> HistoryFollower for Follower<S> {
    fn adopt(&self, history: &[Location]) -> Adoption {
        if let Some(location) = history.last() {
            self.tell_unknown(Cause::Platform, location);
        }
        let routes: Vec<S::Route> = history.iter().filter_map(route_at).collect();
        let (key, placed) = match routes.is_empty() {
            true => (untrack(|| self.stacks.on_screen()), None),
            false => {
                let (key, placed) = self.stacks.place(routes);
                (key, Some(placed))
            }
        };
        let nav = self.stacks.navigator(&key);
        let arrive = move |stack: &mut Vec<S::Route>| {
            if let Some(placed) = &placed {
                stack.clone_from(placed);
            }
        };
        let asked_for = nav.asked_for(Cause::Platform, &arrive);
        let (routes, leaving) = nav.moved(&arrive).unwrap_or_else(|| {
            asked_for.endless();
            (nav.peek_stack(<[S::Route]>::to_vec), Vec::new())
        });
        let shown: Vec<Location> = routes.iter().map(Route::to_location).collect();
        let is_asking = {
            let (stacks, key, answered) = (self.stacks.clone(), key.clone(), leaving.clone());
            asked_for.ask(leaving, move || {
                batch(|| {
                    nav.move_past(Cause::Platform, answered, arrive);
                    stacks.bring(&key);
                });
            })
        };
        // An app that answers at once has left already, and is where the platform is.
        let has_arrived = || untrack(|| self.stacks.on_screen()) == key && nav.is_showing(&shown);
        if is_asking && !has_arrived() {
            return Adoption::Held;
        }
        // Before the stack moves, so the report its effect makes finds the platform already agreeing.
        if shown != history {
            telar::rewrite_location_history(shown.clone());
        }
        batch(|| {
            if !nav.is_showing(&shown) {
                asked_for.settled(&routes);
                nav.write(routes);
            }
            self.stacks.bring(&key);
        });
        Adoption::Shown
    }

    fn push(&self, location: &Location) -> bool {
        self.tell_unknown(Cause::Link, location);
        route_at(location)
            .map(|route| self.stacks.push(route))
            .is_some()
    }

    fn replace(&self, location: &Location) -> bool {
        self.tell_unknown(Cause::Link, location);
        route_at(location)
            .map(|route| self.stacks.replace(route))
            .is_some()
    }

    fn prepare(&self, location: &Location) {
        if let Some(route) = route_at(location) {
            self.stacks.prepare(route);
        }
    }

    fn back(&self) -> bool {
        self.stacks.back()
    }

    fn can_back(&self) -> bool {
        self.stacks.can_back()
    }

    fn pages(&self) -> Vec<Location> {
        S::Route::pages().iter().map(Route::to_location).collect()
    }

    fn has_page(&self, location: &Location) -> bool {
        S::Route::from_location(location).is_some()
    }
}

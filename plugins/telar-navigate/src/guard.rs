//! [`Passage`]: what a guard answers for a page, and what a stack comes to once each of its entries has been asked about.

use std::rc::Rc;

use crate::PageIdentity;

/// What a guard answers for a route, before its page is built: see [`Navigator::guarded`](crate::Navigator::guarded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passage<R> {
    /// The page opens.
    Open,
    /// This route stands in its place, and is asked about in turn.
    Redirect(R),
    /// Nothing can be said yet, as while a session is being restored. The route keeps its place and its address, the host shows its `waiting` content, and the page is built once the guard answers [`Open`](Self::Open).
    Wait,
}

/// How far a chain of redirects is followed before it counts as one that never ends.
const MAX_REDIRECTS: usize = 8;

/// Where a guard leaves a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Open,
    Waiting,
    Refused,
}

/// A guard as a navigator holds it, whose own route type needs no more than `Clone`.
pub(crate) trait Rule<R> {
    /// The stack `stack` comes to, or `None`, with an error in the log, where a redirect leads to another without end.
    fn settled(&self, stack: Vec<R>) -> Option<Vec<R>>;

    fn standing(&self, route: &R) -> Standing;
}

pub(crate) type Guard<R> = Rc<dyn Rule<R>>;

pub(crate) struct Asked<F>(pub(crate) F);

impl<F> Asked<F> {
    /// Every route the guard sends `route` through, itself first and the one it settles on last, or as an error those of a chain that never ends.
    fn followed<R: PageIdentity>(&self, route: R) -> Result<Vec<R>, Vec<R>>
    where
        F: Fn(&R) -> Passage<R>,
    {
        let mut chain = vec![route];
        while let Passage::Redirect(next) = (self.0)(&chain[chain.len() - 1]) {
            chain.push(next);
            if chain.len() > MAX_REDIRECTS + 1 {
                return Err(chain);
            }
        }
        Ok(chain)
    }
}

impl<R: PageIdentity, F: Fn(&R) -> Passage<R>> Rule<R> for Asked<F> {
    fn settled(&self, stack: Vec<R>) -> Option<Vec<R>> {
        let mut settled: Vec<R> = Vec::with_capacity(stack.len());
        let mut is_below_redirected = false;
        for route in stack {
            let mut chain = match self.followed(route) {
                Ok(chain) => chain,
                Err(chain) => {
                    tracing::error!(
                        ?chain,
                        "a guard redirects without end, so the stack stays as it was"
                    );
                    return None;
                }
            };
            let is_redirected = chain.len() > 1;
            let route = chain.pop()?;
            // Entries that were alike before the guard was asked are the caller's own.
            if (is_redirected || is_below_redirected) && settled.last() == Some(&route) {
                continue;
            }
            is_below_redirected = is_redirected;
            settled.push(route);
        }
        Some(settled)
    }

    fn standing(&self, route: &R) -> Standing {
        match (self.0)(route) {
            Passage::Open => Standing::Open,
            Passage::Wait => Standing::Waiting,
            Passage::Redirect(_) => match self.followed(route.clone()) {
                Ok(_) => Standing::Refused,
                Err(_) => Standing::Open,
            },
        }
    }
}

#[cfg(test)]
#[path = "guard.test.rs"]
mod tests;

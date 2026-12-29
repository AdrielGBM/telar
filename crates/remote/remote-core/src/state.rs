//! What a view reads of a resource: [`RemoteState`] and [`Activity`].

use std::rc::Rc;

/// What there is to show of something that arrives later. Whether a request is under way is not part of it: that is an [`Activity`], so a view that shows data is not woken because it is being refreshed.
#[derive(Clone, Debug)]
pub enum RemoteState<T, E> {
    /// Nothing was asked for.
    Idle,
    /// It was asked for and has not arrived.
    Loading,
    /// It arrived. It stays so while it is asked for again, and when that fails.
    Ready(T),
    /// It could not be had, and nothing of it is held from before.
    Failed(E),
}

impl<T, E> RemoteState<T, E> {
    /// Whether it was asked for and has yet to arrive.
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    /// Whether it arrived.
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_))
    }

    /// Whether it could not be had.
    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed(_))
    }

    /// What arrived, `None` in every other state.
    pub fn as_ready(&self) -> Option<&T> {
        match self {
            Self::Ready(data) => Some(data),
            _ => None,
        }
    }

    /// What arrived by value, `None` in every other state.
    pub fn into_ready(self) -> Option<T> {
        match self {
            Self::Ready(data) => Some(data),
            _ => None,
        }
    }

    /// Why it could not be had, `None` in every other state.
    pub fn as_failed(&self) -> Option<&E> {
        match self {
            Self::Failed(error) => Some(error),
            _ => None,
        }
    }

    /// The state with the data left out and the error put in `words`: what a component takes that shows only that something is loading, or why it failed.
    pub fn status(&self, words: impl FnOnce(&E) -> String) -> RemoteState<(), String> {
        match self {
            Self::Idle => RemoteState::Idle,
            Self::Loading => RemoteState::Loading,
            Self::Ready(_) => RemoteState::Ready(()),
            Self::Failed(error) => RemoteState::Failed(words(error)),
        }
    }
}

/// Two states that arrived are equal when they hold the same `Rc`, whatever is in it. The cache keeps the one it has when what arrives is equal to it, so nothing is lost by it, and a view matching on a long list never compares its rows.
impl<T, E: PartialEq> PartialEq for RemoteState<Rc<T>, E> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Idle, Self::Idle) | (Self::Loading, Self::Loading) => true,
            (Self::Ready(one), Self::Ready(other)) => Rc::ptr_eq(one, other),
            (Self::Failed(one), Self::Failed(other)) => one == other,
            _ => false,
        }
    }
}

impl<E: PartialEq> PartialEq for RemoteState<(), E> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Idle, Self::Idle)
            | (Self::Loading, Self::Loading)
            | (Self::Ready(()), Self::Ready(())) => true,
            (Self::Failed(one), Self::Failed(other)) => one == other,
            _ => false,
        }
    }
}

/// What is being done about a resource, whatever there is to show of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Activity {
    /// Nothing: it arrived, it could not be had, or nobody asked.
    Idle,
    /// It is being asked for.
    Fetching,
    /// It failed `failures` times in a row and is being tried again, or about to be.
    Retrying {
        /// How many times in a row it failed.
        failures: u32,
    },
    /// It is held back until there is a network.
    Waiting,
}

#[cfg(test)]
#[path = "state.test.rs"]
mod tests;

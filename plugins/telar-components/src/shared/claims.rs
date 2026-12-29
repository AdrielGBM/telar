//! [`Claims`]: what the controls built inside a component say to it, each withdrawn as the one that said it is cleaned up.

use telar::{RwSignal, on_cleanup, signal};

/// What a component holds of the controls built inside it, one `T` for each that spoke, in the order they did. A `Copy` handle on what the component keeps.
pub(crate) struct Claims<T: 'static>(RwSignal<Claimed<T>>);

#[derive(Clone)]
struct Claimed<T> {
    said: usize,
    held: Vec<(usize, T)>,
}

impl<T> Clone for Claims<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Claims<T> {}

impl<T: Clone + 'static> Claims<T> {
    pub(crate) fn new() -> Self {
        Self(signal(Claimed {
            said: 0,
            held: Vec::new(),
        }))
    }

    /// Holds `value` for the control being built, until that control is cleaned up.
    pub(crate) fn claim(&self, value: T) {
        let claims = self.0;
        let id = claims.peek_with(|claims| claims.said);
        claims.update(|claims| {
            claims.said += 1;
            claims.held.push((id, value));
        });
        on_cleanup(move || claims.update(|claims| claims.held.retain(|(at, _)| *at != id)));
    }

    /// Reads what is held, each with the number that tells it from every other the component ever held.
    pub(crate) fn with<R>(&self, read: impl FnOnce(&[(usize, T)]) -> R) -> R {
        self.0.with(|claims| read(&claims.held))
    }

    /// What is held now, read without subscribing.
    pub(crate) fn peek(&self) -> Vec<(usize, T)> {
        self.0.peek_with(|claims| claims.held.clone())
    }
}

//! How a required prop stands in a props builder while another prop may give it its value (`#[props(fills(label))]`): not set, filled by the other, or set by the call.

/// A required prop's place in its builder: the marker of one not set yet, a [`Filled`] one, or the value the call set.
pub trait PropSlot<T> {
    /// The place once another prop had its chance to fill it.
    type Filled;

    /// Puts `value` in the place, unless the call set it itself.
    fn fill(self, value: impl FnOnce() -> T) -> Self::Filled;
}

/// A required prop another one gave its value, which the call may still set.
pub struct Filled<T>(pub T);

impl<T> PropSlot<T> for Filled<T> {
    type Filled = Self;

    fn fill(self, value: impl FnOnce() -> T) -> Self {
        Self(value())
    }
}

impl<T> PropSlot<T> for T {
    type Filled = T;

    fn fill(self, _: impl FnOnce() -> T) -> T {
        self
    }
}

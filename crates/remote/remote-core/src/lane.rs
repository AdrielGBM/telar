//! [`Lane`]: which writes go one after another.

use std::any::Any;
use std::rc::Rc;

/// What puts writes in line. Those with equal lanes go one at a time, in the order they were run, whatever types they are of, so two quick edits of one thing never reach the server reversed.
///
/// It is equal to another made of an equal value of the same type, so an id of a type of its own is a lane of its own, where two bare numbers are one lane whatever each counts.
#[derive(Clone)]
pub struct Lane(Rc<dyn LaneValue>);

trait LaneValue: Any {
    fn is_same(&self, other: &dyn Any) -> bool;
}

impl<T: Eq + 'static> LaneValue for T {
    fn is_same(&self, other: &dyn Any) -> bool {
        other.downcast_ref::<T>() == Some(self)
    }
}

impl Lane {
    /// The lane of whatever is written under `value`.
    pub fn of(value: impl Eq + 'static) -> Self {
        Self(Rc::new(value))
    }
}

impl PartialEq for Lane {
    fn eq(&self, other: &Self) -> bool {
        let other: &dyn Any = &*other.0;
        self.0.is_same(other)
    }
}

impl Eq for Lane {}

#[cfg(test)]
#[path = "lane.test.rs"]
mod tests;

//! A value a control reads and writes without owning it.

use std::rc::Rc;

use crate::runtime::{self, SignalId};
use crate::{Kept, ReadSignal, RwSignal, untrack};

/// A value a control reads and writes without owning it: a signal, a part of a value a signal holds ([`RwSignal::bind`]), or a value only its owner may write ([`Binding::over`]), so a toggle flips one field of a settings struct as it would a signal of its own.
///
/// Reads are tracked as the source's are, and a write goes through the source, so everything reading the source, or another binding of it, runs again. It holds no value of its own, so there is nothing to keep in step.
///
/// A `Copy` handle: one bound straight to a signal lives as long as the signal, and one bound to a part of it goes with the owner it was made under, after which reading or writing it panics.
pub struct Binding<T: 'static>(Over<T>);

enum Over<T: 'static> {
    Signal(RwSignal<T>),
    Place {
        place: Kept<dyn Place<T>>,
        source: SignalId,
    },
}

/// What a binding reads and writes, other than the whole of a signal. Each lends its value exactly once.
trait Place<T> {
    fn read(&self, lend: &mut dyn FnMut(&T));
    fn peek(&self, lend: &mut dyn FnMut(&T));
    fn change(&self, change: &mut dyn FnMut(&mut T));
}

// Hand-written, because `#[derive]` would bound these on `T`, which names what is bound and never what the handle stores.
impl<T: 'static> Clone for Binding<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Binding<T> {}

impl<T: 'static> Clone for Over<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Over<T> {}

fn lent<T, R>(lend: impl FnOnce(&mut dyn FnMut(&T)), f: impl FnOnce(&T) -> R) -> R {
    let mut f = Some(f);
    let mut answer = None;
    lend(&mut |value| answer = f.take().map(|f| f(value)));
    answer.expect("a binding lends its value exactly once")
}

#[track_caller]
fn open<T>(place: Kept<dyn Place<T>>, used: &str) -> Rc<dyn Place<T>> {
    place.open(
        format_args!("binding of type {}", std::any::type_name::<T>()),
        used,
        "a binding made under one that lives as long",
    )
}

impl<T: 'static> Binding<T> {
    #[cfg_attr(debug_assertions, track_caller)]
    fn at<P: Place<T> + 'static>(source: SignalId, place: P) -> Self {
        Self(Over::Place {
            place: Kept::new(place, |held| {
                held.downcast::<P>().expect("binding type mismatch")
            }),
            source,
        })
    }

    /// A value worked out of `source` that something other than the signal writes, such as the parameters of a page, which its navigator alone moves: `read` works it out, subscribing as it does, and `write` is handed the new value.
    ///
    /// `source` is the signal `write` ends up writing and `read` reads, for a [`Transaction`](crate::Transaction) on the binding to claim and watch.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn over<S: 'static>(
        source: ReadSignal<S>,
        read: impl Fn() -> T + 'static,
        write: impl Fn(T) + 'static,
    ) -> Self {
        Self::at(source.id, Owned { read, write })
    }

    /// The signal every read and write goes through, which a [`Transaction`](crate::Transaction) on the binding claims and watches.
    pub(crate) fn source(&self) -> SignalId {
        match self.0 {
            Over::Signal(signal) => signal.id,
            Over::Place { source, .. } => source,
        }
    }

    /// Lends the value to `f`, subscribing the caller to the source, without copying it out.
    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        match self.0 {
            Over::Signal(signal) => signal.with(f),
            Over::Place { place, .. } => {
                let place = open(place, "read");
                lent(|lend| place.read(lend), f)
            }
        }
    }

    /// [`with`](Self::with) without subscribing the caller.
    #[track_caller]
    pub fn peek_with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        match self.0 {
            Over::Signal(signal) => signal.peek_with(f),
            Over::Place { place, .. } => {
                let place = open(place, "read");
                lent(|lend| place.peek(lend), f)
            }
        }
    }

    /// Changes the value in place and writes it through to the source once. Does nothing for a binding a teardown in progress has already freed, as writing a signal does.
    #[track_caller]
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        match self.0 {
            Over::Signal(signal) => signal.update(f),
            Over::Place { place, .. } => {
                if place.get().is_none() && runtime::is_tearing_down() {
                    return;
                }
                let place = open(place, "written");
                let mut f = Some(f);
                place.change(&mut |value| {
                    if let Some(f) = f.take() {
                        f(value);
                    }
                });
            }
        }
    }

    /// Writes `value` through to the source.
    #[track_caller]
    pub fn set(&self, value: T) {
        self.update(move |slot| *slot = value);
    }

    /// A part of the bound value, or a value worked out of it, that can be written back: `read` takes it from the value and `write` puts a new one into it. Reading it reads this binding, and writing it updates this binding in place.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn bind<U: 'static>(
        self,
        read: impl Fn(&T) -> U + 'static,
        write: impl Fn(&mut T, U) + 'static,
    ) -> Binding<U> {
        let of = self;
        Binding::at(self.source(), Part { of, read, write })
    }
}

impl<T: Clone + 'static> Binding<T> {
    /// The value now, subscribing the caller to the source.
    #[track_caller]
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    /// The value now, without subscribing the caller.
    #[track_caller]
    pub fn peek(&self) -> T {
        self.peek_with(T::clone)
    }

    /// This binding, running `heard` with the value after each write made through it: what a control writes when the person changes its value, and not what anything else writes to the source. `heard` may write the source itself, as to take back what was chosen.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn on_set(self, heard: impl Fn(T) + 'static) -> Self {
        Self::at(self.source(), Heard { of: self, heard })
    }
}

impl<T: PartialEq + 'static> Binding<T> {
    /// Writes `value` only when it differs from the value now, returning whether it wrote; the comparison does not subscribe the caller.
    #[track_caller]
    pub fn set_if_changed(&self, value: T) -> bool {
        let changed = self.peek_with(|now| *now != value);
        if changed {
            self.set(value);
        }
        changed
    }
}

impl<T: 'static> From<RwSignal<T>> for Binding<T> {
    fn from(signal: RwSignal<T>) -> Self {
        Self(Over::Signal(signal))
    }
}

/// A part of a bound value, or a value worked out of it.
struct Part<T: 'static, R, W> {
    of: Binding<T>,
    read: R,
    write: W,
}

impl<T, U, R: Fn(&T) -> U, W: Fn(&mut T, U)> Place<U> for Part<T, R, W> {
    fn read(&self, lend: &mut dyn FnMut(&U)) {
        self.of.with(|value| lend(&(self.read)(value)));
    }

    fn peek(&self, lend: &mut dyn FnMut(&U)) {
        self.of.peek_with(|value| lend(&(self.read)(value)));
    }

    fn change(&self, change: &mut dyn FnMut(&mut U)) {
        self.of.update(|value| {
            let mut part = (self.read)(value);
            change(&mut part);
            (self.write)(value, part);
        });
    }
}

/// A value its owner works out and writes.
struct Owned<R, W> {
    read: R,
    write: W,
}

impl<T, R: Fn() -> T, W: Fn(T)> Place<T> for Owned<R, W> {
    fn read(&self, lend: &mut dyn FnMut(&T)) {
        lend(&(self.read)());
    }

    fn peek(&self, lend: &mut dyn FnMut(&T)) {
        lend(&untrack(&self.read));
    }

    fn change(&self, change: &mut dyn FnMut(&mut T)) {
        let mut value = untrack(&self.read);
        change(&mut value);
        (self.write)(value);
    }
}

/// The whole of a bound value, with what hears each write made through it.
struct Heard<T: 'static, H> {
    of: Binding<T>,
    heard: H,
}

impl<T: Clone, H: Fn(T)> Place<T> for Heard<T, H> {
    fn read(&self, lend: &mut dyn FnMut(&T)) {
        self.of.with(lend);
    }

    fn peek(&self, lend: &mut dyn FnMut(&T)) {
        self.of.peek_with(lend);
    }

    fn change(&self, change: &mut dyn FnMut(&mut T)) {
        self.of.update(change);
        (self.heard)(self.of.peek());
    }
}

/// Whether a value is the one bound.
struct Is<T: 'static> {
    of: Binding<T>,
    value: T,
}

impl<T: PartialEq + Clone> Place<bool> for Is<T> {
    fn read(&self, lend: &mut dyn FnMut(&bool)) {
        lend(&self.of.with(|held| *held == self.value));
    }

    fn peek(&self, lend: &mut dyn FnMut(&bool)) {
        lend(&self.of.peek_with(|held| *held == self.value));
    }

    fn change(&self, change: &mut dyn FnMut(&mut bool)) {
        let mut on = self.of.peek_with(|held| *held == self.value);
        change(&mut on);
        if on {
            self.of.set_if_changed(self.value.clone());
        }
    }
}

impl<T: 'static> RwSignal<T> {
    /// A part of the value, or a value worked out of it, that can be written back: `read` takes it from the value and `write` puts a new one into it, as `settings.bind(|s| s.grid, |s, on| s.grid = on)` binds one field. Reading it reads this signal, and writing it updates this signal in place.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn bind<U: 'static>(
        self,
        read: impl Fn(&T) -> U + 'static,
        write: impl Fn(&mut T, U) + 'static,
    ) -> Binding<U> {
        Binding::from(self).bind(read, write)
    }
}

impl<T: PartialEq + Clone + 'static> Binding<T> {
    /// Whether `value` is the value bound, as a state that can be written: reading it says whether it is, writing `true` makes it the value bound, and writing `false` leaves the value as it is, since one of a set of choices is turned off only by another being chosen. One per value binds a set of single-choice rows or toggles to one value, `settings.bind(…).is(Zoom::Fit)`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn is(self, value: T) -> Binding<bool> {
        Binding::at(self.source(), Is { of: self, value })
    }
}

impl<T: PartialEq + Clone + 'static> RwSignal<T> {
    /// Whether `value` is the value held, as [`Binding::is`] says of a binding: one per value binds a set of single-choice rows or toggles to one signal, `theme.is(Theme::Dark)`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn is(self, value: T) -> Binding<bool> {
        Binding::from(self).is(value)
    }
}

impl<T: PartialEq + Clone + 'static> Binding<Vec<T>> {
    /// Whether `value` is among the values bound, as a state that can be written: reading it says whether it is, writing `true` adds it at the end while it is not, and writing `false` takes it out, so each value is held once. One per value binds a set of checkboxes, switches or toggles to one list.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn holds(self, value: T) -> Binding<bool> {
        let held = value.clone();
        self.bind(
            move |values| values.contains(&held),
            move |values, on| match (on, values.contains(&value)) {
                (true, false) => values.push(value.clone()),
                (false, true) => values.retain(|other| *other != value),
                _ => {}
            },
        )
    }
}

impl<T: PartialEq + Clone + 'static> RwSignal<Vec<T>> {
    /// Whether `value` is among the values held, as [`Binding::holds`] says of a binding: one per value binds a set of checkboxes or switches to one list, `layers.holds("logo")`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn holds(self, value: T) -> Binding<bool> {
        Binding::from(self).holds(value)
    }
}

#[cfg(test)]
#[path = "binding.test.rs"]
mod tests;

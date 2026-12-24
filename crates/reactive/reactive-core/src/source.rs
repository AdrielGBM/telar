//! Reading a value that may or may not be a signal.

use std::rc::Rc;

use crate::runtime::SignalId;
use crate::{Memo, ReadSignal, RwSignal, memo};

/// Anything a derivation — or a widget — can read reactively: either handle on a signal, or a value already derived once.
///
/// One trait rather than a `derive`/`derive_from`/`map` family, because the difference between them was never about behavior: a widget reading a service, a read handle, or something derived all want the same thing, and three spellings of it only meant picking the wrong one and chasing a type error.
///
/// A widget that takes `impl Source<Value = T>` instead of `RwSignal<T>` can be fed a derivation. One that takes the signal cannot, and that is how a catalog ends up re-implemented next to it — a card wanting a percentage computed from two services has nothing to hand a widget that insists on a signal it can write.
pub trait Source {
    /// What a read yields.
    type Value;
    /// Reads the value, subscribing the running derivation to whatever it came from.
    fn read(&self) -> Self::Value;
}

impl<T: Clone + 'static> Source for RwSignal<T> {
    type Value = T;
    fn read(&self) -> T {
        self.get()
    }
}

impl<T: Clone + 'static> Source for ReadSignal<T> {
    type Value = T;
    fn read(&self) -> T {
        self.get()
    }
}

impl<T: Clone + 'static> Source for Memo<T> {
    type Value = T;
    fn read(&self) -> T {
        self.get()
    }
}

/// A plain value reads as itself, so a widget taking a [`Source`] still accepts a constant without the caller wrapping it in a signal that will never change.
impl Source for f32 {
    type Value = f32;
    fn read(&self) -> f32 {
        *self
    }
}

impl Source for bool {
    type Value = bool;
    fn read(&self) -> bool {
        *self
    }
}

/// A value derived from another, recomputed when its source moves.
///
/// **A derivation is a [`Memo`], never a signal written by an effect**: a memo *is* the derived value, where a signal written by an effect is a second copy of it that has to be kept in step.
#[cfg_attr(debug_assertions, track_caller)]
pub fn derive<S, U>(source: S, map: impl Fn(S::Value) -> U + 'static) -> Memo<U>
where
    S: Source + 'static,
    U: PartialEq + 'static,
{
    memo(move || map(source.read()))
}

/// [`derive`](fn@derive) over two sources, recomputed when either moves — a label that reads a level and whether it is charging, and has to follow both.
#[cfg_attr(debug_assertions, track_caller)]
pub fn derive_pair<A, B, U>(
    first: A,
    second: B,
    map: impl Fn(A::Value, B::Value) -> U + 'static,
) -> Memo<U>
where
    A: Source + 'static,
    B: Source + 'static,
    U: PartialEq + 'static,
{
    memo(move || map(first.read(), second.read()))
}

type Lend<T> = Rc<dyn Fn(&mut dyn FnMut(&T))>;
type Change<T> = Rc<dyn Fn(&mut dyn FnMut(&mut T))>;

/// A value a control reads and writes without owning it: a signal, or a part of a value a signal holds ([`RwSignal::bind`]), so a toggle flips one field of a settings struct as it would a signal of its own.
///
/// Reads are tracked as the source's are, and a write goes through the source, so everything reading the source, or another binding of it, runs again. It holds no value of its own, so there is nothing to keep in step.
pub struct Binding<T: 'static> {
    read: Lend<T>,
    peek: Lend<T>,
    change: Change<T>,
    /// The signal every read and write goes through, which a [`Transaction`](crate::Transaction) on the binding claims and watches.
    pub(crate) source: SignalId,
}

impl<T: 'static> Clone for Binding<T> {
    fn clone(&self) -> Self {
        Self {
            read: Rc::clone(&self.read),
            peek: Rc::clone(&self.peek),
            change: Rc::clone(&self.change),
            source: self.source,
        }
    }
}

fn lent<T, R>(lend: &Lend<T>, f: impl FnOnce(&T) -> R) -> R {
    let mut f = Some(f);
    let mut answer = None;
    lend(&mut |value| answer = f.take().map(|f| f(value)));
    answer.expect("a binding lends its value exactly once")
}

impl<T: 'static> Binding<T> {
    /// A binding that works its value out whole on each read and hands a changed one to `write`, for a value that is not a place in its source.
    fn worked_out(
        source: SignalId,
        read: impl Fn() -> T + 'static,
        peek: impl Fn() -> T + 'static,
        write: impl Fn(T) + 'static,
    ) -> Self {
        let peek = Rc::new(peek);
        let peeked = Rc::clone(&peek);
        Self {
            read: Rc::new(move |lend| lend(&read())),
            peek: Rc::new(move |lend| lend(&peeked())),
            change: Rc::new(move |change| {
                let mut value = peek();
                change(&mut value);
                write(value);
            }),
            source,
        }
    }

    /// Lends the value to `f`, subscribing the caller to the source, without copying it out.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        lent(&self.read, f)
    }

    /// [`with`](Self::with) without subscribing the caller.
    pub fn peek_with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        lent(&self.peek, f)
    }

    /// Changes the value in place and writes it through to the source once.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let mut f = Some(f);
        (self.change)(&mut |value| {
            if let Some(f) = f.take() {
                f(value);
            }
        });
    }

    /// Writes `value` through to the source.
    pub fn set(&self, value: T) {
        self.update(move |slot| *slot = value);
    }
}

impl<T: 'static> Binding<T> {
    /// This binding, running `heard` with the value after each write made through it: what a control writes when the person changes its value, and not what anything else writes to the source.
    pub fn on_set(self, heard: impl Fn(&T) + 'static) -> Self {
        let target = self.clone();
        let change = Rc::clone(&self.change);
        Self {
            change: Rc::new(move |edit| {
                change(edit);
                target.peek_with(&heard);
            }),
            ..self
        }
    }
}

impl<T: Clone + 'static> Binding<T> {
    /// The value now, subscribing the caller to the source.
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    /// The value now, without subscribing the caller.
    pub fn peek(&self) -> T {
        self.peek_with(T::clone)
    }
}

impl<T: PartialEq + 'static> Binding<T> {
    /// Writes `value` only when it differs from the value now, returning whether it wrote; the comparison does not subscribe the caller.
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
        Self {
            read: Rc::new(move |lend| signal.with(|value| lend(value))),
            peek: Rc::new(move |lend| signal.peek_with(|value| lend(value))),
            change: Rc::new(move |change| signal.update(|value| change(value))),
            source: signal.id,
        }
    }
}

impl<T: Clone + 'static> Source for Binding<T> {
    type Value = T;
    fn read(&self) -> T {
        self.get()
    }
}

impl<T: 'static> Binding<T> {
    /// A part of the bound value, or a value worked out of it, that can be written back: `read` takes it from the value and `write` puts a new one into it. Reading it reads this binding, and writing it updates this binding in place.
    pub fn bind<U: 'static>(
        self,
        read: impl Fn(&T) -> U + 'static,
        write: impl Fn(&mut T, U) + 'static,
    ) -> Binding<U> {
        let source = self.source;
        let read = Rc::new(read);
        let (peeked, changed) = (Rc::clone(&read), Rc::clone(&read));
        let (tracked, untracked, target) = (self.clone(), self.clone(), self);
        Binding {
            read: Rc::new(move |lend| tracked.with(|value| lend(&read(value)))),
            peek: Rc::new(move |lend| untracked.peek_with(|value| lend(&peeked(value)))),
            change: Rc::new(move |change| {
                target.update(|value| {
                    let mut part = changed(value);
                    change(&mut part);
                    write(value, part);
                })
            }),
            source,
        }
    }
}

impl<T: 'static> RwSignal<T> {
    /// A part of the value, or a value worked out of it, that can be written back: `read` takes it from the value and `write` puts a new one into it, as `settings.bind(|s| s.grid, |s, on| s.grid = on)` binds one field. Reading it reads this signal, and writing it updates this signal in place.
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
    pub fn is(self, value: T) -> Binding<bool> {
        let source = self.source;
        let (read, peek, write) = (self.clone(), self.clone(), self);
        let (read_as, peek_as) = (value.clone(), value.clone());
        Binding::worked_out(
            source,
            move || read.with(|held| *held == read_as),
            move || peek.peek_with(|held| *held == peek_as),
            move |on| {
                if on {
                    write.set_if_changed(value.clone());
                }
            },
        )
    }
}

impl<T: PartialEq + Clone + 'static> RwSignal<T> {
    /// Whether `value` is the value held, as [`Binding::is`] says of a binding: one per value binds a set of single-choice rows or toggles to one signal, `theme.is(Theme::Dark)`.
    pub fn is(self, value: T) -> Binding<bool> {
        Binding::from(self).is(value)
    }
}

impl<T: PartialEq + Clone + 'static> Binding<Vec<T>> {
    /// Whether `value` is among the values bound, as a state that can be written: reading it says whether it is, writing `true` adds it at the end while it is not, and writing `false` takes it out, so each value is held once. One per value binds a set of checkboxes, switches or toggles to one list.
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
    pub fn holds(self, value: T) -> Binding<bool> {
        Binding::from(self).holds(value)
    }
}

#[cfg(test)]
#[path = "source.test.rs"]
mod tests;

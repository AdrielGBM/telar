//! A prop that follows state, in the one shape a call site never has to think about.

use std::any::Any;
use std::rc::Rc;

use crate::runtime::Slot;
use crate::{Binding, Memo, ReadSignal, RwSignal};

/// A value a widget re-reads every time it renders: a constant, a signal, or a derivation, erased into one type so the widget's field does not have to name which.
///
/// **What this is for.** A component that declares `RwSignal<T>` can only be fed a signal, so an application with a value computed from two services has nothing to hand it and re-implements the widget instead. One that declares `T` freezes at construction. `Reactive<T>` is the field type for a prop that must *read* state, and the call site writes whatever it has: `label:"Save"`, `label:name`, `label:total`.
///
/// **Reading, never writing.** A prop the widget writes back — a checkbox's `checked`, a field's `value` — stays `RwSignal<T>`, because there is nothing for a reading closure to write to. That distinction is the component's own declaration, which is the point: the caller writes the handle either way and the compiler decides what it meant.
///
/// **What converts into one is [`IntoReactive`].** A value, a signal, a memo, another `Reactive`, and whatever a type says stands for one; a closure is the one case it cannot hold, since a closure type could be any of those too, and it gets [`Reactive::of`].
///
/// **A `Copy` handle.** What it reads is kept by the owner active when it was made and goes with it, after which reading it panics; what may outlive that owner holds what [`keep`](Self::keep) gives. A signal or a memo is read as itself, for as long as it lives, and a literal, a default, a number and a `bool` are in the handle, which any number of props take without a word to the runtime.
pub struct Reactive<T: 'static>(Read<T>);

enum Read<T: 'static> {
    Scalar(Scalar),
    Literal(&'static str, fn(&'static str) -> T),
    Default(fn() -> T),
    Constant(Slot),
    Signal(ReadSignal<T>),
    Memo(Memo<T>),
    Binding(Binding<T>),
    /// A closure, and what calls it, which alone knows its type.
    Closure(Slot, fn(&dyn Any) -> T),
}

// Hand-written, because `#[derive]` would bound these on `T`, which names what is read and never what the handle stores.
impl<T: 'static> Clone for Reactive<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Reactive<T> {}

impl<T: 'static> Clone for Read<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Read<T> {}

macro_rules! scalars {
    ($($name:ident: $ty:ty),* $(,)?) => {
        /// A constant small and common enough to sit in the handle.
        #[derive(Clone, Copy)]
        enum Scalar {
            $($name($ty)),*
        }

        impl Scalar {
            fn of(value: &dyn Any) -> Option<Self> {
                $(if let Some(value) = value.downcast_ref::<$ty>() {
                    return Some(Self::$name(*value));
                })*
                None
            }

            fn read<T: Clone + 'static>(self) -> T {
                let held: &dyn Any = match &self {
                    $(Self::$name(value) => value),*
                };
                held.downcast_ref::<T>().expect("scalar type mismatch").clone()
            }
        }
    };
}

scalars!(
    Bool: bool,
    F32: f32,
    F64: f64,
    I32: i32,
    I64: i64,
    U32: u32,
    U64: u64,
    Usize: usize,
);

impl<T: 'static> Reactive<T> {
    /// A value that never changes.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn constant(value: T) -> Self {
        Self(match Scalar::of(&value) {
            Some(scalar) => Read::Scalar(scalar),
            None => Read::Constant(Slot::new(Rc::new(value))),
        })
    }

    /// What `make` makes, each time it is read: a prop's default, which a component built a thousand times without setting it keeps nothing for. `make` captures nothing, and answers the same each time.
    pub const fn default_to(make: fn() -> T) -> Self {
        Self(Read::Default(make))
    }

    /// Words written in the source, which `read` makes a value of each time they are read.
    pub const fn literal(text: &'static str, read: fn(&'static str) -> T) -> Self {
        Self(Read::Literal(text, read))
    }

    /// A reading derived on the spot — `Reactive::of(move || a.get() + b.get())`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn of<F: Fn() -> T + 'static>(read: F) -> Self {
        Self(Read::Closure(Slot::new(Rc::new(read)), |held| {
            held.downcast_ref::<F>().expect("reading type mismatch")()
        }))
    }
}

impl<T: Clone + 'static> Reactive<T> {
    /// What `read` yields, followed only when working it out read state: a constant when it read none, so a value that cannot change is held as itself. What `read` returns is anything that reads as a `T` ([`IntoReactive`]), so a reading built to be kept (`Reactive::of(…)`, a signal) arrives as it was made.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn follow<U: IntoReactive<T>>(read: impl Fn() -> U + 'static) -> Self {
        match crate::without_state(&read) {
            Some(first) => first.into_reactive(),
            None => Self::of(move || match read().into_source() {
                ReactiveSource::Constant(value) => value,
                ReactiveSource::Reading(reading) => reading.get(),
            }),
        }
    }

    /// The current value: a clone of the constant, or what the reading yields now, subscribing the running derivation to any signal it reads.
    #[track_caller]
    pub fn get(&self) -> T {
        match self.0 {
            Read::Scalar(scalar) => scalar.read(),
            Read::Literal(text, read) => read(text),
            Read::Default(make) => make(),
            Read::Constant(slot) => constant_in(&*self.held(slot)),
            Read::Signal(signal) => signal.get(),
            Read::Memo(memo) => memo.get(),
            Read::Binding(binding) => binding.get(),
            Read::Closure(slot, call) => call(&*self.held(slot)),
        }
    }

    /// The value of one that never changes, and `None` for a reading, whose value may.
    #[track_caller]
    pub fn constant_value(&self) -> Option<T> {
        match self.0 {
            Read::Scalar(_) | Read::Literal(..) | Read::Default(_) | Read::Constant(_) => {
                Some(self.get())
            }
            Read::Signal(_) | Read::Memo(_) | Read::Binding(_) | Read::Closure(..) => None,
        }
    }

    /// The reading itself, for whoever may outlive the owner this handle goes with: taken while that owner is alive, and run for as long as what it reads is there.
    #[track_caller]
    pub fn keep(self) -> Rc<dyn Fn() -> T> {
        match self.0 {
            Read::Constant(slot) => {
                let held = self.held(slot);
                Rc::new(move || constant_in(&*held))
            }
            Read::Closure(slot, call) => {
                let held = self.held(slot);
                Rc::new(move || call(&*held))
            }
            _ => Rc::new(move || self.get()),
        }
    }

    #[track_caller]
    fn held(&self, slot: Slot) -> Rc<dyn Any> {
        match slot.get() {
            Some(held) => held,
            None => slot.gone(
                format_args!("reading of type {}", std::any::type_name::<T>()),
                "read",
                crate::kept::KEEP_GIVES,
            ),
        }
    }
}

fn constant_in<T: Clone + 'static>(held: &dyn Any) -> T {
    held.downcast_ref::<T>()
        .expect("constant type mismatch")
        .clone()
}

impl<T: Default + 'static> Default for Reactive<T> {
    fn default() -> Self {
        Self::default_to(T::default)
    }
}

/// What a value that reads as a `T` turned out to be, which [`IntoReactive`] answers with.
pub enum ReactiveSource<T: 'static> {
    /// A value that never changes.
    Constant(T),
    /// A reading made already.
    Reading(Reactive<T>),
}

impl<T: Clone + 'static> ReactiveSource<T> {
    /// This source, with a reading that never changes made the constant it is: for whoever sets something once where it can and follows it where it must.
    #[track_caller]
    pub fn settled(self) -> Self {
        match self {
            Self::Constant(value) => Self::Constant(value),
            Self::Reading(reading) => match reading.constant_value() {
                Some(value) => Self::Constant(value),
                None => Self::Reading(reading),
            },
        }
    }

    /// What reads it, for whoever may outlive the owner active now, as [`Reactive::keep`] gives it.
    #[track_caller]
    pub fn keep(self) -> Rc<dyn Fn() -> T> {
        match self {
            Self::Constant(value) => Rc::new(move || value.clone()),
            Self::Reading(reading) => reading.keep(),
        }
    }
}

/// What reads as a `T`: the value itself, a reading of one ([`Reactive`], a signal, a memo), or a value its type says stands for one, as a color stands for a tone. What a `Reactive<T>` prop takes, so a caller hands it whichever it has.
///
/// A trait of its own rather than `Into<Reactive<T>>`, because a type that stands for a `T` (a color for a tone) cannot say so through `From`: neither `From` nor `Reactive` is its crate's to implement.
pub trait IntoReactive<T: 'static>: Sized {
    /// This value as what it is, a constant or a reading, with nothing kept for it yet.
    fn into_source(self) -> ReactiveSource<T>;

    /// Converts into a [`Reactive`] that yields this value or follows this source.
    #[cfg_attr(debug_assertions, track_caller)]
    fn into_reactive(self) -> Reactive<T> {
        match self.into_source() {
            ReactiveSource::Constant(value) => Reactive::constant(value),
            ReactiveSource::Reading(reading) => reading,
        }
    }
}

impl<T: 'static> IntoReactive<T> for T {
    fn into_source(self) -> ReactiveSource<T> {
        ReactiveSource::Constant(self)
    }
}

macro_rules! read_as_themselves {
    ($($handle:ident => $read:expr),* $(,)?) => {
        $(
            impl<T: 'static> IntoReactive<T> for $handle<T> {
                fn into_source(self) -> ReactiveSource<T> {
                    ReactiveSource::Reading($read(self))
                }
            }
        )*
    };
}

read_as_themselves!(
    Reactive => |reading| reading,
    RwSignal => |signal: RwSignal<T>| Reactive(Read::Signal(signal.read_only())),
    ReadSignal => |signal| Reactive(Read::Signal(signal)),
    Memo => |memo| Reactive(Read::Memo(memo)),
    Binding => |binding| Reactive(Read::Binding(binding)),
);

/// The literal a call site actually writes. Without it every `label:"Save"` would need a `.to_string()`.
impl IntoReactive<String> for &'static str {
    fn into_source(self) -> ReactiveSource<String> {
        ReactiveSource::Reading(Reactive::literal(self, str::to_owned))
    }
}

/// Words written for text that may be absent, as a field's description is: written, they are there. Without it `description:"…"` would need a `Some(….into())`.
impl IntoReactive<Option<String>> for &'static str {
    fn into_source(self) -> ReactiveSource<Option<String>> {
        ReactiveSource::Reading(Reactive::literal(self, |text| Some(text.to_owned())))
    }
}

/// The text a call site formats for text that may be absent: `description:"{count} layers"` is there as it reads.
impl IntoReactive<Option<String>> for String {
    fn into_source(self) -> ReactiveSource<Option<String>> {
        ReactiveSource::Constant(Some(self))
    }
}

/// A number written where there may be none, as how far a progress bar has come is: written, it is there.
impl IntoReactive<Option<f32>> for f32 {
    fn into_source(self) -> ReactiveSource<Option<f32>> {
        ReactiveSource::Constant(Some(self))
    }
}

macro_rules! read_as_present {
    ($($handle:ident),* $(,)?) => {
        $(
            /// A reading that always has a number, where there may be none.
            impl IntoReactive<Option<f32>> for $handle<f32> {
                #[cfg_attr(debug_assertions, track_caller)]
                fn into_source(self) -> ReactiveSource<Option<f32>> {
                    ReactiveSource::Reading(Reactive::of(move || Some(self.get())))
                }
            }
        )*
    };
}

read_as_present!(Reactive, RwSignal, ReadSignal, Memo, Binding);

/// One message written where several may be said, as a field's errors are: `error:"Choose a layer"` is a list of that one.
impl IntoReactive<Vec<String>> for &'static str {
    fn into_source(self) -> ReactiveSource<Vec<String>> {
        ReactiveSource::Reading(Reactive::literal(self, |text| vec![text.to_owned()]))
    }
}

/// One formatted message where several may be said: `error:"{count} layers are locked"` is a list of that one.
impl IntoReactive<Vec<String>> for String {
    fn into_source(self) -> ReactiveSource<Vec<String>> {
        ReactiveSource::Constant(vec![self])
    }
}

/// Words written where several are taken, as a row's keywords are: `keywords:(["theme", "appearance"])` is a list of those two.
impl<const N: usize> IntoReactive<Vec<String>> for [&'static str; N] {
    fn into_source(self) -> ReactiveSource<Vec<String>> {
        ReactiveSource::Constant(self.map(str::to_owned).into())
    }
}

/// A message that may be absent where several may be said: `None` is no message, and `Some` a list of one, so a check that finds one thing wrong at most hands over what it found.
impl IntoReactive<Vec<String>> for Option<String> {
    fn into_source(self) -> ReactiveSource<Vec<String>> {
        ReactiveSource::Constant(self.into_iter().collect())
    }
}

#[cfg(test)]
#[path = "reactive.test.rs"]
mod tests;

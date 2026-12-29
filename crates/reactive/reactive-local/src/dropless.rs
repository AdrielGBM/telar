use std::cell::{Cell, RefCell};
use std::thread::LocalKey;

/// Declares thread-locals as [`std::thread_local!`] does, each a [`DroplessKey`](crate::DroplessKey), and refuses to compile one whose type has a destructor.
///
/// Where the standard library spends a key of the system on each thread-local, which Android lets a process have some 128 of, every static declared here shares one, so neither an app nor the crates it links can run out by declaring more.
///
/// On glibc a thread-local whose type has a destructor pins the library that registered it until its thread exits, so one a hot-reloaded or embedded app reaches keeps that whole build mapped, code and statics, after its host has unloaded it. Every crate an app links declares its thread-locals with this macro instead, which the `every_thread_local_an_app_links_is_dropless` test holds the workspace to.
///
/// A slot holding the app's state is declared `released`: it is a [`Released`](crate::thread_exit::Released), a `RefCell` that hands its own release to [`on_release`](crate::thread_exit::on_release) the first time it is reached, so what it holds is freed when its thread is released, as a host releases a guest's before unloading it. Anything else that needs freeing goes in a [`ManuallyDrop`](std::mem::ManuallyDrop) or behind a raw pointer, its release handed to [`thread_exit`](crate::thread_exit) by hand.
///
/// ```
/// use std::cell::Cell;
///
/// telar_reactive_local::dropless_thread_local! {
///     static DEPTH: Cell<usize> = const { Cell::new(0) };
///     static NAMES: released Vec<String> = const { Vec::new() };
/// }
/// # DEPTH.with(|depth| depth.set(1));
/// # NAMES.with(|names| names.borrow_mut().push("kept".to_owned()));
/// ```
///
/// ```compile_fail,E0080
/// telar_reactive_local::dropless_thread_local! {
///     static NAMES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
/// }
/// ```
#[macro_export]
macro_rules! dropless_thread_local {
    () => {};
    ($(#[$attr:meta])* $vis:vis static $name:ident: released $t:ty = const $init:block $(; $($rest:tt)*)?) => {
        $(#[$attr])* $vis const $name: $crate::DroplessKey<$crate::thread_exit::Released<$t>> =
            $crate::__dropless_key!($crate::thread_exit::Released<$t>, const {
                $crate::thread_exit::Released::new($init, || $init, || $name.with($crate::thread_exit::Released::release))
            });
        $($crate::dropless_thread_local!($($rest)*);)?
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident: released $t:ty = $init:expr $(; $($rest:tt)*)?) => {
        $(#[$attr])* $vis const $name: $crate::DroplessKey<$crate::thread_exit::Released<$t>> =
            $crate::__dropless_key!($crate::thread_exit::Released<$t>,
                $crate::thread_exit::Released::new($init, || $init, || $name.with($crate::thread_exit::Released::release))
            );
        $($crate::dropless_thread_local!($($rest)*);)?
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = const $init:block $(; $($rest:tt)*)?) => {
        $(#[$attr])* $vis const $name: $crate::DroplessKey<$t> = {
            $crate::__refuse_destructor!($name: $t);
            $crate::__dropless_key!($t, const $init)
        };
        $($crate::dropless_thread_local!($($rest)*);)?
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = $init:expr $(; $($rest:tt)*)?) => {
        $(#[$attr])* $vis const $name: $crate::DroplessKey<$t> = {
            $crate::__refuse_destructor!($name: $t);
            $crate::__dropless_key!($t, $init)
        };
        $($crate::dropless_thread_local!($($rest)*);)?
    };
}

/// How this target keeps a dropless thread-local: laid out by the linker, which costs nothing to reach, or in the thread's table where the standard library would spend a key on each.
#[cfg(not(target_os = "android"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __dropless_key {
    ($t:ty, $($init:tt)*) => {
        $crate::DroplessKey::new(|| {
            ::std::thread_local!(static __TELAR_VALUE: $t = $($init)*);
            $crate::Reached::linked(&__TELAR_VALUE)
        })
    };
}

#[cfg(target_os = "android")]
#[doc(hidden)]
#[macro_export]
macro_rules! __dropless_key {
    ($t:ty, $($init:tt)*) => {
        $crate::__key_in_table!($t, $($init)*)
    };
}

#[cfg(any(target_os = "android", all(test, unix)))]
#[doc(hidden)]
#[macro_export]
macro_rules! __key_in_table {
    ($t:ty, $($init:tt)*) => {
        $crate::DroplessKey::new(|| {
            static __TELAR_PLACE: $crate::Place<$t> = $crate::Place::new();
            __TELAR_PLACE.reach(|| $($init)*)
        })
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __refuse_destructor {
    ($name:ident: $t:ty) => {
        const _: () = ::std::assert!(
            !::std::mem::needs_drop::<$t>(),
            ::std::concat!(
                "thread-local `",
                ::std::stringify!($name),
                "` has a destructor, which would keep a hot-reloaded or embedded app's library mapped after it is unloaded: hold its value in a `ManuallyDrop` and free it through `thread_exit`",
            ),
        );
    };
}

/// A thread-local [`dropless_thread_local!`](crate::dropless_thread_local) declares, reached as a [`LocalKey`](std::thread::LocalKey) is. A value without a destructor is there for as long as its thread runs, so reaching one never fails.
pub struct DroplessKey<T: 'static> {
    reach: fn() -> Reached<T>,
}

/// Where this thread's value is, for as long as the thread runs: a raw pointer, so it stays on the thread.
#[doc(hidden)]
pub struct Reached<T>(*const T);

impl<T: 'static> Reached<T> {
    #[doc(hidden)]
    #[inline]
    pub fn linked(key: &'static LocalKey<T>) -> Self {
        key.with(|value| Self(value))
    }

    /// # Safety
    ///
    /// `value` is this thread's own and stays where it is until nothing the thread runs can reach it.
    #[cfg(any(target_os = "android", all(test, unix)))]
    #[inline]
    pub(crate) unsafe fn at(value: *const T) -> Self {
        Self(value)
    }
}

impl<T: 'static> DroplessKey<T> {
    #[doc(hidden)]
    pub const fn new(reach: fn() -> Reached<T>) -> Self {
        assert!(
            !std::mem::needs_drop::<T>(),
            "a value with a destructor may be gone while its thread still runs"
        );
        Self { reach }
    }

    /// Runs `read` with this thread's value, made first if the thread had not reached it.
    #[inline]
    pub fn with<R>(&'static self, read: impl FnOnce(&T) -> R) -> R {
        let Reached(value) = (self.reach)();
        // SAFETY: a `Reached` is only ever this thread's own value, which stays where it is while the thread runs anything that reaches it.
        read(unsafe { &*value })
    }
}

impl<T: 'static> DroplessKey<Cell<T>> {
    /// A copy of what this thread's cell holds.
    #[inline]
    pub fn get(&'static self) -> T
    where
        T: Copy,
    {
        self.with(Cell::get)
    }

    /// Puts `value` in this thread's cell.
    #[inline]
    pub fn set(&'static self, value: T) {
        self.with(|cell| cell.set(value));
    }

    /// Puts `value` in this thread's cell and hands back what it held.
    #[inline]
    pub fn replace(&'static self, value: T) -> T {
        self.with(|cell| cell.replace(value))
    }

    /// Hands back what this thread's cell held, leaving the default.
    #[inline]
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(Cell::take)
    }
}

impl<T: 'static> DroplessKey<RefCell<T>> {
    /// Runs `read` with what this thread's cell holds, borrowed.
    ///
    /// # Panics
    ///
    /// When it is borrowed to be written.
    #[inline]
    pub fn with_borrow<R>(&'static self, read: impl FnOnce(&T) -> R) -> R {
        self.with(|cell| read(&cell.borrow()))
    }

    /// Runs `write` with what this thread's cell holds, borrowed to be written.
    ///
    /// # Panics
    ///
    /// When it is borrowed already.
    #[inline]
    pub fn with_borrow_mut<R>(&'static self, write: impl FnOnce(&mut T) -> R) -> R {
        self.with(|cell| write(&mut cell.borrow_mut()))
    }

    /// Puts `value` in this thread's cell.
    ///
    /// # Panics
    ///
    /// When it is borrowed already.
    #[inline]
    pub fn set(&'static self, value: T) {
        self.replace(value);
    }

    /// Puts `value` in this thread's cell and hands back what it held.
    ///
    /// # Panics
    ///
    /// When it is borrowed already.
    #[inline]
    pub fn replace(&'static self, value: T) -> T {
        self.with(|cell| cell.replace(value))
    }

    /// Hands back what this thread's cell held, leaving the default.
    ///
    /// # Panics
    ///
    /// When it is borrowed already.
    #[inline]
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(RefCell::take)
    }
}
#[cfg(test)]
#[path = "dropless.test.rs"]
mod tests;

//! Freeing what a thread holds, in a copy of the runtime its host may unload before the thread exits.
//!
//! On glibc a thread-local whose type has a destructor pins the library that registered it until its thread exits, so one reached by a hot-reloaded app keeps that whole build mapped, code and statics, for the rest of the session. A thread-local slot is therefore declared without one — a [`Released`], a `ManuallyDrop`, a raw pointer — and one holding heap data hands its release here instead.
//!
//! Two kinds of release, by when they may run. A cache of plain data, handed to [`on_thread_exit`], is freed as its thread exits, from the one destructor this module registers per thread, or when [`release_thread`] runs first. The app's own state, handed to [`on_release`] and [`on_release_last`], is freed only by [`release_thread`]: dropping it runs the app's destructors, and one that panics inside a thread-local destructor aborts the process, so a thread that simply exits leaves it, as a process that exits leaves its memory. A copy loaded as a guest registers no destructor at all, and its host calls [`release_guest`] before unloading it, which frees both.
//!
//! A static is never dropped, which in an ordinary copy is what the process wants, since it lives as long as the process does. A guest's statics are left behind when its library is unmapped, so a guest hands what one holds to [`on_unload`] as well.

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, RwLock};

static LEFT_TO_HOST: AtomicBool = AtomicBool::new(false);

static UNLOADS: Mutex<Vec<fn()>> = Mutex::new(Vec::new());

static QUIESCES: Mutex<Vec<fn()>> = Mutex::new(Vec::new());

#[derive(Default)]
struct Releases {
    first: Vec<fn()>,
    state: Vec<fn()>,
    at_exit: Vec<fn()>,
    last: Vec<fn()>,
}

impl Releases {
    /// The next to run: what the app's scopes still have to do, while everything they reach is there, then the app's state, so what its destructors reach for is still there, then the caches it may have filled again, then the stores everything else writes into.
    fn next(&mut self) -> Option<fn()> {
        self.first
            .pop()
            .or_else(|| self.state.pop())
            .or_else(|| self.at_exit.pop())
            .or_else(|| self.last.pop())
    }

    fn is_empty(&self) -> bool {
        self.first.is_empty()
            && self.state.is_empty()
            && self.at_exit.is_empty()
            && self.last.is_empty()
    }
}

crate::dropless_thread_local! {
    static RELEASES: ManuallyDrop<RefCell<Releases>> = const {
        ManuallyDrop::new(RefCell::new(Releases {
            first: Vec::new(),
            state: Vec::new(),
            at_exit: Vec::new(),
            last: Vec::new(),
        }))
    };
}

std::thread_local! {
    // The one destructor this module exists to register, which a copy told it is a guest never reaches: see `on_thread_exit`.
    static AT_EXIT: ReleaseAtExit = ReleaseAtExit::new();
}

struct ReleaseAtExit;

impl ReleaseAtExit {
    // Not `const`: where thread-locals are keys of the system, `thread_local!` runs a `const` initializer from a plain function, which lints take for one that could be `const`.
    fn new() -> Self {
        Self
    }
}

impl Drop for ReleaseAtExit {
    fn drop(&mut self) {
        while let Some(release) = RELEASES.with(|releases| releases.borrow_mut().at_exit.pop()) {
            release();
        }
    }
}

/// Runs `release` on this thread when it exits, or when [`release_thread`] does first: for a cache of plain data, which is safe to free from a thread-local destructor. Call it once per value it frees: when the slot it empties goes from empty to filled.
pub fn on_thread_exit(release: fn()) {
    RELEASES.with(|releases| releases.borrow_mut().at_exit.push(release));
    if !LEFT_TO_HOST.load(Ordering::Relaxed) {
        // Fails only once this thread's releases have run during its teardown: what is registered after that is leaked rather than panicking inside a destructor.
        let _ = AT_EXIT.try_with(|_| ());
    }
}

/// Runs `release` when [`release_thread`] does, and not as the thread exits: for the app's state, whose destructors are the app's code. Call it once per value it frees, as [`on_thread_exit`].
pub fn on_release(release: fn()) {
    RELEASES.with(|releases| releases.borrow_mut().state.push(release));
}

/// [`on_release`] for the scopes the app's code runs in, whose cleanups may use anything the thread or the copy holds: it runs before any other release, and before anything handed to [`on_unload`].
pub fn on_release_first(release: fn()) {
    RELEASES.with(|releases| releases.borrow_mut().first.push(release));
}

/// [`on_release`] for a store the others' destructors write into, the reactive runtime: it runs once every other release has, those they registered included.
pub fn on_release_last(release: fn()) {
    RELEASES.with(|releases| releases.borrow_mut().last.push(release));
}

/// Runs every release registered on this thread and forgets it, those registered while they run included.
pub fn release_thread() {
    while let Some(release) = RELEASES.with(|releases| releases.borrow_mut().next()) {
        release();
    }
    RELEASES.with(|releases| drop(std::mem::take(&mut *releases.borrow_mut())));
}

/// Runs `release` when the host unloads this copy, a hot-reloaded or embedded library, for what a static holds: a runtime whose threads run the library's code has to stop here, before that code is unmapped. Call it when the static goes from empty to filled. It runs once every scope is disposed, so nothing a component was waiting for is still under way. An ordinary copy keeps its statics for as long as the process runs, so there it registers nothing.
pub fn on_unload(release: fn()) {
    if LEFT_TO_HOST.load(Ordering::Relaxed) {
        unloads().push(release);
    }
}

fn unloads() -> std::sync::MutexGuard<'static, Vec<fn()>> {
    UNLOADS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a host calls on the thread it drove a guest from, right before it unloads it: runs what [`on_release_first`] was handed on it, then what [`on_unload`] was, then the rest of what this thread registered, until none has anything left, since freeing one can fill the others again.
pub fn release_guest() {
    loop {
        while let Some(release) = RELEASES.with(|releases| releases.borrow_mut().first.pop()) {
            release();
        }
        let unload = unloads().pop();
        match unload {
            Some(release) => release(),
            None if RELEASES.with(|releases| releases.borrow().is_empty()) => break,
            None => release_thread(),
        }
    }
    drop(std::mem::take(&mut *unloads()));
}

/// Runs `join` when the host quiesces this copy right before unmapping it, even after a panic left the rest of the copy half torn down, so `join` may touch only poison-tolerant state and the host's waker; register a pool once here, and with [`on_unload`] too when its threads must also be joined before [`release_guest`] frees what their jobs reach. An ordinary copy is never unmapped, so there it registers nothing.
pub fn on_quiesce(join: fn()) {
    if LEFT_TO_HOST.load(Ordering::Relaxed) {
        quiesces().push(join);
    }
}

fn quiesces() -> std::sync::MutexGuard<'static, Vec<fn()>> {
    QUIESCES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a host calls last on a guest, right before it unmaps it, whether or not the guest panicked: runs every join handed to [`on_quiesce`], so no thread is left running the library's code, and frees their list, which as a static of the library would otherwise be left behind.
pub fn quiesce() {
    let joins = std::mem::take(&mut *quiesces());
    for join in joins {
        join();
    }
}

/// Marks this copy of the runtime as a guest its host will unload: no thread-exit destructor is registered from now on, so what [`on_thread_exit`] is handed waits for [`release_guest`] instead, and what [`on_unload`] is handed is kept for it.
pub fn leave_to_host() {
    LEFT_TO_HOST.store(true, Ordering::Relaxed);
}

/// The slot `dropless_thread_local!` declares for `static NAME: released T = init;`: a `RefCell<T>` that registers its own release with [`on_release`] the first time it is reached, so what it holds is freed when its thread is released, as a host releases a guest's before unloading it.
///
/// Released into a fresh `init` rather than left empty, so a destructor its release runs that reaches the slot again finds a value to use rather than a freed one; reaching it registers that value's release in turn.
pub struct Released<T> {
    value: ManuallyDrop<RefCell<T>>,
    fresh: fn() -> T,
    release_slot: fn(),
    registered: Cell<bool>,
}

impl<T> Released<T> {
    #[doc(hidden)]
    pub const fn new(value: T, fresh: fn() -> T, release_slot: fn()) -> Self {
        Self {
            value: ManuallyDrop::new(RefCell::new(value)),
            fresh,
            release_slot,
            registered: Cell::new(false),
        }
    }

    /// Swaps what the slot holds for a fresh value and drops it, outside the borrow so its destructor may reach the slot. A slot borrowed while it is released keeps its value: a borrow cannot be outlived.
    #[doc(hidden)]
    pub fn release(&self) {
        self.registered.set(false);
        let Ok(mut value) = self.value.try_borrow_mut() else {
            return;
        };
        let held = std::mem::replace(&mut *value, (self.fresh)());
        drop(value);
        drop(held);
    }
}

impl<T> Deref for Released<T> {
    type Target = RefCell<T>;

    fn deref(&self) -> &RefCell<T> {
        if !self.registered.replace(true) {
            on_release(self.release_slot);
        }
        &self.value
    }
}

/// The static `released_static!` declares for `static NAME: T = init;`: built on first use, as a `LazyLock` is, and handed out by clone, so a copy loaded as a guest can free what it holds when its host unloads it, through [`on_unload`]. An ordinary copy keeps it for as long as the process runs.
pub struct ReleasedStatic<T> {
    value: Mutex<Option<T>>,
    init: fn() -> T,
    release_slot: fn(),
}

impl<T: Clone> ReleasedStatic<T> {
    #[doc(hidden)]
    pub const fn new(init: fn() -> T, release_slot: fn()) -> Self {
        Self {
            value: Mutex::new(None),
            init,
            release_slot,
        }
    }

    /// What the static holds, built the first time it is asked for, or the first time since its host released it.
    pub fn get(&self) -> T {
        let mut value = self.value.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(held) = value.as_ref() {
            return held.clone();
        }
        let built = (self.init)();
        *value = Some(built.clone());
        drop(value);
        on_unload(self.release_slot);
        built
    }

    /// Empties the static and drops what it held, outside the lock so its destructor may reach the static again.
    #[doc(hidden)]
    pub fn release(&self) {
        let held = self
            .value
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(held);
    }
}

/// Declares statics a hot-reloaded or embedded app's host frees when it unloads the app, each a [`ReleasedStatic`] read with `get`: for a cache the process would otherwise keep in a `LazyLock`, which nothing frees, so every build a host unloads leaves what its copy built behind.
///
/// ```
/// use std::sync::Arc;
///
/// telar_reactive_local::released_static! {
///     static GREETING: Arc<str> = Arc::from("hello");
/// }
/// assert_eq!(&*GREETING.get(), "hello");
/// ```
#[macro_export]
macro_rules! released_static {
    () => {};
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = $init:expr $(; $($rest:tt)*)?) => {
        $(#[$attr])* $vis static $name: $crate::thread_exit::ReleasedStatic<$t> =
            $crate::thread_exit::ReleasedStatic::new(|| $init, || $name.release());
        $($crate::released_static!($($rest)*);)?
    };
}

/// The static `released_slot!` declares for `static NAME: T;`: empty until something installs a value, handed out by clone, and emptied when a host unloads a copy loaded as a guest, through [`on_unload`]. An ordinary copy keeps it for as long as the process runs.
///
/// How a second install is treated is the caller's to say: [`set_first`](Self::set_first) keeps what is installed, [`replace`](Self::replace) swaps it. Every access tolerates a poisoned lock, since a panic in a clone must not take the slot with it.
pub struct ReleasedSlot<T> {
    value: RwLock<Option<T>>,
    release_slot: fn(),
}

impl<T: Clone> ReleasedSlot<T> {
    #[doc(hidden)]
    pub const fn new(release_slot: fn()) -> Self {
        Self {
            value: RwLock::new(None),
            release_slot,
        }
    }

    /// A clone of what is installed, or `None` while nothing is.
    pub fn get(&self) -> Option<T> {
        self.value
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Installs `value` unless something is installed already, and reports whether it did.
    pub fn set_first(&self, value: T) -> bool {
        let mut slot = self.value.write().unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            return false;
        }
        *slot = Some(value);
        drop(slot);
        on_unload(self.release_slot);
        true
    }

    /// Installs `value`, dropping what was installed outside the lock so its destructor may reach the slot again.
    pub fn replace(&self, value: T) {
        let previous = self
            .value
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(value);
        if previous.is_none() {
            on_unload(self.release_slot);
        }
        drop(previous);
    }

    /// A clone of what is installed, installing what `init` builds first when nothing is. `init` runs under the lock, so it must not reach the slot.
    pub fn get_or_insert_with(&self, init: impl FnOnce() -> T) -> T {
        if let Some(held) = self.get() {
            return held;
        }
        let mut slot = self.value.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(held) = slot.as_ref() {
            return held.clone();
        }
        let built = init();
        *slot = Some(built.clone());
        drop(slot);
        on_unload(self.release_slot);
        built
    }

    /// Empties the slot and drops what it held, outside the lock so its destructor may reach the slot again.
    #[doc(hidden)]
    pub fn release(&self) {
        let held = self
            .value
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(held);
    }
}

/// Declares statics a host fills and frees when it unloads the copy, each a [`ReleasedSlot`]: for a backend or a setting the process installs once at startup, which a bare `RwLock<Option<_>>` would leave behind in every build a host unloads.
///
/// ```
/// telar_reactive_local::released_slot! {
///     static NAME: std::sync::Arc<str>;
/// }
/// assert!(NAME.set_first("first".into()));
/// assert!(!NAME.set_first("second".into()));
/// assert_eq!(&*NAME.get().unwrap(), "first");
/// ```
#[macro_export]
macro_rules! released_slot {
    () => {};
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty $(; $($rest:tt)*)?) => {
        $(#[$attr])* $vis static $name: $crate::thread_exit::ReleasedSlot<$t> =
            $crate::thread_exit::ReleasedSlot::new(|| $name.release());
        $($crate::released_slot!($($rest)*);)?
    };
}

#[cfg(test)]
#[path = "thread_exit.test.rs"]
mod tests;

//! A thread's values in one table behind one key of the system, for the targets where the standard library spends a key on each thread-local it declares and a process has only some 128 of them.
//!
//! Each static takes a [`Place`] the first time any thread reaches it, the same in every thread's table. A value is made the first time its thread reaches it, and its memory goes with the thread, after the other keys' destructors: they may still reach it, as they may a thread-local the linker lays out.

use std::alloc::{GlobalAlloc, Layout, System, handle_alloc_error};
use std::ffi::c_void;
use std::marker::PhantomData;
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::dropless::Reached;

static PLACES: AtomicUsize = AtomicUsize::new(0);

static KEY: OnceLock<libc::pthread_key_t> = OnceLock::new();

/// Where every thread's table keeps its value of one static.
#[doc(hidden)]
pub struct Place<T> {
    index: OnceLock<usize>,
    value: PhantomData<fn() -> T>,
}

impl<T: 'static> Place<T> {
    #[doc(hidden)]
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            index: OnceLock::new(),
            value: PhantomData,
        }
    }

    /// This thread's value, made by `init` the first time it is asked for.
    #[doc(hidden)]
    #[inline]
    pub fn reach(&'static self, init: impl FnOnce() -> T) -> Reached<T> {
        let index = *self
            .index
            .get_or_init(|| PLACES.fetch_add(1, Ordering::Relaxed));
        let table = this_thread();
        // SAFETY: a table that is not null is this thread's, and only this thread reaches it.
        let held = unsafe {
            if !table.is_null() && index < (*table).places {
                *(*table).held.add(index)
            } else {
                ptr::null_mut()
            }
        };
        let held = if held.is_null() {
            fill(index, init())
        } else {
            held.cast()
        };
        // SAFETY: only this static has this index, so what is held there is a `Held<T>`, freed once the other keys' destructors have run.
        unsafe { Reached::at(&raw const (*held).value) }
    }
}

/// A value and the layout it was allocated with, which frees it once its type is forgotten.
#[repr(C)]
struct Held<T> {
    layout: Layout,
    value: T,
}

struct Table {
    held: *mut *mut Layout,
    places: usize,
    exits: usize,
}

/// How many times a system runs a key's destructor for a thread that keeps setting it, the least POSIX allows and what the C libraries do.
const EXIT_ROUNDS: usize = 4;

#[inline]
fn this_thread() -> *mut Table {
    // SAFETY: the key is made before it is read, and only `keep` sets it, to a table or to null.
    unsafe { libc::pthread_getspecific(*KEY.get_or_init(new_key)).cast() }
}

#[cold]
fn new_key() -> libc::pthread_key_t {
    let mut key = 0;
    // SAFETY: `key` is written before this returns, and `exiting` takes what `keep` sets.
    let refused = unsafe { libc::pthread_key_create(&raw mut key, Some(exiting)) };
    if refused != 0 {
        abort_for_want_of("a key left for thread-locals");
    }
    key
}

fn keep(table: *mut Table) {
    // SAFETY: the key is made before it is set, and `table` is this thread's.
    let refused =
        unsafe { libc::pthread_setspecific(*KEY.get_or_init(new_key), table.cast_const().cast()) };
    if refused != 0 {
        abort_for_want_of("memory for the thread's locals");
    }
}

/// Aborts rather than panics: a panic hook reaches thread-locals, which would wait for ever on the key being made.
#[cold]
fn abort_for_want_of(missing: &str) -> ! {
    eprintln!("fatal: the process has no {missing}");
    std::process::abort();
}

/// Puts `value` in this thread's table at `index`, in place of one its own initializer put there by reaching the static again.
#[cold]
fn fill<T>(index: usize, value: T) -> *mut Held<T> {
    let table = table_reaching(index);
    let layout = Layout::new::<Held<T>>();
    let filled = allocated(layout).cast::<Held<T>>();
    // SAFETY: `filled` was just allocated for a `Held<T>`, and the table is this thread's and reaches `index`. Nothing refers to a value the initializer left there: whatever reached it has returned.
    unsafe {
        filled.write(Held { layout, value });
        let place = (*table).held.add(index);
        free_held(place.replace(filled.cast()));
    }
    filled
}

/// This thread's table, made or lengthened to have a place at `index`.
fn table_reaching(index: usize) -> *mut Table {
    let mut table = this_thread();
    if table.is_null() {
        table = allocated(Layout::new::<Table>()).cast();
        // SAFETY: just allocated for a `Table`.
        unsafe {
            table.write(Table {
                held: ptr::null_mut(),
                places: 0,
                exits: 0,
            });
        }
        keep(table);
    }
    // SAFETY: the table is this thread's, and `held` is null or was allocated for `places`.
    unsafe {
        let (old, len) = ((*table).held, (*table).places);
        if index >= len {
            let places = (index + 1).next_power_of_two().max(32);
            let held = allocated(places_layout(places)).cast::<*mut Layout>();
            if !old.is_null() {
                ptr::copy_nonoverlapping(old, held, len);
                System.dealloc(old.cast(), places_layout(len));
            }
            (*table).held = held;
            (*table).places = places;
        }
    }
    table
}

fn places_layout(places: usize) -> Layout {
    Layout::array::<*mut Layout>(places).expect("a table of thread-locals fits in memory")
}

/// Zeroed memory from the system's own allocator, since the app's may itself reach a thread-local.
fn allocated(layout: Layout) -> *mut u8 {
    // SAFETY: neither a table, its places nor a `Held` has size zero.
    let memory = unsafe { System.alloc_zeroed(layout) };
    if memory.is_null() {
        handle_alloc_error(layout);
    }
    memory
}

/// # Safety
///
/// `held` is null or what `fill` put in a table, and nothing refers to it.
unsafe fn free_held(held: *mut Layout) {
    if !held.is_null() {
        // SAFETY: a `Held` starts with the layout it was allocated with.
        unsafe { System.dealloc(held.cast(), held.read()) };
    }
}

/// Keeps the table until the last round, so the destructors of every other key find their values, then frees it.
unsafe extern "C" fn exiting(table: *mut c_void) {
    let table = table.cast::<Table>();
    // SAFETY: the system hands back what `keep` set for this thread, having set it to null.
    unsafe {
        (*table).exits += 1;
        if (*table).exits < EXIT_ROUNDS {
            keep(table);
            return;
        }
        let Table { held, places, .. } = table.read();
        System.dealloc(table.cast(), Layout::new::<Table>());
        for index in 0..places {
            free_held(*held.add(index));
        }
        System.dealloc(held.cast(), places_layout(places));
    }
}

#[cfg(test)]
#[path = "thread_table.test.rs"]
mod tests;

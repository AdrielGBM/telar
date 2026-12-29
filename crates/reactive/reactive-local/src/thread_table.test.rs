use std::cell::{Cell, RefCell};
use std::sync::{Barrier, Mutex};
use std::thread;

use super::*;
use crate::DroplessKey;

/// Declares what `dropless_thread_local!` does for a target that keeps its thread-locals in the table, whichever this one is.
macro_rules! in_table {
    ($($vis:vis static $name:ident: $t:ty = ($($init:tt)*);)*) => {
        $($vis const $name: DroplessKey<$t> = crate::__key_in_table!($t, $($init)*);)*
    };
}

/// 256 statics, more than Android has keys for, in a module of its own for each name in the first list.
macro_rules! many {
    ($($module:ident)*; $names:tt) => {
        $(many!(@module $module $names);)*
        fn reach_many() -> u32 {
            0 $(+ $module::reach())*
        }
    };
    (@module $module:ident ($($name:ident)*)) => {
        mod $module {
            use super::*;
            in_table! { $(static $name: Cell<u32> = (const { Cell::new(1) });)* }
            pub fn reach() -> u32 {
                0 $(+ $name.replace(0))*
            }
        }
    };
}

many! {
    a b c d e f g h i j k l m n o p;
    (A B C D E F G H I J K L M N O P)
}

/// The number the system gives the next key, which grows by one with each key taken and not given back.
fn next_key() -> i64 {
    let mut key = 0;
    unsafe {
        assert_eq!(libc::pthread_key_create(&raw mut key, None), 0);
        assert_eq!(libc::pthread_key_delete(key), 0);
    }
    key as i64
}

#[test]
fn any_number_of_statics_shares_one_key() {
    let before = next_key();
    assert_eq!(reach_many(), 256);
    let taken = next_key() - before;
    // Other tests of this process may take a few of their own meanwhile.
    assert!(taken < 16, "256 statics took {taken} keys");
}

#[test]
fn each_thread_has_a_value_of_its_own_in_each_static() {
    in_table! {
        static FIRST: Cell<usize> = (const { Cell::new(10) });
        static SECOND: Cell<usize> = (Cell::new(20));
    }
    let together = Barrier::new(8);
    thread::scope(|scope| {
        for turn in 0..8 {
            let together = &together;
            scope.spawn(move || {
                together.wait();
                assert_eq!((FIRST.get(), SECOND.get()), (10, 20));
                FIRST.set(turn);
                SECOND.set(100 + turn);
                together.wait();
                assert_eq!((FIRST.get(), SECOND.get()), (turn, 100 + turn));
            });
        }
    });
}

#[test]
fn an_initializer_may_reach_other_statics_for_the_first_time() {
    in_table! {
        static OUTER: Cell<u32> = (Cell::new(MIDDLE.get() + 1));
        static MIDDLE: Cell<u32> = (Cell::new(reach_many() + INNER.get()));
        static INNER: Cell<u32> = (Cell::new(1));
    }
    thread::spawn(|| assert_eq!((OUTER.get(), MIDDLE.get(), INNER.get()), (258, 257, 1)))
        .join()
        .unwrap();
}

#[test]
fn a_static_its_own_initializer_reached_holds_what_the_outer_one_made() {
    in_table! {
        static DEPTH: Cell<u32> = (const { Cell::new(0) });
        static NESTED: Cell<u32> = ({
            let depth = DEPTH.get();
            DEPTH.set(depth + 1);
            if depth < 2 {
                assert_eq!(NESTED.get(), depth + 1);
            }
            Cell::new(depth)
        });
    }
    thread::spawn(|| assert_eq!(NESTED.get(), 0))
        .join()
        .unwrap();
}

#[test]
fn an_initializer_that_unwinds_is_run_again() {
    in_table! {
        static TRIED: Cell<bool> = (const { Cell::new(false) });
        static FRAGILE: Cell<u32> = ({
            assert!(TRIED.replace(true), "the first try");
            Cell::new(3)
        });
    }
    thread::spawn(|| {
        assert!(std::panic::catch_unwind(|| FRAGILE.get()).is_err());
        assert_eq!(FRAGILE.get(), 3);
    })
    .join()
    .unwrap();
}

/// The system runs keys' destructors in rounds, in an order of its own, so one may come after the table's has already been called.
#[test]
fn a_destructor_finds_the_thread_s_values_and_may_make_new_ones() {
    static SEEN: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
    static LATE: OnceLock<libc::pthread_key_t> = OnceLock::new();
    in_table! {
        static HELD: Cell<u32> = (const { Cell::new(0) });
        static UNTOUCHED: Cell<u32> = (Cell::new(5));
    }
    unsafe extern "C" fn late(rounds_left: *mut c_void) {
        SEEN.lock().unwrap().push((HELD.get(), UNTOUCHED.get()));
        HELD.set(HELD.get() + 1);
        let next = ptr::without_provenance::<c_void>(rounds_left.addr() - 1);
        unsafe { libc::pthread_setspecific(LATE.get().copied().unwrap(), next) };
    }
    let key = *LATE.get_or_init(|| {
        let mut key = 0;
        assert_eq!(
            unsafe { libc::pthread_key_create(&raw mut key, Some(late)) },
            0
        );
        key
    });
    thread::spawn(move || {
        HELD.set(7);
        unsafe { libc::pthread_setspecific(key, ptr::without_provenance(3)) };
    })
    .join()
    .unwrap();
    assert_eq!(*SEEN.lock().unwrap(), [(7, 5), (8, 5), (9, 5)]);
}

#[test]
fn a_value_is_aligned_as_its_type_asks() {
    #[repr(align(256))]
    struct Wide(u8);
    in_table! {
        static WIDE: Wide = (const { Wide(9) });
        static EMPTY: () = (());
    }
    WIDE.with(|wide| {
        assert!(ptr::from_ref(wide).is_aligned());
        assert_eq!(wide.0, 9);
    });
    EMPTY.with(|()| ());
}

#[test]
fn a_value_stays_where_it_is_as_other_statics_are_reached() {
    in_table! { static KEPT: RefCell<[u32; 4]> = (const { RefCell::new([1; 4]) }); }
    thread::spawn(|| {
        KEPT.with(|kept| {
            let mut borrowed = kept.borrow_mut();
            assert_eq!(reach_many(), 256);
            borrowed[3] = 2;
        });
        assert_eq!(KEPT.with_borrow(|kept| *kept), [1, 1, 1, 2]);
    })
    .join()
    .unwrap();
}

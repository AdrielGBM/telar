use super::*;

/// What a reentrant borrow used to say was `already borrowed: BorrowMutError`, over a backtrace of the runtime's own frames: the call that collided is in there somewhere, the call it collided *with* never is — and that second one is the whole of the diagnosis, because it is the operation still on the stack that came back round.
#[test]
fn a_reentrant_runtime_borrow_names_both_call_sites() {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        RUNTIME.with(|rt| {
            let _held = rt.borrow_mut();
            let _collides = rt.borrow_mut();
        });
    }));

    let payload = outcome.expect_err("the second borrow cannot succeed");
    let message = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("`RUNTIME` is already borrowed"),
        "{message}"
    );
    assert_eq!(
        message.matches(file!()).count(),
        2,
        "both sites are named, and both are in this file:\n{message}"
    );
}

struct DropFlag(std::rc::Rc<Cell<bool>>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

/// What a hot-reloaded build's host does before it unloads it: every signal, effect, owner and kept value the thread made goes, with what each held, and the thread can carry on in a fresh runtime.
#[test]
fn releasing_a_thread_frees_its_runtime_and_a_later_use_starts_a_fresh_one() {
    std::thread::spawn(|| {
        let dropped = std::rc::Rc::new(Cell::new(false));
        let flag = DropFlag(dropped.clone());
        let source = crate::signal(0);
        let scope = crate::root_scope();
        crate::effect(move || {
            let _held = &flag;
            source.get();
        });
        crate::OwnerCell::new(0);
        drop(scope);
        assert!(live_signal_count() > 0 && live_effect_count() > 0 && live_owner_count() > 0);
        assert!(live_cell_count() > 0);

        crate::thread_exit::release_thread();
        assert!(dropped.get(), "what the effect held is dropped");
        assert_eq!(
            (live_signal_count(), live_effect_count(), live_owner_count()),
            (0, 0, 0)
        );
        assert_eq!(live_cell_count(), 0);

        let fresh = crate::signal(1);
        assert_eq!(fresh.get(), 1);
        crate::thread_exit::release_thread();
        assert_eq!(
            live_signal_count(),
            0,
            "the fresh runtime is released in turn"
        );
    })
    .join()
    .unwrap();
}

/// The app's setup runs under no surface, so nothing closes the scope it runs in before the thread is let go of.
#[test]
fn releasing_a_thread_runs_the_cleanups_of_what_no_surface_owns_while_what_they_use_is_there() {
    crate::dropless_thread_local! {
        static STORE: released Vec<u32> = const { Vec::new() };
    }
    std::thread::spawn(|| {
        let written = std::rc::Rc::new(Cell::new(None));
        STORE.with(|store| store.borrow_mut().push(1));
        let kept = crate::signal(2);
        let read = written.clone();
        crate::on_cleanup(move || {
            let stored = STORE.with(|store| store.borrow().clone());
            read.set(Some((kept.peek(), stored)));
        });

        crate::thread_exit::release_thread();
        assert_eq!(written.take(), Some((2, vec![1])));
    })
    .join()
    .unwrap();
}

#[test]
fn an_effect_may_dispose_its_own_owner_and_keep_using_what_it_captured() {
    reset_runtime();
    let trigger = crate::signal(0);
    let scope = crate::owner_scope();
    let id = scope.id();
    let captured: Vec<i32> = (1..=3).collect();
    let sum = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = std::rc::Rc::clone(&sum);
    crate::effect(move || {
        if trigger.get() == 1 {
            crate::dispose_owner(id);
            seen.set(captured.iter().sum());
        }
    });
    drop(scope);
    trigger.set(1);
    assert_eq!(sum.get(), 6);
    reset_runtime();
}

#[test]
fn resetting_the_runtime_inside_an_effect_is_refused() {
    reset_runtime();
    let trigger = crate::signal(0);
    let refused = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = std::rc::Rc::clone(&refused);
    crate::effect(move || {
        if trigger.get() == 1 {
            let outcome = std::panic::catch_unwind(reset_runtime);
            seen.set(outcome.is_err());
        }
    });
    trigger.set(1);
    assert!(refused.get());
    reset_runtime();
}

struct ResetsOnDrop;

impl Drop for ResetsOnDrop {
    fn drop(&mut self) {
        reset_runtime();
    }
}

/// The trigger Miri caught: the handle's drop used to drop the callback, and with it this reset, under the runtime borrow, which freed the runtime that borrow pointed into.
#[test]
fn a_flush_callback_that_resets_the_runtime_as_it_drops_resets_it_after_the_borrow() {
    let before = crate::signal(1);
    let resets = ResetsOnDrop;
    let handle = set_flush_notify(move || {
        let _held = &resets;
    });
    drop(handle);
    assert!(
        !before.is_alive(),
        "the reset ran and freed the old runtime"
    );
    assert_eq!(crate::signal(2).get(), 2);
    reset_runtime();
}

#[test]
fn resetting_the_runtime_while_it_is_borrowed_is_refused() {
    let kept = crate::signal(1);
    let outcome = RUNTIME.with(|rt| {
        let _held = rt.borrow_mut();
        std::panic::catch_unwind(reset_runtime)
    });
    let payload = outcome.expect_err("a reset under a live borrow cannot go ahead");
    let message = payload.downcast_ref::<&str>().copied().unwrap_or_default();
    assert!(
        message.contains("while the runtime is borrowed"),
        "{message}"
    );
    assert_eq!(kept.get(), 1, "the runtime it refused to free is intact");
    reset_runtime();
}

#[cfg(debug_assertions)]
#[test]
fn a_flush_that_does_not_end_names_what_keeps_waking_what_by_where_each_was_made() {
    let there = crate::signal(0u32);
    let there_at = line!() - 1;
    let doubled = crate::memo(move || there.get() * 2);
    let doubled_at = line!() - 1;
    let back = crate::signal(0u32);
    let unrelated = crate::signal(0u32);
    crate::effect(move || back.set(doubled.get() + unrelated.get() + 1));
    let forth_at = line!() - 1;

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::effect(move || there.set(back.get() % 1_000));
    }));

    let payload = outcome.expect_err("each effect writes what wakes the other");
    let message = payload.downcast_ref::<String>().expect("a formatted panic");
    let made = |kind: &str, line: u32| format!("the {kind} made at {}:{line}:", file!());
    for (woken, waker) in [
        (made("memo", doubled_at), made("signal", there_at)),
        (made("effect", forth_at), made("memo", doubled_at)),
    ] {
        assert!(
            message.lines().any(|line| {
                let (before, after) = line.split_once(" was woken by ").unwrap_or_default();
                before.trim_start().starts_with(&woken) && after.starts_with(&waker)
            }),
            "{woken} woken by {waker}:\n{message}"
        );
    }
    assert!(
        !message.contains(&made("signal", forth_at - 1)),
        "a source that did not move woke nothing:\n{message}"
    );
}

struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

#[test]
fn what_a_reset_drops_may_write_what_goes_with_it() {
    let (count, kept) = (crate::signal(0), crate::OwnerCell::new(0));
    let dropped = std::rc::Rc::new(Cell::new(0));
    let writing = || {
        let dropped = std::rc::Rc::clone(&dropped);
        OnDrop(move || {
            count.set(1);
            kept.update(|kept| *kept += 1);
            dropped.set(dropped.get() + 1);
        })
    };
    for _ in 0..2 {
        crate::signal(writing());
        crate::OwnerCell::new(writing());
        let held = writing();
        crate::on_cleanup(move || drop(held));
    }
    reset_runtime();
    assert_eq!(dropped.get(), 6);
}

#[test]
fn a_reset_drops_everything_whatever_panics_and_leaves_a_runtime_that_works() {
    let dropped = std::rc::Rc::new(Cell::new(0));
    let bad = || {
        let dropped = std::rc::Rc::clone(&dropped);
        OnDrop(move || {
            dropped.set(dropped.get() + 1);
            panic!("dropped badly");
        })
    };
    let source = crate::signal(0);
    for _ in 0..2 {
        crate::signal(bad());
        crate::OwnerCell::new(bad());
        let cleanup = bad();
        crate::on_cleanup(move || drop(cleanup));
        let kept = bad();
        crate::effect(move || {
            let _ = &kept;
        });
        let following = bad();
        crate::effect(move || {
            let _ = &following;
            source.get();
        });
        let notified = bad();
        std::mem::forget(set_flush_notify(move || {
            let _ = &notified;
        }));
    }
    crate::provide_context(bad());
    crate::provide_context((bad(), ()));

    let reset = std::panic::catch_unwind(std::panic::AssertUnwindSafe(reset_runtime));
    assert!(reset.is_err(), "the first panic comes out");
    assert_eq!(dropped.get(), 14);
    assert_eq!(
        (live_signal_count(), live_effect_count(), live_owner_count()),
        (0, 0, 0)
    );

    let seen = std::rc::Rc::new(Cell::new(0));
    let sink = std::rc::Rc::clone(&seen);
    let count = crate::signal(1);
    crate::effect(move || sink.set(count.get()));
    count.set(2);
    assert_eq!(seen.get(), 2);
}

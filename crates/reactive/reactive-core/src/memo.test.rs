use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use super::*;
use crate::{RwSignal, batch, effect, owner_scope, signal, untrack};

fn panic_message(payload: &Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

/// A value whose `Clone` writes the memo's own source, which flushes and recomputes the memo while `get` still lends it the value.
struct WritesOnClone {
    seen: i32,
    source: RwSignal<i32>,
}

impl PartialEq for WritesOnClone {
    fn eq(&self, other: &Self) -> bool {
        self.seen == other.seen
    }
}

impl Clone for WritesOnClone {
    fn clone(&self) -> Self {
        self.source.set(self.seen + 1);
        WritesOnClone {
            seen: self.seen,
            source: self.source,
        }
    }
}

#[test]
fn a_write_inside_with_recomputes_the_memo_after_the_closure_returns() {
    let scope = owner_scope();
    let source = signal(1i32);
    let doubled = memo(move || source.get() * 2);

    let lent = doubled.with(|value| {
        source.set(5);
        *value
    });
    assert_eq!(lent, 2, "the closure kept the value it was lent");
    assert_eq!(doubled.get(), 10);
    drop(scope);
}

#[test]
fn a_recompute_inside_a_read_panics_naming_the_memo_and_recomputes_afterwards() {
    let scope = owner_scope();
    let source = signal(0i32);
    let derived = memo(move || WritesOnClone {
        seen: source.get(),
        source,
    });
    let observed = Rc::new(Cell::new(-1));
    let into = Rc::clone(&observed);
    effect(move || into.set(derived.with(|value| value.seen)));
    assert_eq!(observed.get(), 0);

    let read_line = line!() + 1;
    let collided = catch_unwind(AssertUnwindSafe(|| derived.get().seen)).unwrap_err();
    let message = panic_message(&collided);
    assert!(
        message.contains("memo of type telar_reactive_core::memo::tests::WritesOnClone recomputed inside one of its own reads"),
        "{message}"
    );
    assert!(
        message.contains(&format!("read at: {}:{read_line}:", file!())),
        "the read it collided with is the caller's: {message}"
    );

    let unrelated = signal(0u8);
    effect(move || {
        unrelated.get();
    });
    unrelated.set(1);
    assert_eq!(
        observed.get(),
        1,
        "the next flush ran the recompute the collision missed, and its subscriber heard"
    );
    assert_eq!(derived.with(|value| value.seen), 1);
    drop(scope);
}

#[test]
fn a_memo_whose_recompute_was_missed_catches_up_on_its_next_read() {
    let scope = owner_scope();
    let source = signal(0i32);
    let derived = memo(move || WritesOnClone {
        seen: source.get(),
        source,
    });

    catch_unwind(AssertUnwindSafe(|| derived.get().seen)).unwrap_err();
    assert_eq!(
        derived.with(|value| value.seen),
        1,
        "the read recomputed what the collision left stale"
    );
    drop(scope);
}

fn logged<T: Clone + 'static>(log: &Rc<RefCell<Vec<T>>>, value: T) -> T {
    log.borrow_mut().push(value.clone());
    value
}

#[test]
fn a_diamond_reading_the_source_first_sees_the_memo_it_also_reads_settle() {
    let scope = owner_scope();
    let source = signal(1i32);
    let tens = memo(move || source.get() * 10);
    let computed = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&computed);
    let sum = memo(move || logged(&log, source.get() + tens.get()));

    source.set(2);
    assert_eq!(sum.get(), 22);
    assert_eq!(*computed.borrow(), [11, 22], "no run saw the stale memo");
    drop(scope);
}

#[test]
fn a_diamond_reading_the_memo_first_sees_it_settle() {
    let scope = owner_scope();
    let source = signal(1i32);
    let tens = memo(move || source.get() * 10);
    let computed = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&computed);
    let sum = memo(move || logged(&log, tens.get() + source.get()));

    source.set(2);
    assert_eq!(sum.get(), 22);
    assert_eq!(*computed.borrow(), [11, 22], "no run saw the stale memo");
    drop(scope);
}

#[test]
fn an_effect_below_a_diamond_observes_only_settled_values() {
    let scope = owner_scope();
    let source = signal(1i32);
    let tens = memo(move || source.get() * 10);
    let sum = memo(move || source.get() + tens.get());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    effect(move || {
        log.borrow_mut().push((source.get(), tens.get(), sum.get()));
    });

    source.set(2);
    source.set(3);
    assert_eq!(*seen.borrow(), [(1, 10, 11), (2, 20, 22), (3, 30, 33)]);
    drop(scope);
}

#[test]
fn an_effect_that_stops_reading_a_memo_stops_hearing_it() {
    let scope = owner_scope();
    let gate = signal(true);
    let source = signal(0i32);
    let doubled = memo(move || source.get() * 2);
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    effect(move || {
        counted.set(counted.get() + 1);
        if gate.get() {
            doubled.get();
        }
    });

    gate.set(false);
    assert_eq!(runs.get(), 2);
    for n in 1..=5 {
        source.set(n);
    }
    assert_eq!(runs.get(), 2, "the memo no longer read wakes nothing");

    gate.set(true);
    source.set(10);
    assert_eq!(runs.get(), 4, "read again, it is heard again");
    drop(scope);
}

#[test]
fn a_memo_at_the_end_of_a_chain_and_beside_its_root_computes_once_per_change() {
    let scope = owner_scope();
    let source = signal(1i32);
    let side = signal(0i32);
    let first = memo(move || source.get() + 1);
    let second = memo(move || first.get() * 2);
    let third = memo(move || second.get() + side.get());
    let computed = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&computed);
    let last = memo(move || logged(&log, source.get() * 100 + third.get()));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let observed = Rc::clone(&seen);
    effect(move || observed.borrow_mut().push(last.get()));

    source.set(2);
    side.set(5);
    batch(|| {
        source.set(3);
        side.set(7);
    });

    let settled = [104, 206, 211, 315];
    assert_eq!(*computed.borrow(), settled);
    assert_eq!(*seen.borrow(), settled);
    drop(scope);
}

#[test]
fn a_memo_that_starts_reading_a_deeper_one_lifts_its_readers_above_it() {
    let scope = owner_scope();
    let deep = signal(false);
    let source = signal(1i32);
    let first = memo(move || source.get());
    let second = memo(move || first.get());
    let third = memo(move || second.get());
    let picked = memo(move || {
        if deep.get() {
            third.get()
        } else {
            source.get()
        }
    });
    let computed = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&computed);
    let sum = memo(move || logged(&log, source.get() + picked.get()));

    deep.set(true);
    source.set(2);
    assert_eq!(sum.get(), 4);
    assert_eq!(
        *computed.borrow(),
        [2, 4],
        "the reader ran after the chain it now sits on"
    );
    drop(scope);
}

#[test]
fn a_reader_still_pending_when_its_memo_deepens_waits_for_the_new_depth() {
    let scope = owner_scope();
    let deep = signal(false);
    let source = signal(1i32);
    let first = memo(move || source.get());
    let second = memo(move || first.get());
    let third = memo(move || second.get());
    let picked = memo(move || {
        if deep.get() {
            third.get()
        } else {
            source.get()
        }
    });
    let computed = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&computed);
    let sum = memo(move || logged(&log, source.get() + picked.get()));

    batch(|| {
        deep.set(true);
        source.set(2);
    });
    assert_eq!(sum.get(), 4);
    assert_eq!(*computed.borrow(), [2, 4]);
    drop(scope);
}

#[test]
fn a_memo_that_switches_to_a_pending_deeper_memo_computes_once_with_its_fresh_value() {
    let scope = owner_scope();
    let deep = signal(false);
    let source = signal(1i32);
    let side = signal(0i32);
    let first = memo(move || source.get());
    let second = memo(move || first.get());
    let third = memo(move || second.get() + side.get());
    let computed = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&computed);
    let picked = memo(move || {
        logged(
            &log,
            if deep.get() {
                third.get()
            } else {
                source.get()
            },
        )
    });
    computed.borrow_mut().clear();

    batch(|| {
        deep.set(true);
        side.set(5);
    });

    assert_eq!(picked.get(), 6);
    assert_eq!(*computed.borrow(), [6]);
    drop(scope);
}

#[test]
fn an_effect_that_writes_the_far_end_of_a_chain_of_memos_reads_its_near_end_settled() {
    let scope = owner_scope();
    let source = signal(1i32);
    let trigger = signal(1i32);
    let first = memo(move || source.get());
    let second = memo(move || first.get());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    effect(move || {
        source.set(trigger.get());
        log.borrow_mut().push(second.get());
    });

    trigger.set(2);

    assert_eq!(*seen.borrow(), [1, 2], "no run saw the stale memo");
    drop(scope);
}

#[test]
fn a_memo_that_keeps_writing_what_it_reads_is_reported_when_an_effect_reads_it_mid_flush() {
    let scope = owner_scope();
    let source = signal(0);
    let trigger = signal(0);
    let restless = memo(move || {
        let read = source.get();
        if read > 0 {
            source.set(read + 1);
        }
        read
    });
    effect(move || {
        source.set(trigger.get());
        restless.get();
    });

    let raised = catch_unwind(AssertUnwindSafe(|| trigger.set(1)));

    let raised = raised.expect_err("the flush never settles");
    assert!(panic_message(&raised).contains("reactive flush exceeded"));
    drop(scope);
}

#[test]
fn a_memo_moved_by_the_run_of_another_is_settled_before_the_one_that_reads_both() {
    for writer_is_higher in [false, true] {
        reads_both_settled(writer_is_higher);
    }
}

fn reads_both_settled(writer_is_higher: bool) {
    let scope = owner_scope();
    let trigger = signal(0);
    let asked = signal(0);
    let written = signal(0);
    let moved = memo(move || written.get());
    let still = signal(0);
    let below = memo(move || still.get());
    let writer = memo(move || {
        if writer_is_higher {
            below.get();
        }
        written.set(asked.get());
    });
    let both = memo(move || {
        let read = moved.get();
        writer.get();
        read
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    effect(move || {
        asked.set(trigger.get());
        log.borrow_mut().push((both.get(), both.get()));
    });

    trigger.set(1);

    assert_eq!(*seen.borrow(), [(0, 0), (1, 1)]);
    drop(scope);
}

#[test]
fn a_memo_that_writes_what_it_reads_until_it_is_in_bounds_settles_as_it_is_read_mid_flush() {
    let scope = owner_scope();
    let level = signal(0);
    let asked = signal(0);
    let bounded = memo(move || {
        let read = level.get();
        if read > 10 {
            level.set(read - 1);
        }
        read
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    effect(move || {
        level.set(asked.get());
        log.borrow_mut().push(bounded.get());
    });

    asked.set(20);

    assert_eq!(*seen.borrow(), [0, 10]);
    drop(scope);
}

#[test]
fn a_memo_that_moves_what_it_just_began_to_read_is_settled_before_it_is_read() {
    let scope = owner_scope();
    let trigger = signal(0);
    let asked = signal(0);
    let written = signal(0);
    let moved = memo(move || written.get());
    let writer = memo(move || {
        if asked.get() == 0 {
            return 0;
        }
        let read = moved.get();
        written.set(asked.get());
        read
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    effect(move || {
        asked.set(trigger.get());
        log.borrow_mut().push((writer.get(), moved.get()));
    });

    trigger.set(5);

    assert_eq!(*seen.borrow(), [(0, 0), (5, 5)]);
    drop(scope);
}

#[test]
fn the_memos_above_one_that_never_settles_wait_for_it_instead_of_running_over_and_over() {
    let scope = owner_scope();
    let source = signal(0);
    let trigger = signal(0);
    let restless = memo(move || {
        let read = source.get();
        if read > 0 {
            source.set(read + 1);
        }
        read
    });
    let runs = Rc::new(Cell::new(0));
    let top = (0..12).fold(restless, |below, _| {
        let runs = Rc::clone(&runs);
        memo(move || {
            runs.set(runs.get() + 1);
            below.get()
        })
    });
    effect(move || {
        source.set(trigger.get());
        top.get();
    });
    runs.set(0);

    let raised = catch_unwind(AssertUnwindSafe(|| trigger.set(1)));

    let raised = raised.expect_err("the flush never settles");
    let message = panic_message(&raised);
    assert!(message.contains("reactive flush exceeded"), "{message}");
    assert!(runs.get() <= 12, "they ran {} times", runs.get());
    drop(scope);
}

#[test]
fn a_memo_whose_first_run_writes_what_it_reads_holds_what_it_works_out_after() {
    let scope = owner_scope();
    let level = signal(12);
    let bounded = memo(move || {
        let read = level.get();
        if read > 10 {
            level.set(read - 1);
        }
        read
    });

    assert_eq!((level.get(), bounded.get()), (10, 10));
    drop(scope);
}

#[test]
fn a_memo_read_by_the_one_it_used_to_read_is_worked_out_without_it() {
    let scope = owner_scope();
    let level = signal(0);
    let turned = signal(false);
    let below: Rc<Cell<Option<Memo<i32>>>> = Rc::default();
    let other = Rc::clone(&below);
    let bounded = memo(move || {
        let read = level.get();
        if read > 10 {
            level.set(read - 1);
        }
        if turned.get() {
            other.get().expect("made by then").get();
        }
        read
    });
    below.set(Some(memo(move || {
        if turned.get() {
            level.get()
        } else {
            bounded.get()
        }
    })));

    batch(|| {
        turned.set(true);
        level.set(12);
    });

    assert_eq!((level.get(), bounded.get()), (10, 10));
    drop(scope);
}

#[test]
fn a_memo_is_worth_the_same_whether_its_first_run_writes_in_a_flush_or_outside_one() {
    let scope = owner_scope();
    let made = |in_a_flush: bool| {
        let level = signal(1);
        let tenfold = memo(move || level.get() * 10);
        let make = move || {
            memo(move || {
                level.set(5);
                untrack(|| tenfold.get())
            })
        };
        if !in_a_flush {
            return make().get();
        }
        let held = Rc::new(Cell::new(0));
        let asked = signal(false);
        let kept = Rc::clone(&held);
        effect(move || {
            if asked.get() {
                kept.set(untrack(|| make().get()));
            }
        });
        asked.set(true);
        held.get()
    };

    assert_eq!((made(false), made(true)), (50, 50));
    drop(scope);
}

#[test]
fn what_a_memo_writes_in_a_first_run_that_panics_reaches_its_effects() {
    let scope = owner_scope();
    let level = signal(0);
    let seen = Rc::new(Cell::new(0));
    let heard = Rc::clone(&seen);
    effect(move || heard.set(level.get()));

    let raised = catch_unwind(AssertUnwindSafe(|| {
        memo(move || -> i32 {
            level.set(5);
            panic!("no value")
        })
    }));

    assert!(raised.is_err());
    assert_eq!(seen.get(), 5);
    drop(scope);
}

#[test]
fn a_memo_read_from_inside_a_read_of_what_it_reads_is_worked_out_once_that_read_returns() {
    let scope = owner_scope();
    let level = signal(1);
    let lent = memo(move || level.get());
    let above = memo(move || lent.get() * 10);
    let asked = signal(false);
    let seen: Rc<RefCell<Vec<(i32, i32)>>> = Rc::default();
    let heard = Rc::clone(&seen);
    effect(move || {
        if asked.get() {
            let within = untrack(|| {
                lent.with(|value| {
                    level.set(value + 1);
                    above.get()
                })
            });
            heard.borrow_mut().push((within, untrack(|| above.get())));
        }
    });

    asked.set(true);

    assert_eq!(*seen.borrow(), [(10, 20)]);
    assert_eq!((lent.get(), above.get()), (2, 20));
    drop(scope);
}

#[test]
fn peeking_at_a_memo_answers_what_its_sources_give_now_and_follows_nothing() {
    let scope = owner_scope();
    let count = signal(1);
    let double = memo(move || count.get() * 2);
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    effect(move || {
        counted.set(counted.get() + 1);
        double.peek();
        double.peek_with(|_| ());
        count.read_only().peek_with(|_| ());
    });

    count.set(2);

    assert_eq!((double.peek(), double.peek_with(|value| *value)), (4, 4));
    assert_eq!(count.read_only().peek_with(|value| *value), 2);
    assert_eq!(runs.get(), 1, "the effect that peeked is not run again");
    drop(scope);
}

/// A memo reading another is left stale only once the one it reads has settled, and code that asks for all of them settled is about to read it where nothing may be computed.
#[test]
fn settling_the_memos_a_flush_left_stale_leaves_none_to_compute_when_read() {
    let scope = owner_scope();
    let source = signal(0);
    let asked = signal(0);
    let doubled = memo(move || source.get() * 2);
    let reading = Rc::new(Cell::new(false));
    let computed_as_read = Rc::new(Cell::new(false));
    let shown = {
        let (reading, computed_as_read) = (Rc::clone(&reading), Rc::clone(&computed_as_read));
        memo(move || {
            computed_as_read.set(computed_as_read.get() || reading.get());
            doubled.get() + 1
        })
    };
    let seen = Rc::new(Cell::new(0));
    let read = Rc::clone(&seen);
    effect(move || {
        source.set(asked.get());
        crate::settle_memos();
        reading.set(true);
        read.set(untrack(|| shown.get()));
        reading.set(false);
    });

    asked.set(20);

    assert_eq!(seen.get(), 41);
    assert!(!computed_as_read.get());
    drop(scope);
}

use super::*;
use crate::{
    OwnerCell, RwSignal, dispose_owner, effect, live_cell_count, memo, owner_scope, reset_runtime,
    signal,
};

fn reported() -> usize {
    RUNTIME.with(|rt| rt.borrow().piling_up.len())
}

/// A signal, and an effect doing `body` each time it is written, three times over.
fn run_again(body: impl Fn(u32) + 'static) -> RwSignal<u32> {
    let turn = signal(0u32);
    effect(move || body(turn.get()));
    for run in 1..4 {
        turn.set(run);
    }
    turn
}

#[test]
fn a_handle_made_each_time_an_effect_runs_is_reported_once() {
    reset_runtime();
    let before = live_cell_count();
    run_again(|run| {
        OwnerCell::new(run);
    });
    assert_eq!(live_cell_count(), before + 4, "it piles up");
    assert_eq!(reported(), 1);
}

#[test]
fn a_handle_made_each_time_a_memo_is_worked_out_is_reported() {
    reset_runtime();
    let turn = signal(1u32);
    let words = memo(move || {
        let turn = turn.get();
        OwnerCell::new(turn).get()
    });
    turn.set(2);
    assert_eq!(words.get(), 2);
    assert_eq!(reported(), 1);
}

/// An effect's first run is where a component builds what it holds.
#[test]
fn a_handle_made_as_an_effect_first_runs_is_no_report() {
    reset_runtime();
    let turn = signal(0u32);
    effect(move || {
        if turn.get() == 0 {
            OwnerCell::new(1);
        }
    });
    turn.set(1);
    assert_eq!(reported(), 0);
}

#[test]
fn a_handle_made_under_an_owner_of_the_run_s_own_is_no_report() {
    reset_runtime();
    let before = live_cell_count();
    run_again(|run| {
        let scope = owner_scope();
        let owner = scope.id();
        assert_eq!(OwnerCell::new(run).get(), run);
        drop(scope);
        dispose_owner(owner);
    });
    assert_eq!(live_cell_count(), before);
    assert_eq!(reported(), 0);
}

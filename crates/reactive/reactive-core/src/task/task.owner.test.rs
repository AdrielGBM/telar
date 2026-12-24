use std::cell::Cell;
use std::num::NonZeroU64;
use std::rc::Rc;

use super::*;
use crate::runtime::set_current_surface;
use crate::{owner_scope, provide_context, with_context};

const HELD: SurfaceHandle = SurfaceHandle::from_raw(NonZeroU64::MIN);

/// Holds the background work this thread starts, so [`run_work`] says when it runs and nothing waits on another thread.
fn hold_work() {
    set_current_surface(Some(HELD));
    hold_tasks(HELD);
}

fn run_work() {
    run_held_tasks(HELD);
    drain_tasks();
}

#[test]
fn a_completion_reads_what_its_component_provides() {
    hold_work();
    let component = owner_scope();
    provide_context(41u32);
    let read = Rc::new(Cell::new(None));
    let sink = Rc::clone(&read);
    spawn_task(
        || (),
        move |()| sink.set(with_context(|value: &u32| *value)),
    );
    drop(component);

    let _elsewhere = owner_scope();
    provide_context(7u32);
    run_work();

    assert_eq!(read.get(), Some(41));
}

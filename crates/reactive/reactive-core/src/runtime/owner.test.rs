use std::cell::RefCell;
use std::num::NonZeroU64;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use super::*;
use crate::runtime::signals::create_signal_storage;
use crate::{effect, memo, signal};

fn alive(id: SignalId) -> bool {
    RUNTIME.with(|rt| rt.borrow().signals.contains_key(id))
}

#[test]
fn disposing_an_owner_takes_its_children_with_it() {
    let outer = owner_scope();
    let held_by_outer = create_signal_storage(1i32);
    let held_by_inner = {
        let _inner = owner_scope();
        create_signal_storage(2i32)
    };

    let root = outer.id();
    drop(outer);
    dispose_owner(root);

    assert!(
        !alive(held_by_outer),
        "disposing an owner disposes what it owns"
    );
    assert!(!alive(held_by_inner), "a child owner is disposed with it");
}

#[test]
fn an_effect_stops_running_when_its_owner_is_disposed() {
    let count = signal(0i32);
    let read = count.read_only();
    let seen: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));

    let scope = owner_scope();
    let seen_c = Rc::clone(&seen);
    effect(move || seen_c.borrow_mut().push(read.get()));
    let owner = scope.id();
    drop(scope);

    count.set(1);
    assert_eq!(*seen.borrow(), vec![0, 1]);

    dispose_owner(owner);
    count.set(2);
    assert_eq!(*seen.borrow(), vec![0, 1], "the owner deregistered it");
}

/// A panic mid-build that leaves the owner stack deeper than it started puts every later creation under the wrong owner — and a lifetime error surfaces nowhere near the panic that caused it.
#[test]
fn a_panic_mid_build_leaves_the_stack_where_it_found_it() {
    let before = current_owner();
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let _scope = owner_scope();
        let _nested = owner_scope();
        panic!("boom");
    }));

    assert!(
        outcome.is_err(),
        "the panic is reported rather than swallowed"
    );
    assert_eq!(current_owner(), before);

    let scope = owner_scope();
    let after_panic = create_signal_storage(3i32);
    let owner = scope.id();
    drop(scope);
    dispose_owner(owner);
    assert!(!alive(after_panic), "and the tree is usable afterwards");
}

#[test]
fn a_surface_disposes_the_owner_roots_stamped_with_it() {
    let surface = handle(41);
    // With no enter hook installed, `enter_surface` leaves the current surface alone, so the stamp is set directly.
    let held = {
        let previous = crate::set_current_surface(Some(surface));
        let scope = owner_scope();
        let held = create_signal_storage(4i32);
        drop(scope);
        crate::set_current_surface(previous);
        held
    };
    let elsewhere = {
        let scope = owner_scope();
        let elsewhere = create_signal_storage(5i32);
        drop(scope);
        elsewhere
    };

    dispose_surface_owners(Some(surface));

    assert!(
        !alive(held),
        "disposing a surface takes the roots stamped with it"
    );
    assert!(alive(elsewhere), "another surface's owners are untouched");
}

#[test]
fn a_root_scope_opened_inside_another_belongs_to_its_surface_and_not_to_that_scope() {
    let surface = handle(42);
    let outer = owner_scope();
    provide_context(7u8);
    let (held, saw_context) = {
        let previous = crate::set_current_surface(Some(surface));
        let scope = root_scope();
        let held = create_signal_storage(1i32);
        let saw_context = with_context::<u8, _>(|_| ()).is_some();
        drop(scope);
        crate::set_current_surface(previous);
        (held, saw_context)
    };
    assert!(
        !saw_context,
        "a root scope reads nothing its caller's scope provides"
    );

    let outer_id = outer.id();
    drop(outer);
    dispose_owner(outer_id);
    assert!(
        alive(held),
        "disposing the caller's scope leaves the surface's root alone"
    );

    dispose_surface_owners(Some(surface));
    assert!(!alive(held), "the surface takes its root scope with it");
}

/// A process-wide cache first reached during one window's build: closing that window must not free what every other window still reads from it.
#[test]
fn an_owner_is_a_root_until_it_is_disposed_when_nothing_is_above_it() {
    let root = owner_in_force().expect("the ambient root");
    let component = owner_scope();
    let canvas = root_scope();
    let (component_id, canvas_id) = (component.id(), canvas.id());
    drop(canvas);
    drop(component);
    assert!(owner_is_root(root));
    assert!(owner_is_root(canvas_id));
    assert!(!owner_is_root(component_id));
    dispose_owner(canvas_id);
    assert!(!owner_is_root(canvas_id));
}

#[test]
fn an_owner_opened_detached_outlives_the_surface_that_was_active() {
    let first = handle(43);
    let second = handle(44);
    let previous = crate::set_current_surface(Some(first));
    let cache = crate::detached(|| owner_scope().id());
    let cached = with_owner(Some(cache), || signal(String::from("cached")));
    let rooted = {
        let _scope = owner_scope();
        signal(0i32)
    };
    let opened_detached = {
        let _scope = crate::detached(root_scope);
        create_signal_storage(1i32)
    };

    dispose_surface(first);
    crate::set_current_surface(Some(second));

    assert!(
        !rooted.is_alive(),
        "an ordinary root of the surface goes with it"
    );
    assert!(
        cached.is_alive(),
        "a detached owner's signal outlives the surface"
    );
    assert_eq!(cached.get(), "cached", "and reads from another surface");
    assert!(
        alive(opened_detached),
        "a root scope opened detached stays too"
    );

    dispose_owner(cache);
    assert!(!cached.is_alive(), "it is freed by whoever holds it");
    crate::set_current_surface(previous);
}

/// The allocation shape the frame budget guards. An owner that holds nothing must cost its struct and no more, or a list render turns into thousands of allocations for owners that never hold anything.
#[test]
fn an_owner_that_holds_nothing_allocates_nothing() {
    let scope = owner_scope();
    let owner = scope.id();
    drop(scope);

    RUNTIME.with(|rt| {
        let rt = rt.borrow();
        let entry = &rt.owners[owner.key];
        assert_eq!(entry.children.capacity(), 0);
        assert_eq!(entry.signals.capacity(), 0);
        assert_eq!(entry.effects.capacity(), 0);
    });
    dispose_owner(owner);
}

/// A teardown must not run effects over what it has already freed.
///
/// `dispose_surface_owners` frees one root at a time, and a root's cleanups run inside a batch that ends in a flush. An effect that is still registered — its own root's turn has not come yet — re-runs in that flush and reads a memo the previous root already freed, which is a panic in the middle of a window closing rather than an error anyone can act on.
#[test]
fn a_teardown_does_not_run_effects_over_what_it_already_freed() {
    let ticks = signal(0i32);
    let read = ticks.read_only();

    let holder = owner_scope();
    let title = memo(move || read.get().to_string());
    let holder_id = holder.id();
    drop(holder);

    let reader = owner_scope();
    let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let seen_c = Rc::clone(&seen);
    effect(move || {
        let _ = read.get();
        seen_c.borrow_mut().push(title.get());
    });
    on_cleanup(move || ticks.set(1));
    let reader_id = reader.id();
    drop(reader);

    assert_eq!(*seen.borrow(), vec!["0".to_string()]);

    dispose_owner(holder_id);
    dispose_owner(reader_id);

    assert_eq!(
        *seen.borrow(),
        vec!["0".to_string()],
        "the effect did not run again over a memo that was already gone"
    );
}

/// The same teardown, through the door a closing window actually uses. `dispose_surface_owners` frees the surface's roots one after another, and the guard has to span the set rather than each root: between two of them is exactly where the flush used to land.
#[test]
fn a_surface_teardown_does_not_run_effects_over_what_it_already_freed() {
    let ticks = crate::detached(|| signal(0i32));
    let read = ticks.read_only();

    let holder = owner_scope();
    let title = memo(move || read.get().to_string());
    drop(holder);

    let reader = owner_scope();
    let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let seen_c = Rc::clone(&seen);
    effect(move || {
        let _ = read.get();
        seen_c.borrow_mut().push(title.get());
    });
    on_cleanup(move || ticks.set(1));
    drop(reader);

    dispose_surface_owners(current_surface());

    assert_eq!(*seen.borrow(), vec!["0".to_string()]);
}

#[test]
fn find_context_walks_past_the_values_it_turns_down() {
    let _outer = owner_scope();
    provide_context(1u32);
    let _middle = owner_scope();
    provide_context(2u32);
    let _inner = owner_scope();
    provide_context(3u32);

    assert_eq!(find_context::<u32, _>(|n| (*n < 3).then_some(*n)), Some(2));
    assert_eq!(find_context::<u32, _>(|n| (*n == 1).then_some(*n)), Some(1));
    assert_eq!(find_context::<u32, _>(|n| (*n > 3).then_some(*n)), None);
    assert_eq!(find_context::<u64, _>(|n| Some(*n)), None);
}

#[test]
fn find_context_may_read_a_signal_while_it_decides() {
    let _scope = owner_scope();
    let wanted = signal(true);
    provide_context(wanted);
    assert_eq!(
        find_context::<crate::RwSignal<bool>, _>(|s| s.get().then_some("read")),
        Some("read")
    );
}

struct ReadsOnDrop {
    read: crate::RwSignal<String>,
    seen: Rc<RefCell<Option<String>>>,
}

impl Drop for ReadsOnDrop {
    fn drop(&mut self) {
        *self.seen.borrow_mut() = Some(self.read.peek());
    }
}

struct DisposesOnDrop(OwnerId);

impl Drop for DisposesOnDrop {
    fn drop(&mut self) {
        dispose_owner(self.0);
    }
}

/// A popover's lease: state a detached owner holds for a tree, let go by the tree's cleanup, while a gesture still live in that tree reads it as the tree's widgets drop.
#[test]
fn an_owner_a_cleanup_releases_outlives_the_widgets_its_teardown_still_drops() {
    let lease = crate::detached(|| owner_scope().id());
    let held = with_owner(Some(lease), || signal(String::from("held")));
    let seen = Rc::new(RefCell::new(None));

    let tree = owner_scope();
    on_cleanup(move || dispose_owner(lease));
    let widget = ReadsOnDrop {
        read: held,
        seen: Rc::clone(&seen),
    };
    effect(move || {
        let _ = &widget;
    });
    let tree_id = tree.id();
    drop(tree);

    dispose_owner(tree_id);

    assert_eq!(seen.borrow().as_deref(), Some("held"));
    assert!(!held.is_alive(), "and is freed once the teardown is done");
}

#[test]
fn an_owner_released_mid_teardown_is_freed_while_the_torn_owners_signals_still_stand() {
    let seen = Rc::new(RefCell::new(None));
    let tree = owner_scope();
    let title = signal(String::from("title"));
    let inner = crate::detached(|| owner_scope().id());
    with_owner(Some(inner), || {
        let widget = ReadsOnDrop {
            read: title,
            seen: Rc::clone(&seen),
        };
        effect(move || {
            let _ = &widget;
        });
    });
    let releasing = DisposesOnDrop(inner);
    effect(move || {
        let _ = &releasing;
    });
    let tree_id = tree.id();
    drop(tree);

    dispose_owner(tree_id);

    assert_eq!(seen.borrow().as_deref(), Some("title"));
    assert!(!title.is_alive());
}

#[test]
fn a_teardown_that_panics_while_the_thread_unwinds_leaves_the_first_panic_to_finish() {
    let owner = owner_scope();
    on_cleanup(|| panic!("second"));
    let id = owner.id();
    drop(owner);

    let unwound = catch_unwind(AssertUnwindSafe(|| {
        let _disposes = DisposesOnDrop(id);
        panic!("first");
    }));

    let payload = unwound.expect_err("the first panic unwinds");
    assert_eq!(payload.downcast_ref::<&str>(), Some(&"first"));
}

#[test]
fn an_owner_id_prints_only_its_key() {
    let scope = owner_scope();
    let printed = format!("{:?}", scope.id());
    assert!(printed.starts_with("OwnerId("), "{printed}");
    assert!(!printed.contains("PhantomData"), "{printed}");
}

fn reads_on_drop(seen: &Rc<RefCell<Option<String>>>) -> ReadsOnDrop {
    ReadsOnDrop {
        read: signal(String::from("read")),
        seen: Rc::clone(seen),
    }
}

#[test]
fn a_context_value_replaced_or_torn_down_drops_after_the_runtime_borrow() {
    let (replaced, torn) = (Rc::default(), Rc::default());
    let scope = owner_scope();
    let owner = scope.id();
    provide_context(reads_on_drop(&replaced));
    provide_context(reads_on_drop(&torn));
    assert!(replaced.borrow().is_some());
    drop(scope);
    dispose_owner(owner);
    assert!(torn.borrow().is_some());
}

#[test]
fn a_panic_catch_replaced_or_torn_down_drops_after_the_runtime_borrow() {
    let (replaced, torn) = (Rc::default(), Rc::default());
    let scope = owner_scope();
    let owner = scope.id();
    let catch = |seen| {
        let held = reads_on_drop(seen);
        PanicCatch::Handle(Rc::new(move |payload| {
            let _held = &held;
            Err(payload)
        }))
    };
    set_panic_catch(owner, Some(catch(&replaced)));
    set_panic_catch(owner, Some(catch(&torn)));
    assert!(replaced.borrow().is_some());
    drop(scope);
    dispose_owner(owner);
    assert!(torn.borrow().is_some());
}

fn handle(id: u64) -> SurfaceHandle {
    SurfaceHandle::from_raw(NonZeroU64::new(id).expect("a surface id counts from one"))
}

#[test]
fn what_a_scope_creates_after_its_owner_was_disposed_works_until_the_scope_closes_and_goes_with_it()
{
    let page = owner_scope();
    provide_context("page");
    let branch = owner_scope();
    let id = branch.id();
    drop(branch);
    drop(page);
    let before = (live_signal_count(), live_effect_count());

    let seen = Rc::new(RefCell::new(Vec::new()));
    let late = with_owner(Some(id), || {
        dispose_owner(id);
        let late = signal(1);
        let sink = Rc::clone(&seen);
        effect(move || sink.borrow_mut().push(late.get().to_string()));
        late.set(2);
        let sink = Rc::clone(&seen);
        on_cleanup(move || sink.borrow_mut().push("cleaned up".to_owned()));
        assert_eq!(
            with_context(|said: &&str| *said),
            Some("page"),
            "it still reads what is above the owner that went"
        );
        late
    });

    assert_eq!(*seen.borrow(), ["1", "2", "cleaned up"]);
    assert!(!late.is_alive());
    assert_eq!((live_signal_count(), live_effect_count()), before);
}

#[test]
fn a_scope_whose_owner_is_disposed_twice_over_is_left_as_clean() {
    let _beside_them = signal(0);
    let before = live_owner_count();
    let page = owner_scope();
    let row = owner_scope();
    dispose_owner(row.id());
    let after_the_row = signal(1);
    dispose_owner(page.id());
    let after_the_page = signal(2);
    drop(row);
    drop(page);

    assert!(!after_the_row.is_alive() && !after_the_page.is_alive());
    assert_eq!(live_owner_count(), before);
}

#[test]
fn an_effect_run_again_from_a_detached_call_creates_under_its_own_owner() {
    let trigger = signal(0);
    let component = owner_scope();
    provide_context(41u32);
    let made = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&made);
    effect(move || {
        trigger.get();
        sink.borrow_mut()
            .push((signal(()), with_context(|value: &u32| *value)));
    });
    let id = component.id();
    drop(component);
    crate::detached(|| trigger.set(1));
    dispose_owner(id);

    let made = made.borrow();
    assert_eq!(made.len(), 2);
    for (created, read) in made.iter() {
        assert_eq!(*read, Some(41));
        assert!(!created.is_alive(), "it goes with the component");
    }
}

#[test]
fn an_effect_made_detached_creates_detached_when_it_runs_again_from_a_component() {
    let trigger = signal(0);
    let made = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&made);
    crate::detached(|| {
        effect(move || {
            trigger.get();
            sink.borrow_mut().push(signal(()));
        });
    });
    let component = owner_scope();
    trigger.set(1);
    let id = component.id();
    drop(component);
    dispose_owner(id);

    assert!(made.borrow().iter().all(|created| created.is_alive()));
}

#[test]
fn what_names_an_owner_or_a_signal_from_before_a_reset_names_none_after_it() {
    let owner = owner_scope();
    let old = signal(1);
    let id = owner.id();
    drop(owner);
    super::super::reset_runtime();

    let strangers: Vec<_> = (0..8)
        .map(|n| {
            let scope = owner_scope();
            (scope.id(), signal(n))
        })
        .collect();
    assert!(!owner_is_alive(id));
    assert!(!old.is_alive());
    dispose_owner(id);

    for (stranger, theirs) in strangers {
        assert!(owner_is_alive(stranger));
        assert!(theirs.is_alive());
    }
}

/// A memo's value, what it reads of its component's context included, follows its sources until the code that disposed them returns.
#[test]
fn a_memo_read_after_its_own_component_was_disposed_answers_for_what_was_written_since() {
    let before = {
        let _beside_them = signal(0);
        live_effect_count()
    };
    let page = owner_scope();
    provide_context(10);
    let row = owner_scope();
    let own = page.id();
    let count = signal(1);
    let doubled =
        memo(move || count.get() * 2 * with_context(|by: &i32| *by).expect("the page provides it"));
    let raised = memo(move || doubled.get() + 1);
    drop(row);
    drop(page);

    let read = with_owner(Some(own), || {
        dispose_owner(own);
        count.set(5);
        (count.get(), doubled.get(), raised.get())
    });

    assert_eq!(read, (5, 100, 101));
    assert!(!doubled.is_alive());
    assert_eq!(live_effect_count(), before);
}

#[test]
fn letting_go_of_a_flush_callback_from_before_a_reset_leaves_the_ones_after_it() {
    let old = super::super::set_flush_notify(|| {});
    super::super::reset_runtime();
    let heard = Rc::new(std::cell::Cell::new(0));
    let sink = Rc::clone(&heard);
    let _current = super::super::set_flush_notify(move || sink.set(sink.get() + 1));
    drop(old);

    let count = signal(0);
    effect(move || {
        count.get();
    });
    count.set(1);
    assert_eq!(heard.get(), 1);
}

/// What an effect outside a component reads of it, however the component writes it on its way out.
fn runs_of_an_effect_outside_as_its_source_goes(leave: fn(crate::RwSignal<bool>)) -> Vec<bool> {
    let scope = owner_scope();
    let id = scope.id();
    let open = signal(true);
    leave(open);
    drop(scope);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    effect(move || sink.borrow_mut().push(open.get()));
    batch(|| dispose_owner(id));
    seen.take()
}

struct Closing(crate::RwSignal<bool>);

impl Drop for Closing {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

#[test]
fn a_write_to_a_signal_that_goes_in_the_same_teardown_runs_no_effect_outside_it() {
    let by_a_cleanup = |open: crate::RwSignal<bool>| on_cleanup(move || open.set(false));
    assert_eq!(
        runs_of_an_effect_outside_as_its_source_goes(by_a_cleanup),
        [true]
    );
    let by_a_value = |open: crate::RwSignal<bool>| {
        signal(Closing(open));
    };
    assert_eq!(
        runs_of_an_effect_outside_as_its_source_goes(by_a_value),
        [true]
    );
}

#[test]
fn a_write_to_a_signal_disposed_before_the_batch_ends_runs_no_effect_and_no_memo() {
    let scope = owner_scope();
    let id = scope.id();
    let count = signal(1);
    drop(scope);
    let runs = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&runs);
    let doubled = memo(move || count.get() * 2);
    effect(move || sink.borrow_mut().push((count.get(), doubled.get())));
    batch(|| {
        count.set(2);
        dispose_owner(id);
    });
    assert_eq!(*runs.borrow(), [(1, 2)]);
    assert_eq!(
        doubled.get(),
        2,
        "it keeps the last value it could work out"
    );
}

#[test]
fn an_effect_that_follows_a_signal_still_there_runs_for_it_as_another_it_read_goes() {
    let selected = signal(true);
    let scope = owner_scope();
    let id = scope.id();
    let label = signal("row");
    on_cleanup(move || {
        label.set("leaving");
        selected.set(false);
    });
    drop(scope);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    effect(move || {
        let shown = if selected.get() { label.get() } else { "none" };
        sink.borrow_mut().push(shown);
    });
    dispose_owner(id);
    assert_eq!(*seen.borrow(), ["row", "none"]);
}

struct Holding(OwnerId);

impl Drop for Holding {
    fn drop(&mut self) {
        dispose_owner(self.0);
    }
}

#[test]
fn an_owner_disposed_by_the_drop_of_a_signal_s_value_goes_in_the_same_teardown() {
    let read = Rc::new(RefCell::new(Vec::new()));
    let page = owner_scope();
    let title = signal("title");
    let content = root_scope();
    let sink = Rc::clone(&read);
    on_cleanup(move || sink.borrow_mut().push(title.get()));
    let held = content.id();
    drop(content);
    let _kept = signal(Holding(held));
    let id = page.id();
    drop(page);

    dispose_owner(id);
    assert!(!owner_is_alive(held));
    assert_eq!(
        *read.borrow(),
        ["title"],
        "while what was made before it is still there"
    );
}

#[test]
fn a_chain_of_owners_each_held_by_a_signal_of_the_one_before_goes_in_one_teardown() {
    let before = (live_owner_count(), live_signal_count());
    let mut held = None;
    for _ in 0..5 {
        let scope = root_scope();
        signal(held.take().map(Holding));
        held = Some(scope.id());
    }
    dispose_owner(held.expect("one was made"));
    assert_eq!((live_owner_count(), live_signal_count()), before);
}

struct Bad<const N: usize>;

impl<const N: usize> Drop for Bad<N> {
    fn drop(&mut self) {
        panic!("dropped badly");
    }
}

/// Two of each kind, since a second panic out of values dropped together aborts the process.
#[test]
fn everything_that_panics_as_it_is_dropped_leaves_the_rest_of_the_teardown_to_finish() {
    let read = signal(0);
    let live = || {
        (
            live_owner_count(),
            live_signal_count(),
            live_effect_count(),
            crate::live_cell_count(),
        )
    };
    let before = live();
    let scope = root_scope();
    for _ in 0..2 {
        signal(Bad::<0>);
        crate::OwnerCell::new(Bad::<0>);
        let kept = Bad::<0>;
        effect(move || {
            let _ = &kept;
        });
        let following = Bad::<0>;
        effect(move || {
            let _ = &following;
            read.get();
        });
    }
    provide_context(Bad::<0>);
    provide_context(Bad::<1>);
    let id = scope.id();
    drop(scope);

    assert!(catch_unwind(AssertUnwindSafe(|| dispose_owner(id))).is_err());
    assert_eq!(live(), before);
}

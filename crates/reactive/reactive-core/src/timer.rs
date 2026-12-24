//! [`run_after`]: a callback the UI thread runs once a stretch of time has passed, which the loop sleeps until rather than polls for.
//!
//! A notice that puts itself away, a "Copied" that turns back into "Copy", a hover that opens a tooltip only once it rests: each wants to be told when a moment arrives, and nothing else. Driving that from the frame ticker keeps frames coming for the whole wait. A timer instead hands the runner a deadline: it reads the earliest one with [`next_timer_due`], sleeps until then without drawing anything, and runs what came due with [`fire_timers`] on the next turn.
//!
//! Timers run on the thread's clock ([`clock_now`](crate::clock_now)), not on motion's time scale: neither the motion engine's scale nor the user's reduced-motion preference shortens one, because waiting is not animation. A wait comes due on the clock of the surface it was scheduled from, so it passes exactly as fast as whatever drives that clock moves it: the runner in a running application, the test or the play otherwise.

use std::marker::PhantomData;
use std::time::Duration;

use rustc_hash::{FxHashMap, FxHashSet};
use web_time::Instant;

use crate::clock::{forget_surface_clock, is_within, now_on, surface_lead};
use crate::home::Home;
use crate::runtime::{
    OwnerId, OwnerKey, SurfaceHandle, answered_above, batch_contained, contain, is_surface_disposed,
};

type TimerId = u64;

enum Clock {
    Running { due: Instant },
    Unreachable,
    Paused { left: Duration },
}

/// What becomes of a wait as the surface it was scheduled from goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AsSurfaceGoes {
    Cancel,
    /// What is left of it passes on the thread's clock.
    GoOn,
}

struct PendingTimer {
    clock: Clock,
    as_surface_goes: AsSurfaceGoes,
    callback: Box<dyn FnOnce()>,
    home: Home,
    /// Whose panic one out of the callback is: the owner it was scheduled under, or the nearest above it still alive.
    answers: Option<OwnerId>,
}

#[derive(Default)]
struct TimerRegistry {
    next_id: TimerId,
    pending: FxHashMap<TimerId, PendingTimer>,
}

fn clock_after(surface: Option<SurfaceHandle>, wait: Duration) -> Clock {
    match now_on(surface).checked_add(wait) {
        Some(due) => Clock::Running { due },
        None => Clock::Unreachable,
    }
}

/// When `timer` comes due on the thread's clock, which every surface's clock is read against.
fn due_on_thread(timer: &PendingTimer) -> Option<Instant> {
    match timer.clock {
        Clock::Running { due } => Some(
            due.checked_sub(surface_lead(timer.home.surface))
                .unwrap_or(due),
        ),
        Clock::Paused { .. } | Clock::Unreachable => None,
    }
}

impl TimerRegistry {
    fn earliest(&self) -> Option<Instant> {
        self.pending.values().filter_map(due_on_thread).min()
    }

    fn waiting_in(&self, surface: SurfaceHandle) -> Vec<TimerId> {
        self.pending
            .iter()
            .filter(|(_, timer)| timer.home.surface == Some(surface))
            .map(|(id, _)| *id)
            .collect()
    }
}

crate::dropless_thread_local! {
    static TIMERS: released TimerRegistry = TimerRegistry::default();
}

/// A scheduled [`run_after`]. Dropping it cancels the callback, so a timer lives exactly as long as whatever holds it.
///
/// Deliberately `!Send`: the callback it controls lives in the scheduling thread's registry.
#[must_use = "dropping a Timer cancels it"]
pub struct Timer {
    id: TimerId,
    _ui_thread_only: PhantomData<*const ()>,
}

impl Timer {
    /// Stops the wait where it is, keeping what is left of it for [`resume`](Self::resume). A paused timer never comes due, and the loop does not wake for it.
    pub fn pause(&self) {
        TIMERS.with(|t| {
            let mut registry = t.borrow_mut();
            let Some(surface) = registry
                .pending
                .get(&self.id)
                .map(|timer| timer.home.surface)
            else {
                return;
            };
            let now = now_on(surface);
            if let Some(timer) = registry.pending.get_mut(&self.id) {
                match timer.clock {
                    Clock::Running { due } => {
                        timer.clock = Clock::Paused {
                            left: due.saturating_duration_since(now),
                        };
                    }
                    Clock::Unreachable => {
                        timer.clock = Clock::Paused {
                            left: Duration::MAX,
                        };
                    }
                    Clock::Paused { .. } => {}
                }
            }
        });
    }

    /// Picks the wait up again with what was left of it when it was paused. Nothing happens to one that is running or already done.
    pub fn resume(&self) {
        let is_earliest = TIMERS.with(|t| {
            let mut registry = t.borrow_mut();
            let Some(&PendingTimer {
                clock: Clock::Paused { left },
                home,
                ..
            }) = registry.pending.get(&self.id)
            else {
                return false;
            };
            let clock = clock_after(home.surface, left);
            let Some(timer) = registry.pending.get_mut(&self.id) else {
                return false;
            };
            timer.clock = clock;
            let due = registry.pending.get(&self.id).and_then(due_on_thread);
            due.is_some() && registry.earliest() == due
        });
        if is_earliest {
            crate::task::wake_loop();
        }
    }

    /// Whether the callback has yet to run: the wait is still on, paused or not.
    pub fn is_pending(&self) -> bool {
        TIMERS.with(|t| t.borrow().pending.contains_key(&self.id))
    }

    /// Whether the wait has passed, though [`fire_timers`] may not have run the callback yet.
    pub(crate) fn is_over(&self) -> bool {
        TIMERS.with(|t| match t.borrow().pending.get(&self.id) {
            Some(timer) => due_on_thread(timer).is_some_and(|due| due <= now_on(None)),
            None => true,
        })
    }

    /// Whether the wait is paused; false once the callback has run or the timer was cancelled.
    pub fn is_paused(&self) -> bool {
        TIMERS.with(|t| {
            matches!(
                t.borrow().pending.get(&self.id),
                Some(PendingTimer {
                    clock: Clock::Paused { .. },
                    ..
                })
            )
        })
    }

    /// Drops the callback without running it. The same as dropping the timer, said out loud.
    pub fn cancel(self) {
        drop(self);
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        // Taken out of the registry before it is dropped: the callback's captured state may schedule or cancel timers from its own `Drop`, which would re-enter this borrow.
        let canceled = TIMERS.with(|t| t.borrow_mut().pending.remove(&self.id));
        drop(canceled);
    }
}

/// Runs `callback` on this thread once `delay` has passed, during a later turn of the loop; see the module docs.
///
/// The callback runs inside a batch, under the owner in force where it was scheduled and in that owner's own surface, so it reads the context its component does and what it creates or starts goes with the component. The wait itself does not: once that owner is gone the callback still runs, under the surface's own. Keep the returned [`Timer`] for as long as the callback should still run: dropping it cancels the callback, and [`Timer::pause`] holds the wait, as a notice does while the pointer rests on it. [docs/background-work.md](https://github.com/AdrielGBM/telar/blob/main/docs/background-work.md#doing-something-later) shows where a component keeps one.
///
/// ```ignore
/// let reset = run_after(Duration::from_secs(2), move || copied.set(false));
/// ```
pub fn run_after(delay: Duration, callback: impl FnOnce() + 'static) -> Timer {
    schedule(delay, AsSurfaceGoes::Cancel, callback)
}

/// [`run_after`] for what may be held by no component, and so must not lose its wait to the surface that happened to be active: once that one goes, what is left passes on the thread's clock, and the callback runs in the ambient world.
pub(crate) fn run_after_outlasting_surface(
    delay: Duration,
    callback: impl FnOnce() + 'static,
) -> Timer {
    schedule(delay, AsSurfaceGoes::GoOn, callback)
}

fn schedule(
    delay: Duration,
    as_surface_goes: AsSurfaceGoes,
    callback: impl FnOnce() + 'static,
) -> Timer {
    let (id, is_earliest) = TIMERS.with(|t| {
        let mut registry = t.borrow_mut();
        let id = registry.next_id;
        registry.next_id += 1;
        let home = Home::here();
        let earliest = registry.earliest();
        let timer = PendingTimer {
            clock: clock_after(home.surface, delay),
            as_surface_goes,
            callback: Box::new(callback),
            home,
            answers: home.owner,
        };
        let is_earliest =
            due_on_thread(&timer).is_some_and(|due| earliest.is_none_or(|earliest| due < earliest));
        registry.pending.insert(id, timer);
        (id, is_earliest)
    });
    // A loop already asleep until a later deadline has to recompute its wait, or this one would run late.
    if is_earliest {
        crate::task::wake_loop();
    }
    Timer {
        id,
        _ui_thread_only: PhantomData,
    }
}

/// Runs the callback of every timer that has come due, earliest first, dropping those of a surface already disposed rather than running them under another's world. The runner calls this once per frame, on the UI thread, before `App::on_frame`.
///
/// Callbacks run inside a batch, so a frame's worth of them costs one flush. One scheduled by a callback here waits for the next call even when it is already due. A panic out of one goes to the nearest [`PanicCatch`](crate::PanicCatch) above its owner, as an effect's does, and stops none of the others: the first nobody answers for is raised once they have run.
pub fn fire_timers() {
    let due = TIMERS.with(|t| {
        let registry = t.borrow();
        let now = now_on(None);
        let mut due: Vec<(Instant, TimerId)> = registry
            .pending
            .iter()
            .filter_map(|(id, timer)| {
                let due = due_on_thread(timer)?;
                (due <= now).then_some((due, *id))
            })
            .collect();
        due.sort_unstable();
        due
    });
    if due.is_empty() {
        return;
    }
    batch_contained(|panicked| {
        for (_, id) in due {
            // Re-checked one by one, because a callback that ran before this one may have canceled or paused it.
            let timer = TIMERS.with(|t| {
                let mut registry = t.borrow_mut();
                match registry.pending.get(&id)?.clock {
                    Clock::Running { .. } => registry.pending.remove(&id),
                    Clock::Paused { .. } | Clock::Unreachable => None,
                }
            });
            let Some(timer) = timer else {
                continue;
            };
            if timer.as_surface_goes == AsSurfaceGoes::Cancel
                && is_surface_disposed(timer.home.surface)
            {
                continue;
            }
            answered_above(timer.answers, panicked, |raised| {
                contain(raised, || timer.home.run(timer.callback));
            });
        }
    });
}

/// When the earliest running timer comes due on the thread's clock, or `None` when none is waiting. The runner sleeps until then, and it reads the same until the earliest deadline itself changes, so another runtime mirroring this one can tell a new deadline from an old one.
pub fn next_timer_due() -> Option<Instant> {
    TIMERS.with(|t| t.borrow().earliest())
}

/// How long until the earliest running timer of `surface`, or of a surface nested in it, comes due on its clock: zero for one due already, `None` when none is waiting. What a scripted drive of that surface steps its clock by, so a timer that schedules the next one has it run in its turn.
pub fn next_timer_in(surface: SurfaceHandle) -> Option<Duration> {
    let now = now_on(None);
    TIMERS.with(|t| {
        t.borrow()
            .pending
            .values()
            .filter(|timer| is_within(timer.home.surface, surface))
            .filter_map(due_on_thread)
            .min()
            .map(|due| due.saturating_duration_since(now))
    })
}

/// Cancels every timer that runs in `surface`, and lets its clock go back to the thread's. A surface's teardown calls this, so a wait started for it cannot write into the world it left. What may outlive the surface, as a [`Pace`](crate::Pace) may, goes on waiting instead.
pub fn cancel_timers_for(surface: SurfaceHandle) {
    let canceled: Vec<PendingTimer> = TIMERS.with(|t| {
        let mut registry = t.borrow_mut();
        let mut canceled = Vec::new();
        for id in registry.waiting_in(surface) {
            let Some(mut timer) = registry.pending.remove(&id) else {
                continue;
            };
            match timer.as_surface_goes {
                AsSurfaceGoes::Cancel => canceled.push(timer),
                AsSurfaceGoes::GoOn => {
                    if let Some(due) = due_on_thread(&timer) {
                        timer.clock = Clock::Running { due };
                    }
                    timer.home.surface = None;
                    registry.pending.insert(id, timer);
                }
            }
        }
        canceled
    });
    forget_surface_clock(surface);
    drop(canceled);
}

/// Leaves what `gone`, owners being torn down, answered for of the timers still waiting to `above`, the owner they hung from.
pub(crate) fn answer_above(gone: &[OwnerKey], above: Option<OwnerId>) {
    TIMERS.with(|t| {
        let mut registry = t.borrow_mut();
        if registry.pending.is_empty() {
            return;
        }
        let gone: FxHashSet<OwnerId> = gone.iter().copied().map(OwnerId::from).collect();
        for timer in registry.pending.values_mut() {
            if timer.answers.is_some_and(|owner| gone.contains(&owner)) {
                timer.answers = above;
            }
        }
    });
}

/// Drops every pending callback, for a test that starts from none. A library about to be unmapped needs no call: what its scopes still owe runs as they are disposed, and the callbacks left go with the rest of what its thread [releases](crate::thread_exit::release_guest).
pub fn reset_timers() {
    let pending = TIMERS.with(|t| std::mem::take(&mut t.borrow_mut().pending));
    drop(pending);
}

#[cfg(test)]
fn pending_timer_count() -> usize {
    TIMERS.with(|t| t.borrow().pending.len())
}

#[cfg(test)]
#[path = "timer.test.rs"]
mod tests;

//! The per-thread registry of live animations, and the single `tick` the runner drives them all from.

use std::collections::HashMap;
use std::rc::Weak;
use web_time::Instant;

/// Something that advances with the frame clock, erased over whatever it is advancing.
///
/// `Animated` is the usual one, and not the only kind there is: a value eased between two endpoints is one thing, and a velocity that decays until it runs out or meets a bound is another. A scroll fling is the second — it has no target until it stops — so the registry takes anything that can be told the time rather than only animations.
pub trait Tickable {
    /// Advance to `now`. `scale` is the global time scale: `0.0` means jump straight to the end.
    fn tick(&self, now: Instant, scale: f32);
    /// Whether there is nothing left to advance, at which point the registry lets go of it.
    fn is_settled(&self) -> bool;
    /// Whether the user's reduced-motion preference may cut this short. Momentum a gesture set going answers `false`: it is the content following the hand, and every platform keeps it when motion is reduced.
    fn reducible(&self) -> bool {
        true
    }
    /// Whether a settled registration should stay in the registry rather than be pruned outright.
    ///
    /// Almost everything that settles has reached a permanent end (a tween at its target, a fling at rest) and
    /// is correctly forgotten. An indefinite repeat paused by a zero time scale is different: it has not ended,
    /// only paused, and must still be there to notice the scale move again — see `Keyframes`'s `Repeat::Loop`/
    /// `Repeat::PingPong`.
    fn resumable(&self) -> bool {
        false
    }
}

struct Registry {
    // Weak so a dropped/unmounted `Animated` deregisters itself; keyed by animation id for idempotent re-registration.
    entries: HashMap<u64, Weak<dyn Tickable>>,
    next_id: u64,
    // Global time scale: 1.0 normal, 0.0 = jump instantly to targets, in-between = slow motion.
    scale: f32,
    follow_reduced_motion: bool,
    holds_endless: bool,
    // Here rather than in their own registry: the runner asks the same question of both, and this one already crosses the hot-reload FFI boundary a second registry would have to duplicate.
    continuous: u32,
}

impl Registry {
    fn new() -> Self {
        Registry {
            entries: HashMap::new(),
            next_id: 0,
            scale: 1.0,
            follow_reduced_motion: true,
            holds_endless: false,
            continuous: 0,
        }
    }
}

// The map leaks per reload, which is fine on a dev-only path.
reactive_core::dropless_thread_local! {
    static REGISTRY: released Registry = Registry::new();
}

/// An identity for one registration, so re-registering the same thing replaces rather than duplicates it.
pub fn next_id() -> u64 {
    REGISTRY.with(|r| {
        let mut reg = r.borrow_mut();
        let id = reg.next_id;
        reg.next_id += 1;
        id
    })
}

/// Registers something to be advanced once per frame.
///
/// Held weakly, so whatever registered it deregisters by being dropped and nothing has to remember to say so. Ticking is the frame's, and a value written from `tick` is a write like any other — the runner calls it outside the render, which is why an animation may publish into a signal from there at all.
pub fn register(id: u64, weak: Weak<dyn Tickable>) {
    REGISTRY.with(|r| {
        r.borrow_mut().entries.insert(id, weak);
    });
}

/// A registered handle is live if it is still upgradeable and not yet settled.
fn is_live(weak: &Weak<dyn Tickable>) -> bool {
    matches!(weak.upgrade(), Some(anim) if !anim.is_settled())
}

/// Whether an entry should be dropped from the registry outright: its owner let it go, or it reached a
/// permanent end nothing will revive. A settled-but-resumable one (a paused indefinite repeat) stays, so a
/// later tick can find it again if the scale that paused it moves.
fn should_prune(weak: &Weak<dyn Tickable>) -> bool {
    match weak.upgrade() {
        None => true,
        Some(anim) => anim.is_settled() && !anim.resumable(),
    }
}

/// Integrates every active animation to the thread's clock ([`reactive_core::thread_clock_now`]), publishing changed values and deregistering settled ones. An animation moves only as far as whatever drives that clock moved it: the runner between frames, a test or a play otherwise.
pub fn tick() {
    let now = reactive_core::thread_clock_now();
    // Snapshot handles under a short borrow, then integrate without holding the registry borrow: each `.set()` may flush effects that re-enter the registry (register new animations).
    let (scale, follow, holds_endless, entries) = REGISTRY.with(|r| {
        let reg = r.borrow();
        let entries: Vec<Weak<dyn Tickable>> = reg.entries.values().cloned().collect();
        (
            reg.scale,
            reg.follow_reduced_motion,
            reg.holds_endless,
            entries,
        )
    });
    let reduce = follow && preferences_core::reduced_motion() == Some(true);
    // Upgraded one at a time, since an animation's write may run an effect that disposes another's owner, which must then be skipped rather than written into freed storage.
    for anim in entries.iter().filter_map(Weak::upgrade) {
        let is_held = holds_endless && anim.resumable();
        let scale = if is_held || (reduce && anim.reducible()) {
            0.0
        } else {
            scale
        };
        anim.tick(now, scale);
    }
    // A settled but resumable animation stays registered so a later positive scale can wake it.
    REGISTRY.with(|r| {
        r.borrow_mut().entries.retain(|_, weak| !should_prune(weak));
    });
}

/// Holds every motion that has no end of its own, a spinner or a shimmer, where a time scale of zero would, while the others play on: for whoever waits for what is on screen to settle, which would wait for those for ever. They go on from there once it is `false` again.
pub fn hold_endless(hold: bool) {
    REGISTRY.with(|r| r.borrow_mut().holds_endless = hold);
}

/// Whether any animation is still unsettled; the runner uses this to keep scheduling frames. Non-mutating: a Weak can go dead between `tick` and this call, so it re-tests liveness rather than trusting emptiness.
pub fn has_active() -> bool {
    REGISTRY.with(|r| r.borrow().entries.values().any(is_live))
}

/// Keeps frames coming while it lives, for content Telar cannot see changing.
///
/// An animation moves values Telar owns, so the tree reports itself dirty and the loop schedules the next frame on its own. A region filled from outside — a texture the application renders into (`telar::gpu::image`), a video decoding on another thread — changes no value here at all: the draw commands are identical every frame while the picture underneath is not. Nothing in the tree can notice that, which is why it has to be declared.
///
/// Hold one for as long as the region is on screen; dropping it lets the loop go back to sleep.
pub struct Continuous(());

impl Continuous {
    /// Starts requesting frames; they continue until the returned value is dropped.
    pub fn new() -> Self {
        REGISTRY.with(|r| r.borrow_mut().continuous += 1);
        Self(())
    }
}

impl Default for Continuous {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Continuous {
    fn drop(&mut self) {
        REGISTRY.with(|r| {
            let mut reg = r.borrow_mut();
            reg.continuous = reg.continuous.saturating_sub(1);
        });
    }
}

/// Whether any [`Continuous`] region is alive. The runner keeps scheduling frames while it is true, and moves the content generation so the renderer cannot mistake identical commands for an identical frame.
pub fn has_continuous() -> bool {
    REGISTRY.with(|r| r.borrow().continuous > 0)
}

/// Drop all registered animations; parallels reactive `reset_runtime` on tree teardown / hot reload.
pub fn reset() {
    REGISTRY.with(|r| {
        let mut reg = r.borrow_mut();
        reg.entries.clear();
        // The guards themselves live in the tree being torn down, and their `Drop` would saturate at zero against a counter this reset had already cleared. Clearing it here keeps a reload from leaving a phantom region scheduling frames forever.
        reg.continuous = 0;
    });
}

/// Set the global time scale. 1.0 is normal; 0.0 makes animations jump instantly to their targets; values in between slow motion down. Negative inputs clamp to 0.0.
pub fn set_scale(scale: f32) {
    REGISTRY.with(|r| r.borrow_mut().scale = scale.max(0.0));
}

/// The time scale [`set_scale`] last set. Reduced motion does not change it: it zeroes the scale [`tick`] hands each animation instead, so an application's own scale is still there when the user turns the preference off.
pub fn scale() -> f32 {
    REGISTRY.with(|r| r.borrow().scale)
}

/// Whether reduced motion zeroes the time scale, which it does unless an application says otherwise. Reduced motion is the app's override while it sets one (`set_reduced_motion_override`), the user's system preference otherwise.
///
/// With it on and the preference set, every animation jumps to its end as a zero [`set_scale`] would, while momentum a gesture set going (see [`Tickable::reducible`]) keeps moving. Turn it off only for an application that tones its motion down itself, by reading `use_reduced_motion` and choosing gentler animations: an application that simply prefers its animations is overriding the user.
pub fn follow_reduced_motion(follow: bool) {
    REGISTRY.with(|r| r.borrow_mut().follow_reduced_motion = follow);
}

/// Whether [`follow_reduced_motion`] is on.
pub fn follows_reduced_motion() -> bool {
    REGISTRY.with(|r| r.borrow().follow_reduced_motion)
}

/// Whether an animation the user's preference may cut short jumps to its end on the next frame: the time scale is zero, or reduced motion is followed and preferred. What a node about to play an exit asks, so it leaves at once rather than drawing one more frame on its way out.
pub fn plays_instantly() -> bool {
    let (scale, follow) = REGISTRY.with(|r| {
        let reg = r.borrow();
        (reg.scale, reg.follow_reduced_motion)
    });
    scale <= 0.0 || (follow && preferences_core::reduced_motion() == Some(true))
}

#[cfg(test)]
pub(crate) fn tick_at(at: Instant) {
    reactive_core::advance_clock_to(at, reactive_core::wall_now());
    tick();
}

#[cfg(test)]
#[path = "ticker.test.rs"]
mod tests;

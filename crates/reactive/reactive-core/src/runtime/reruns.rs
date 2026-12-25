//! Development builds alone: which effects are running, and whether one that runs again makes a handle its owner keeps.

use super::owner::owning_id;
use super::{EffectId, MadeAt, RUNTIME, Runtime};

/// One effect on the call stack.
pub(crate) struct Running {
    effect: EffectId,
    is_rerun: bool,
}

/// Notes that `effect` runs, until [`leave`].
pub(super) fn enter(rt: &mut Runtime, effect: EffectId) {
    let is_rerun = rt
        .effects
        .get_mut(effect)
        .is_some_and(|entry| std::mem::replace(&mut entry.has_run, true));
    rt.running.push(Running { effect, is_rerun });
}

pub(super) fn leave(rt: &mut Runtime) {
    rt.running.pop();
}

/// Says so when the handle just `made_at` a place was made by an effect running again, for the owner that keeps the effect: each run leaves one more, and none goes before the effect does. Once per effect and place.
pub(super) fn warn_of_a_handle_per_run(made_at: MadeAt) {
    let effect = RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let effect = rt.running.last().filter(|run| run.is_rerun)?.effect;
        let entry = rt.effects.get(effect)?;
        let (owner, effect_made_at) = (entry.owner?, entry.made_at);
        let piles_up = owning_id(&mut rt) == Some(owner);
        (piles_up && rt.piling_up.insert((effect, made_at))).then_some(effect_made_at)
    });
    if let Some(effect) = effect {
        tracing::warn!(
            "the effect made at {effect} makes a handle at {made_at} each time it runs, and its owner keeps them all until it goes — make it once, before the effect, or under an owner of the run's own"
        );
    }
}

#[cfg(test)]
#[path = "reruns.test.rs"]
mod tests;

//! Checks a law over generated inputs: what has to hold for every input, usually that the code under test agrees with a reference model, judged on many inputs instead of the few a person writes out.
//!
//! The inputs are the same on every run, so a change never fails for an input it did not add. `PROPTEST_RNG_SEED` asks for others and `TELAR_GENERATED_SCALE` for that many times more, as the nightly run does. A law that fails is reported with the smallest input found that breaks it and the command that repeats the run.

#![warn(missing_docs)]

use std::fmt::{Debug, Display};
use std::num::NonZeroU32;
use std::panic::{AssertUnwindSafe, Location, catch_unwind};
use std::str::FromStr;

use proptest::test_runner::{Config, RngSeed, TestError, TestRunner};

pub use proptest::prelude::{Just, Strategy, any};
pub use proptest::{collection, prop_oneof};

const SEED_VAR: &str = "PROPTEST_RNG_SEED";
const SCALE_VAR: &str = "TELAR_GENERATED_SCALE";
const DEFAULT_SEED: u64 = 0;
const MIRI_CASES: u32 = 8;
const SHRINK_STEPS: u32 = 10_000;
// Each step judges the law once more, and an input Miri refutes is made smaller by the same test without it.
const MIRI_SHRINK_STEPS: u32 = 16;
const FILTERED_OUT: u32 = 65_536;

/// Runs `holds` on `cases` generated inputs, and panics with the smallest one found that makes it panic.
///
/// `holds` answers for its input alone: whatever it shares with the thread, a runtime included, it puts back first.
#[track_caller]
pub fn law<T: Debug>(cases: u32, input: impl Strategy<Value = T>, holds: impl Fn(T)) {
    let location = Location::caller();
    let run = Run::from_env();
    let mut runner = TestRunner::new(Config {
        cases: run.cases(cases),
        rng_seed: RngSeed::Fixed(run.seed),
        failure_persistence: None,
        max_shrink_iters: if cfg!(miri) {
            MIRI_SHRINK_STEPS
        } else {
            SHRINK_STEPS
        },
        max_local_rejects: run.scaled(FILTERED_OUT),
        ..Config::default()
    });
    let outcome = runner.run(&input, |input| {
        holds(input);
        Ok(())
    });
    match outcome {
        Ok(()) => {}
        Err(TestError::Abort(reason)) => {
            panic!(
                "the law at {location} was not judged, its inputs were rejected: {reason}\n{}",
                run.repeated()
            )
        }
        Err(TestError::Fail(reason, input)) => {
            let shown = format!("{input:?}");
            // Judged once more because the runner silences panics, and only this one prints where it was raised.
            let again = catch_unwind(AssertUnwindSafe(|| holds(input)));
            let unsteady = match again {
                Err(_) => "",
                Ok(()) => {
                    "\nIt held when judged once more: the law depends on something besides its input."
                }
            };
            panic!(
                "the law at {location} does not hold for this input, the smallest found:\n{shown}\n{reason}{unsteady}\n{}",
                run.repeated()
            )
        }
    }
}

struct Run {
    seed: u64,
    scale: NonZeroU32,
}

impl Run {
    fn from_env() -> Self {
        Self {
            seed: read_var(SEED_VAR).unwrap_or(DEFAULT_SEED),
            scale: read_var(SCALE_VAR).unwrap_or(NonZeroU32::MIN),
        }
    }

    fn cases(&self, cases: u32) -> u32 {
        if cfg!(miri) {
            cases.min(MIRI_CASES)
        } else {
            self.scaled(cases)
        }
    }

    fn scaled(&self, count: u32) -> u32 {
        count.saturating_mul(self.scale.get())
    }

    fn repeated(&self) -> String {
        let Self { seed, scale } = self;
        let cargo = if cfg!(miri) { "cargo miri" } else { "cargo" };
        let mut command = format!("{SEED_VAR}={seed} {SCALE_VAR}={scale} {cargo} test");
        if let Ok(package) = std::env::var("CARGO_PKG_NAME") {
            command.push_str(&format!(" -p {package}"));
        }
        if let Some(test) = std::thread::current().name() {
            command.push_str(&format!(" -- --exact {test}"));
        }
        // Nothing tells a running test which features it was built with.
        format!(
            "Repeat it with: {command}\nadding the `--features` this run was built with, if any"
        )
    }
}

fn read_var<V: FromStr<Err: Display>>(name: &str) -> Option<V> {
    let value = std::env::var_os(name)?;
    let value = value.to_string_lossy();
    Some(
        value
            .parse()
            .unwrap_or_else(|error| panic!("{name} is `{value}`: {error}")),
    )
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "lib.model.test.rs"]
mod model_tests;

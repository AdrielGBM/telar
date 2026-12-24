use std::cell::{Cell, RefCell};

use test_process::OwnProcess;

use super::*;

const INPUTS_VAR: &str = "TELAR_TEST_INPUTS";

fn failure_of(judge: impl FnOnce()) -> String {
    let failure = catch_unwind(AssertUnwindSafe(judge)).expect_err("the law was refuted");
    *failure.downcast::<String>().expect("a formatted message")
}

fn inputs_of(cases: u32) -> Vec<u64> {
    let seen = RefCell::new(Vec::new());
    law(cases, any::<u64>(), |input| seen.borrow_mut().push(input));
    seen.into_inner()
}

#[test]
fn a_law_that_fails_is_reported_with_the_smallest_input_that_breaks_it() {
    let message = failure_of(|| {
        law(256, 0..1000u32, |input| {
            assert!(input < 10, "{input} is too much");
        })
    });
    assert!(message.contains("\n10\n10 is too much\n"), "{message}");

    let message = failure_of(|| {
        law(256, collection::vec(any::<u8>(), 0..50), |input| {
            assert!(input.len() < 2, "{} of them", input.len());
        })
    });
    assert!(message.contains("\n[0, 0]\n"), "{message}");
}

/// What repeats the law of [`a_report_names_the_law_and_the_command_that_repeats_it`] in its own process.
const REPEATED: &str = "PROPTEST_RNG_SEED=7 TELAR_GENERATED_SCALE=3 cargo test -p telar-test-generated -- --exact tests::a_report_names_the_law_and_the_command_that_repeats_it\nadding the `--features` this run was built with, if any";

#[test]
fn a_report_names_the_law_and_the_command_that_repeats_it() {
    let mut own = OwnProcess::new(
        module_path!(),
        "a_report_names_the_law_and_the_command_that_repeats_it",
    );
    own.env(SEED_VAR, "7").env(SCALE_VAR, "3");
    own.run(|| {
        let message = failure_of(|| law(16, any::<u8>(), |_| panic!("never holds")));
        let line = line!() - 1;
        assert!(
            message.contains(&format!("{}:{line}:", file!())),
            "{message}"
        );
        assert!(message.contains(REPEATED), "{message}");
    });
}

#[test]
fn a_law_that_holds_the_second_time_is_said_to_depend_on_more_than_its_input() {
    let judged = Cell::new(false);
    let message = failure_of(|| {
        law(1, Just(()), |()| {
            assert!(judged.replace(true), "the first time");
        })
    });
    assert!(message.contains("something besides its input"), "{message}");
}

#[test]
fn a_law_is_judged_on_the_same_inputs_every_time() {
    let first = inputs_of(32);
    assert_eq!(first, inputs_of(32));
}

#[test]
fn another_seed_gives_other_inputs_and_a_scale_that_many_times_more() {
    let mut own = OwnProcess::new(
        module_path!(),
        "another_seed_gives_other_inputs_and_a_scale_that_many_times_more",
    );
    own.env(SEED_VAR, "20261224")
        .env(SCALE_VAR, "4")
        .env(INPUTS_VAR, format!("{:?}", inputs_of(8)));
    own.run(|| {
        let inputs = inputs_of(8);
        assert_eq!(inputs.len(), 32);
        let before = std::env::var(INPUTS_VAR).expect("the inputs of the usual seed");
        assert_ne!(format!("{:?}", &inputs[..8]), before);
    });
}

#[test]
fn a_seed_that_is_no_number_is_refused() {
    let mut own = OwnProcess::new(module_path!(), "a_seed_that_is_no_number_is_refused");
    own.env(SEED_VAR, "nightly");
    own.run(|| {
        let message = failure_of(|| law(1, any::<u8>(), |_| {}));
        assert!(
            message.contains("PROPTEST_RNG_SEED is `nightly`"),
            "{message}"
        );
    });
}

#[test]
fn a_filter_that_lets_enough_through_does_at_any_scale() {
    let mut own = OwnProcess::new(
        module_path!(),
        "a_filter_that_lets_enough_through_does_at_any_scale",
    );
    own.env(SCALE_VAR, "40");
    own.run(|| {
        let judged = Cell::new(0);
        let one_in_sixteen = any::<u32>().prop_filter("a multiple of 16", |n| n % 16 == 0);
        law(256, one_in_sixteen, |_| judged.set(judged.get() + 1));
        assert_eq!(judged.get(), 256 * 40);
    });
}

#[test]
fn a_law_whose_inputs_are_all_filtered_out_is_reported_with_the_command_that_repeats_it() {
    let nothing = any::<u8>().prop_filter("none will do", |_| false);
    let message = failure_of(|| law(1, nothing, |_| {}));
    assert!(message.contains("was not judged"), "{message}");
    assert!(
        message.contains("cargo test -p telar-test-generated -- --exact"),
        "{message}"
    );
}

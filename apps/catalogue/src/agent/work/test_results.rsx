[logic]
use crate::agent::parts::state::State;
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};
use crate::agent::work::stack_trace::{StackTraceProps, stack_trace};

use super::samples::{SUITES, cases};
use super::timeline::{Standing, TESTS, Work};

pub struct Props {
    pub work: Work,
}

let work = props.work;
let open = signal(true);
let standing = memo(move || work.standing(TESTS));
let failed = SUITES.iter().map(|suite| suite.failed()).sum::<usize>();
let label = move || match standing.get() {
    Standing::Done => format!(
        "{} {}",
        t!("tests.ran", count = cases()),
        t!("tests.failed", count = failed)
    ),
    Standing::Stopped(_) => t!("tests.stopped"),
    _ => t!("tests.running"),
};
let state = move || match standing.get() {
    Standing::Done => State::Work(WorkStatus::Failed),
    other => other.state(),
};
let of_case = |failed: bool| {
    if failed {
        WorkStatus::Failed
    } else {
        WorkStatus::Done
    }
};

[view]
if $standing.has_begun()
    collapsible open:open
        activity_item slot:"trigger" label:(label()) status:(state().status())
            state_mark slot:"leading" state:(state())
        if $standing.is_running()
            box pad_start:32 pad_y:8
                progress label:t!("tests.running") label_hidden value:($standing.share()) size:small
        if $standing == Standing::Done
            activity
                for suite in SUITES.iter() key suite.file
                    let suite = suite.peek()
                    collapsible open:(signal(suite.failed() > 0))
                        activity_item slot:"trigger" label:(suite.file) detail:t!("tests.passed_of", passed = suite.cases.len() - suite.failed(), of = suite.cases.len()) status:(of_case(suite.failed() > 0))
                        activity
                            for case in suite.cases.iter() key case.name
                                let case = case.peek()
                                if let Some(failure) = &case.failure
                                    collapsible open:(signal(true))
                                        activity_item slot:"trigger" label:(case.name) status:WorkStatus::Failed
                                            mark slot:"leading" name:Mark::Close
                                        stack_trace failure:failure
                                else
                                    activity_item label:(case.name)
                                        mark slot:"leading" name:Mark::Check

[logic]
use crate::agent::parts::copy_button::{CopyButtonProps, copy_button};
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};

use super::timeline::{CALL, COMMAND, LOOK, READ, Stage, Standing, TESTS, Work};

pub struct Props {
    pub work: Work,
}

const STAGES: [Stage; 5] = [LOOK, READ, CALL, COMMAND, TESTS];

let work = props.work;
let open = signal(true);
let label = |at: usize| match at {
    0 => t!("plan.search"),
    1 => t!("plan.read"),
    2 => t!("plan.fix"),
    3 => t!("plan.build"),
    _ => t!("plan.test"),
};
let written = move || {
    let steps = (0..STAGES.len()).map(|at| format!("{}. {}", at + 1, label(at)));
    steps.collect::<Vec<_>>().join("\n")
};
let done = memo(move || {
    let done = STAGES
        .iter()
        .filter(|stage| work.standing(**stage) == Standing::Done);
    done.count()
});

[view]
col gap:4 min_width:0
    text "{t!(\"plan.words\")}" color:$theme.muted
    collapsible open:open
        row slot:"trigger" align:center gap:4
            activity_item label:t!("plan.title") detail:t!("plan.done", done = $done, of = STAGES.len()) grow:1 min_width:0
            copy_button label:t!("plan.copy") text:(written())
        activity
            for (at, stage) in STAGES.into_iter().enumerate() key *at
                activity_item label:(label(at.peek())) status:(work.standing(stage.peek()).status())
                    state_mark slot:"leading" state:(work.standing(stage.peek()).state())

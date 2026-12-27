[logic]
use crate::agent::parts::state::State;
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};
use telar_i18n::format_number;

use super::timeline::{DELEGATE, Standing, Work};

pub struct Props {
    pub work: Work,
}

let work = props.work;
let open = signal(true);
let standing = memo(move || work.standing(DELEGATE));
let label = move || match standing.get() {
    Standing::Done => t!("subagent.ran"),
    Standing::Stopped(_) => t!("subagent.stopped"),
    _ => t!("subagent.running"),
};
let detail = move || {
    (standing.get() == Standing::Done).then(|| {
        t!(
            "time.seconds",
            seconds = format_number(DELEGATE.lasts.as_secs() as u32)
        )
    })
};
let compared = move || match standing.get() {
    Standing::Running(share) if share >= 0.6 => State::Work(WorkStatus::Done),
    other => other.state(),
};

[view]
if $standing.has_begun()
    collapsible open:open
        activity_item slot:"trigger" label:(label()) detail:(detail()) status:($standing.status())
            state_mark slot:"leading" state:($standing.state())
        col gap:8 pad_start:32 pad_y:4 min_width:0
            text "{t!(\"subagent.task\")}"
            row gap:4 wrap
                tag label:"Harbor Small" size:small tone:neutral
                    icon slot:"leading" name:"lucide:bot" icon_size:12
                tag label:t!("subagent.search") size:small tone:neutral variant:outline
                tag label:t!("subagent.read") size:small tone:neutral variant:outline
            activity
                activity_item label:t!("subagent.compared") status:(compared().status())
                    state_mark slot:"leading" state:(compared())
                if $standing.share() >= 0.6
                    activity_item label:t!("subagent.checked") status:($standing.status())
                        state_mark slot:"leading" state:($standing.state())
            if $standing == Standing::Done
                markdown source:t!("subagent.answer")

[logic]
use super::state::State;

pub struct Props {
    #[props(into)]
    pub state: Reactive<State>,
}

let state = props.state;

[view]
match $state
    State::Work(WorkStatus::Running)
        spinner label:t!("state.running") label_hidden
    State::Work(WorkStatus::Done)
        mark name:Mark::Check
    State::Work(WorkStatus::Pending)
        mark name:Mark::Ring
    State::Work(WorkStatus::Failed)
        mark name:Mark::Danger
    State::Denied
        icon name:"lucide:ban" icon_size:14
    State::Expired
        icon name:"lucide:clock" icon_size:14
    State::Stopped
        icon name:"lucide:square" icon_size:14

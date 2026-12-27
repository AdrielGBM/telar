[logic]
use crate::agent::parts::state::State;
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};
use telar_i18n::format_number;

pub struct Props {
    #[props(into)]
    pub thought: Reactive<String>,
    #[props(into)]
    pub running: Reactive<bool>,
    #[props(into)]
    pub seconds: Reactive<u32>,
}

let (thought, running, seconds) = (props.thought, props.running, props.seconds);
let open = signal(running.get());
let moved = signal(false);
effect(move || {
    let running = running.get();
    if !moved.peek() {
        open.set(running);
    }
});
let has_words = memo(move || !thought.get().is_empty());
let label = move || {
    if running.get() {
        t!("reasoning.thinking")
    } else {
        t!("reasoning.thought")
    }
};
let detail = move || {
    (!running.get() && seconds.get() > 0)
        .then(|| t!("time.seconds", seconds = format_number(seconds.get())))
};
let status = move || {
    if running.get() {
        WorkStatus::Running
    } else {
        WorkStatus::Done
    }
};

[view]
activity
    if $has_words
        collapsible open:open on_change:(move |_| moved.set(true))
            activity_item slot:"trigger" label:(label()) detail:(detail()) status:(status())
                state_mark slot:"leading" state:(State::Work(status()))
            box pad_start:32 pad_bottom:8
                text "{$thought}" color:$theme.muted
    else
        activity_item label:(label()) detail:(detail()) status:(status())
            state_mark slot:"leading" state:(State::Work(status()))

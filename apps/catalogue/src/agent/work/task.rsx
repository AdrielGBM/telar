[logic]
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};

use super::timeline::Standing;

pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(into)]
    pub step: Reactive<String>,
    pub file: &'static str,
    pub line: u32,
    #[props(into)]
    pub standing: Reactive<Standing>,
}

let (label, step, standing) = (props.label, props.step, props.standing);
let (file, line) = (props.file, props.line);
let running = memo(move || standing.get().is_running());
let open = signal(running.peek());
let moved = signal(false);
effect(move || {
    let running = running.get();
    if !moved.peek() {
        open.set(running);
    }
});
let open_file = move |_: Press| {
    open_source(&telar::backend::SourceSpot {
        file: file.to_owned(),
        line,
        columns: None,
    });
};

[view]
collapsible open:open on_change:(move |_| moved.set(true))
    activity_item slot:"trigger" label:$label status:($standing.status())
        state_mark slot:"leading" state:($standing.state())
    activity
        if $standing.has_begun()
            col presence:fade
                activity_item label:$step
                activity_item label:file detail:(format!("{line}")) on_press:open_file

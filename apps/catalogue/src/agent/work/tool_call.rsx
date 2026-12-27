[logic]
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};

use super::call::Call;

pub struct Props {
    #[props(into)]
    pub tool: Reactive<String>,
    #[props(into)]
    pub state: Reactive<Call>,
    #[props(into, default)]
    pub arguments: Reactive<String>,
    #[props(into, default)]
    pub output: Reactive<String>,
    #[props(default)]
    pub open: bool,
}

const LINES_AT_ONCE: usize = 8;
const OUTPUT_HEIGHT: f32 = 180.0;

let (tool, state, arguments, output) = (props.tool, props.state, props.arguments, props.output);
let open = signal(props.open);
let label = move || state.get().words(&tool.get());
let has_arguments = memo(move || !arguments.get().is_empty());
let has_output = memo(move || !output.get().is_empty());
let is_long = memo(move || output.get().lines().count() > LINES_AT_ONCE);
let went_wrong = move || state.get().status() == WorkStatus::Failed;

[view]
if $has_arguments
    collapsible open:open
        activity_item slot:"trigger" label:(label()) status:($state.status())
            state_mark slot:"leading" state:($state.state())
        col gap:8 pad_start:32 pad_y:8 min_width:0
            code_view label:t!("call.arguments_of", tool = $tool) title:t!("call.arguments") code:$arguments line_numbers:false wrap
            if $has_output
                code_view label:t!("call.output_of", tool = $tool) title:t!("call.output") code:$output line_numbers:false wrap max_height:OUTPUT_HEIGHT tone:(if went_wrong() { Tone::Danger } else { Tone::Neutral })
            if $is_long
                drawer title:(label()) side:Side::End size:large
                    button slot:"trigger" label:t!("call.whole_output") size:small variant:outline tone:ink align_self:start
                    code_view label:t!("call.whole_output_of", tool = $tool) code:$output line_numbers:false wrap
else
    activity_item label:(label()) status:($state.status())
        state_mark slot:"leading" state:($state.state())

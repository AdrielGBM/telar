[logic]
use crate::agent::parts::copy_button::{CopyButtonProps, copy_button};
use crate::agent::parts::state::State;
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};

use super::samples::{COMMAND, COMMAND_OUTPUT};
use super::timeline::{COMMAND as STAGE, Standing, Work};

pub struct Props {
    pub work: Work,
}

let work = props.work;
let open = signal(true);
let cleared = signal(0usize);
let standing = memo(move || work.standing(STAGE));
let written =
    memo(move || (standing.get().share() * COMMAND_OUTPUT.len() as f32).ceil() as usize);
let output = move || {
    let shown = cleared.get().min(written.get())..written.get();
    COMMAND_OUTPUT[shown].join("\n")
};
let label = move || match standing.get() {
    Standing::Done => t!("command.exited", command = COMMAND, code = 1),
    Standing::Stopped(_) => t!("command.stopped", command = COMMAND),
    _ => t!("command.running", command = COMMAND),
};
let state = move || match standing.get() {
    Standing::Done => State::Work(WorkStatus::Failed),
    other => other.state(),
};

[view]
if $standing.has_begun()
    collapsible open:open
        row slot:"trigger" align:center gap:4
            activity_item label:(label()) status:(state().status()) grow:1 min_width:0
                state_mark slot:"leading" state:(state())
            copy_button label:t!("command.copy") text:(output())
            button label:t!("command.clear") icon:Mark::Close size:small variant:ghost tone:ink on_press:(move |_| cleared.set(written.peek()))
        box pad_start:32 pad_y:4 min_width:0
            code_view label:t!("command.output") code:(output()) language:(CodeLanguage::Grammar(Grammar::terminal())) line_numbers:false copyable:false wrap follow_end max_height:120

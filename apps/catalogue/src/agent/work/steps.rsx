[logic]
use crate::agent::parts::state_mark::{StateMarkProps, state_mark};

use super::samples::{HANDLE_CODE, SITES};
use super::timeline::{LOOK, READ, Stage, Work};

pub struct Props {
    pub work: Work,
}

let work = props.work;
let open = signal(true);
let status = move |stage: Stage| work.standing(stage).status();
let found = memo(move || {
    let share = work.standing(LOOK).share();
    (share * SITES.len() as f32).floor() as usize
});

[view]
if work.standing(LOOK).has_begun()
    collapsible open:open
        activity_item slot:"trigger" label:t!("steps.looked") status:(status(READ))
            state_mark slot:"leading" state:(work.standing(READ).state())
        activity
            activity_item label:t!("steps.searched") detail:t!("steps.results", count = $found) status:(status(LOOK))
                icon slot:"leading" name:"lucide:globe" icon_size:14
            row gap:4 wrap pad_start:32 pad_y:4
                for site in SITES.iter().take($found) key **site
                    tag label:(site.peek().to_string()) size:small variant:outline tone:neutral
            if work.standing(READ).has_begun()
                activity_item label:t!("steps.read") detail:"src/handles.rs" status:(status(READ))
                    icon slot:"leading" name:"lucide:file-text" icon_size:14
                box pad_start:32 pad_y:4 min_width:0
                    code_view label:t!("steps.code") code:HANDLE_CODE language:CodeLanguage::Rust first_line:41

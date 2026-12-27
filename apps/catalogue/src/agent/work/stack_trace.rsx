[logic]
use crate::agent::parts::copy_button::{CopyButtonProps, copy_button};

use super::samples::{Failure, Frame};

pub struct Props {
    pub failure: &'static Failure,
}

let failure = props.failure;
let own = || failure.frames.iter().filter(|frame| frame.is_own);
let others = || failure.frames.iter().filter(|frame| !frame.is_own);
let folded = signal(false);
let place = |frame: &Frame| format!("{}  {}", frame.function, frame.place());

[view]
col gap:4 pad_start:32 pad_y:8 min_width:0 selectable
    row align:start gap:4
        text "{failure.message}" grow:1 min_width:0 font_family:$theme.font_family_mono() font_size:13 color:$theme.error
        copy_button label:t!("trace.copy") text:(failure.written())
    for frame in own() key frame.line
        let frame = frame.peek()
        activity_item label:(frame.function) detail:(frame.place()) size:small
                on_press:(move |_| { open_source(&frame.spot()); })
    collapsible open:folded
        activity_item slot:"trigger" label:t!("trace.dependencies", count = others().count()) size:small
        for frame in others() key frame.line
            box pad_start:32
                text "{place(&$frame)}" font_family:$theme.font_family_mono() font_size:12 color:$theme.muted

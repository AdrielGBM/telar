[logic]
use super::state::Session;

pub struct Props {
    pub session: Session,
}

let session = props.session;
let waiting = session.waiting;

[view]
if !$waiting.is_empty()
    col gap:4
        text "{t!(\"waiting.count\", count = $waiting.len())}" font_size:13 color:$theme.muted
        col gap:4 role:list a11y_label:t!("waiting.label")
            for message in $waiting key message.id
                row role:listitem align:center gap:4 pad_start:12 pad_end:4 pad_y:4 radius:$theme.radius_item() fill:$theme.surface_alt stroke:$theme.border
                    text "{$message.said}" grow:1 min_width:0 max_lines:1 ellipsis
                    button label:t!("waiting.edit") icon:"lucide:pencil" size:small variant:ghost tone:ink
                            on_press:(move |_| session.edit_waiting(&message.peek()))
                    button label:t!("waiting.send_now") icon:"lucide:arrow-up" size:small variant:ghost tone:ink
                            on_press:(move |_| session.send_now(message.peek()))
                    button label:t!("waiting.remove") icon:Mark::Close size:small variant:ghost tone:ink
                            on_press:(move |_| session.remove_waiting(message.peek().id))

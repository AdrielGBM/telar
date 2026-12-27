[logic]
use telar_i18n::format_number;

use super::state::{CONTEXT_LIMIT, Session};

pub struct Props {
    pub session: Session,
}

let session = props.session;
let used = memo(move || session.context_used());
let share = move || used.get() as f32 / CONTEXT_LIMIT as f32;
let label = move || {
    t!(
        "context.label",
        percent = format_number((share() * 100.0).round() as u32)
    )
};
let detail = move || {
    t!(
        "context.detail",
        used = format_number(used.get()),
        limit = format_number(CONTEXT_LIMIT),
    )
};
let held = signal(false);

[view]
hover_card label:t!("context.title") held_open:held side:Side::Above
    button slot:"trigger" label:(label()) size:small variant:ghost tone:ink on_press:(move |_| held.toggle())
    col gap:8 width:220
        progress label:t!("context.title") value:(share()) size:small
        text "{detail()}" font_size:13 color:$theme.muted

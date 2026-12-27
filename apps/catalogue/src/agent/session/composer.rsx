[logic]
use crate::agent::session::context_used::{ContextUsedProps, context_used};
use crate::agent::session::waiting_messages::{WaitingMessagesProps, waiting_messages};
use telar::files::{FileDialog, open_files};

use super::samples;
use super::state::Session;

pub struct Props {
    pub session: Session,
}

let session = props.session;
let files = session.files;
let model = signal(Some("harbor-large"));
let effort = signal(Some("balanced"));
let attach = move |_: Press| {
    open_files(FileDialog::new(), move |picked| {
        session.files.update(|files| files.extend(picked));
    });
};
let frameless = |style: RectStyle, _: Rect| RectStyle {
    fill: None,
    border: None,
    ..style
};

[view]
col gap:8 width:100% max_width:720
    waiting_messages session:session
    if session.turns.with(Vec::is_empty)
        scroll a11y_label:t!("composer.suggestions") width:100% fade_edges drag_scrolls wheel_scrolls_sideways
            row gap:8
                for suggestion in samples::sample().suggestions key suggestion.words
                    button label:(suggestion.peek().label) size:small variant:outline tone:ink
                            on_press:(move |_| session.suggest(suggestion.peek().words))
    form label:t!("composer.label") on_submit:(move || session.send())
        text_input label:t!("composer.message") label_hidden placeholder:t!("composer.placeholder") value:(session.draft)
                rows:1 max_rows:8 multiline enter_key:EnterKey::Submits track_focus_id:session.field width:100%
            attachment_group slot:"header" label:t!("composer.files") shown:(session.files.with(|files| !files.is_empty()))
                for file in $files key file.name().to_owned()
                    attachment file:(file.peek()) size:small on_remove:(move || session.files.update(|files| files.retain(|other| other != &file.peek())))
            row slot:"footer" align:center gap:4 wrap
                button label:t!("composer.attach") icon:"lucide:paperclip" size:small variant:ghost tone:ink on_press:attach
                select label:t!("composer.model") label_hidden value:model size:small width:136 style:frameless
                    icon slot:"leading" name:"lucide:bot" icon_size:14 color:$theme.muted
                    group label:"Harbor"
                        option value:"harbor-large" label:"Harbor Large"
                        option value:"harbor-small" label:"Harbor Small"
                    group label:"Quarry"
                        option value:"quarry-2" label:"Quarry 2"
                select label:t!("composer.effort") label_hidden value:effort size:small width:136 style:frameless
                    icon slot:"leading" name:"lucide:brain" icon_size:14 color:$theme.muted
                    option value:"quick" label:t!("effort.quick")
                    option value:"balanced" label:t!("effort.balanced")
                    option value:"deep" label:t!("effort.deep")
                row grow:1 align:center justify:end gap:4
                    context_used session:session
                    if session.is_answering()
                        button label:t!("composer.stop") icon:"lucide:square" size:small variant:outline tone:ink on_press:(move |_| session.stop())
                    button label:t!("composer.send") icon:"lucide:arrow-up" size:small submit disabled:(!session.can_send())

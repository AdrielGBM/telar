[logic]
use crate::chat::message_view::{MessageViewProps, message_view};

use super::state::{Chat, Group, Person};
use super::words;

pub struct Props {
    #[props(into)]
    pub group: Reactive<Group>,
    pub chat: Chat,
}

let (group, chat) = (props.group, props.chat);
let from = group.get().from;
let is_yours = from == Person::You;
let at = group.get().messages[0].at;

[view]
row gap:8 align:start min_width:0
    if !is_yours
        avatar label:(words::name(from)) size:small a11y:hidden
    col gap:4 grow:1 min_width:0 align:(if is_yours { AlignItems::END } else { AlignItems::START })
        row gap:8 align:center
            text "{words::name(from)}" font_weight:semibold
            text "{words::time(at)}" font_size:12 color:$theme.muted
        bubble_group width:100%
            for message in $group.messages key message.id
                message_view message:message chat:chat

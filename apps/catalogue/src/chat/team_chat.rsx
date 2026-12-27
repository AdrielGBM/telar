[logic]
use crate::chat::message_group::{MessageGroupProps, message_group};
use crate::chat::typing::{TypingProps, typing};

use super::state::{Chat, FIRST_NEW};
use super::words;

const PAD: f32 = 16.0;

pub struct Props {
    pub chat: Chat,
}

let chat = props.chat;
let rooms = SidebarContext::new();
let (following, has_earlier, is_loading_earlier) =
    (chat.following, chat.has_earlier, chat.is_loading_earlier);
let typing_now = chat.typing;
let answered = memo(move || chat.answering.get().and_then(|id| chat.message(id)));

[view]
sidebar label:t!("chat.rooms") context:rooms
    sidebar_group label:t!("chat.channels")
        sidebar_item label:t!("chat.poster") icon:"lucide:message-square" current on_press:(|_| {})
        sidebar_item label:t!("chat.library") icon:"lucide:message-square" on_press:(|_| {})
            tag slot:"trailing" label:"3" size:small tone:accent
    sidebar_group label:t!("chat.people")
        sidebar_item label:t!("chat.mira") on_press:(|_| {})
            avatar slot:"trailing" label:t!("chat.mira") size:small a11y:hidden
    col slot:"page" height:100% min_width:0
        row align:center gap:8 pad_x:12 pad_y:8 shrink:0 stroke:$theme.border stroke_width_bottom:1
            sidebar_trigger sidebar:rooms
            text "{t!(\"chat.poster\")}" role:(Role::Heading(HeadingLevel::One)) font_size:16 font_weight:$theme.font_weight_strong() grow:1 min_width:0 max_lines:1 ellipsis
            avatar label:t!("chat.mira") size:small indicator:t!("chat.online") indicator_tone:success
            avatar label:t!("chat.tomas") size:small
        box grow:1 min_height:0
            scroll width:100% height:100% follow_end following:following open_at:end arrival_margin_top:PAD fade_edges
                col role:log a11y_label:t!("chat.messages") gap:16 pad:PAD min_width:0
                    if $has_earlier
                        button label:t!("chat.earlier") variant:ghost tone:ink size:small align_self:center loading:$is_loading_earlier
                                on_press:(move |_| chat.load_earlier())
                    separator
                        text "{t!(\"chat.today\")}"
                    for group in chat.groups() key group.id()
                        col gap:16 min_width:0
                            if group.peek().id() == FIRST_NEW
                                separator
                                    text "{t!(\"chat.new\")}" color:$theme.primary
                            message_group group:group chat:chat
                    if let Some(person) = $typing_now
                        typing name:(words::name($person))
            if !$following
                box absolute inset_bottom:12 width:100% align:center justify:center
                    button label:t!("chat.latest") icon:Mark::ChevronDown size:small variant:outline on_press:(move |_| following.set(true))
        box pad:12 shrink:0
            form label:t!("chat.write") on_submit:(move || chat.send())
                text_input label:t!("chat.message") label_hidden placeholder:t!("chat.placeholder") value:(chat.draft) multiline rows:1 max_rows:6
                        enter_key:EnterKey::Submits track_focus_id:chat.field width:100%
                    row slot:"header" align:center gap:8 shown:($answered.is_some())
                        icon name:"lucide:reply" icon_size:14 color:$theme.muted
                        text "{$answered.as_ref().map(words::words).unwrap_or_default()}" grow:1 min_width:0 max_lines:1 ellipsis color:$theme.muted
                        button label:t!("chat.end_answer") icon:Mark::Close size:small variant:ghost tone:ink on_press:(move |_| chat.answer(None))
                    row slot:"footer" align:center justify:end
                        button label:t!("chat.send") icon:"lucide:arrow-up" size:small submit disabled:(!chat.can_send())

[logic]
use super::state::{Chat, Delivery, Message, Person};
use super::words;

pub struct Props {
    #[props(into)]
    pub message: Reactive<Message>,
    pub chat: Chat,
}

let (message, chat) = (props.message, props.chat);
let id = message.get().id;
let is_yours = message.get().from == Person::You;
let answered = message.get().answers;
let quoted = move || {
    let quoted = answered.and_then(|id| chat.message(id));
    quoted.map(|quoted| format!("{}: {}", words::name(quoted.from), words::words(&quoted)))
};
let likes = memo(move || message.get().likes);
let count = move || likes.get().others + u32::from(likes.get().yours);
let liked = chat.messages.bind(
    move |messages| {
        messages
            .iter()
            .any(|message| message.id == id && message.likes.yours)
    },
    move |messages, on| {
        if let Some(message) = messages.iter_mut().find(|message| message.id == id) {
            message.likes.yours = on;
        }
    },
);
let delivery = memo(move || message.get().delivery);

[view]
col gap:4 min_width:0 width:100% align:(if is_yours { AlignItems::END } else { AlignItems::START }) page_anchor:(Message::anchor(id)) silent:($message.is_past)
    if let Some(answered) = answered
        box max_width:320
            activity_item label:(quoted().unwrap_or_default()) size:small to:(page_anchor(&Message::anchor(answered)))
                icon slot:"leading" name:"lucide:reply" icon_size:12
    bubble variant:(if is_yours { Variant::Solid } else { Variant::Soft }) tone:(if is_yours { Tone::Accent } else { Tone::Neutral }) align:(if is_yours { BubbleAlign::End } else { BubbleAlign::Start })
        text "{words::words(&$message)}"
        if count() > 0
            button slot:"reactions" label:t!("chat.likes", count = count()) size:small variant:soft tone:ink selected:liked
                icon slot:"leading" name:"lucide:thumbs-up" icon_size:12
    row gap:2 align:center
        button label:t!("chat.like") icon:"lucide:thumbs-up" size:small variant:ghost tone:ink selected:liked
        button label:t!("chat.answer") icon:"lucide:reply" size:small variant:ghost tone:ink on_press:(move |_| chat.answer(Some(id)))
    match $delivery
        Delivery::Sending
            text "{t!(\"chat.sending\")}" font_size:12 color:$theme.muted
        Delivery::Failed
            row gap:8 align:center
                text "{t!(\"chat.not_sent\")}" font_size:12 color:$theme.error
                button label:t!("chat.try_again") size:small variant:outline tone:ink on_press:(move |_| chat.deliver(id))
        Delivery::Sent

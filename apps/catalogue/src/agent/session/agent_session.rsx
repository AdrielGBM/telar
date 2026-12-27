[logic]
use crate::agent::session::composer::{ComposerProps, composer};
use crate::agent::session::thread::{ThreadProps, thread};
use telar::files::{FileDialog, save_file};

use super::samples;
use super::state::{Session, Turn};

pub struct Props {
    pub session: Session,
}

#[derive(Clone, Copy, PartialEq, Hash)]
enum Shown {
    Nothing,
    Conversation(Option<usize>),
}

let session = props.session;
let (opened, turns) = (session.opened, session.turns);
let titles = || {
    let conversations = samples::sample().conversations.iter();
    conversations
        .map(|conversation| conversation.title)
        .enumerate()
};
let conversations = SidebarContext::new();
let is_empty = memo(move || session.turns.with(Vec::is_empty));
let shown = memo(move || match is_empty.get() {
    true => Shown::Nothing,
    false => Shown::Conversation(session.opened.get()),
});
let title = move || match session.opened.get() {
    Some(at) => samples::sample().conversations[at].title.to_owned(),
    None => t!("session.new"),
};
let download = move |_: Press| {
    let written = session.transcript(&t!("session.you"), &t!("session.agent"));
    let dialog = FileDialog::new()
        .file_name("session.md")
        .filter("Markdown", &["md"]);
    save_file(dialog, written.into_bytes(), |_| {});
};
let jumping = signal(false);

[view]
sidebar label:t!("session.conversations") context:conversations
    button slot:"header" label:t!("session.start") variant:outline tone:ink width:100%
            on_press:(move |_| session.open(None))
        mark slot:"leading" name:Mark::Plus
    for (at, title) in titles() key *at
        sidebar_item label:$title icon:"lucide:message-square" current:($opened == Some($at))
                on_press:(move |_| session.open(Some(at.peek())))
    col slot:"page" height:100% min_width:0
        row align:center gap:8 pad_x:12 pad_y:8 shrink:0 stroke:$theme.border stroke_width_bottom:1
            sidebar_trigger sidebar:conversations
            text "{title()}" role:(Role::Heading(HeadingLevel::One)) font_size:16 font_weight:$theme.font_weight_strong() grow:1 min_width:0 max_lines:1 ellipsis
            if !$is_empty
                popover open:jumping label:t!("session.jump") align:Align::End
                    button slot:"trigger" label:t!("session.jump") icon:"lucide:list-todo" size:small variant:ghost tone:ink
                    col gap:4 max_width:280
                        for turn in $turns key turn.id
                            link label:($turn.said.clone()) to:(page_anchor(&Turn::anchor(turn.peek().id))) on_press:(move |_| jumping.set(false))
                button label:t!("session.download") icon:"lucide:download" size:small variant:ghost tone:ink on_press:download
        match $shown as shown key *shown
            Shown::Nothing
                box grow:1 min_height:0 align:center justify:center pad:20
                    empty_state title:t!("session.empty_title") description:t!("session.empty_detail") icon:"lucide:sparkles" heading_level:HeadingLevel::Two
            Shown::Conversation(_)
                thread session:session
        row justify:center pad:12 shrink:0
            composer session:session

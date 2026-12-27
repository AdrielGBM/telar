[logic]
use crate::agent::parts::copy_button::{CopyButtonProps, copy_button};
use crate::agent::session::answer_view::{AnswerViewProps, answer_view};

use super::state::{Session, Turn};

pub struct Props {
    #[props(into)]
    pub turn: Reactive<Turn>,
    pub session: Session,
}

let (turn, session) = (props.turn, props.session);
let files = turn.get().files;
let has_words = !turn.get().said.is_empty();

[view]
col gap:16 min_width:0
    col gap:4 align:end min_width:0
        if !files.is_empty()
            attachment_group label:t!("turn.files")
                for file in files.clone()
                    attachment label:(file.clone()) size:small
        if has_words
            bubble align:BubbleAlign::End variant:soft tone:neutral
                text "{$turn.said}"
        row gap:2
            copy_button label:t!("turn.copy") text:($turn.said.clone())
            button label:t!("turn.edit") icon:"lucide:pencil" size:small variant:ghost tone:ink
                    on_press:(move |_| session.write_again(&turn.get().said))
    answer_view turn:turn session:session

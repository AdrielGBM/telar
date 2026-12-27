[logic]
use crate::agent::parts::copy_face::{CopyFaceProps, copy_face};

pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(into)]
    pub text: Reactive<String>,
}

let (label, words) = (props.label, props.text);
let copied = signal(false);
let said = signal(Announcement::default());
let reset = signal(None::<Timer>);
let face = IconContent::drawn(Children::one(move || {
    copy_face(CopyFaceProps::props().copied(copied).build())
}));
let copy = move |_: Press| {
    set_clipboard_text(&untrack(|| words.get()));
    copied.set(true);
    said.update(|said| said.say(t!("answer.copied")));
    let feedback = untrack(CopyTokens::current).feedback();
    reset.set(Some(run_after(feedback, move || copied.set(false))));
};

[view]
box
    button label:$label icon:face size:small variant:ghost tone:ink
            on_press:copy
    box role:status absolute announces:$said

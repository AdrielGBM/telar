[logic]
use crate::agent::parts::copy_button::{CopyButtonProps, copy_button};
use crate::agent::parts::reasoning::{ReasoningProps, reasoning};

use super::script::{Arrived, Ending, Progress};
use super::state::{Session, Turn};
use telar_markdown::handed::Citation;

pub struct Props {
    #[props(into)]
    pub turn: Reactive<Turn>,
    pub session: Session,
}

let (turn, session) = (props.turn, props.session);
let id = turn.get().id;
let is_news = !turn.get().is_past;
let arrived = move |read: fn(&Arrived) -> bool| read(turn.get().arrived());
let progress = memo(move || turn.get().arrived().progress);
let running = memo(move || progress.get().is_running());
let is_thinking = memo(move || progress.get() == Progress::Thinking);
let thought_long = memo(move || arrived(|arrived| !arrived.thought.is_empty()));
let has_words = memo(move || arrived(|arrived| !arrived.text.is_empty()));
let versions = memo(move || {
    let turn = turn.get();
    (turn.shown, turn.versions.len())
});
let opinion = signal(None::<bool>);
let thinks = move |good: bool| {
    opinion.bind(
        move |opinion| *opinion == Some(good),
        move |opinion, on| *opinion = on.then_some(good),
    )
};
let site = |cited: &Citation| cited.site.as_deref().unwrap_or(&cited.words).to_owned();

[view]
col gap:8 min_width:0
    if $is_thinking || $thought_long
        reasoning thought:($turn.arrived().thought.clone()) running:$is_thinking
                seconds:($turn.arrived().thought_for.as_secs() as u32)
    if $has_words
        markdown source:($turn.arrived().text.clone()) streaming:$running heading_level:HeadingLevel::Three
                announced:is_news
            hover_card slot:"citation" with:cited label:(site(&$cited))
                button slot:"trigger" label:(site(&$cited)) size:small variant:soft tone:ink
                        to:(LinkTarget::of(move || cited.with(|cited| cited.destination.clone())))
                text "{$cited.words}" font_weight:semibold
                link label:(site(&$cited)) to:(LinkTarget::of(move || cited.with(|cited| cited.destination.clone())))
    match $progress
        Progress::Reconnecting
            activity_item label:t!("answer.reconnecting") status:WorkStatus::Running
                spinner slot:"leading" label:t!("answer.reconnecting") label_hidden
        Progress::Ended(Ending::Stopped)
            activity_item label:t!("answer.stopped")
        Progress::Ended(Ending::Refused)
            text "{t!(\"answer.refused\")}" color:$theme.muted
        Progress::Ended(Ending::Failed(why))
            notice title:t!("answer.failed") message:why tone:danger
        Progress::Ended(Ending::Whole) if !has_words.get()
            text "{t!(\"answer.empty\")}" color:$theme.muted
        _
    if !$running
        row gap:4 align:center wrap
            toolbar label:t!("answer.actions")
                if $has_words
                    copy_button label:t!("answer.copy") text:($turn.arrived().text.clone())
                    button label:t!("answer.good") icon:"lucide:thumbs-up" size:small variant:ghost tone:ink selected:(thinks(true))
                    button label:t!("answer.bad") icon:"lucide:thumbs-down" size:small variant:ghost tone:ink selected:(thinks(false))
                button label:t!("answer.retry") icon:Mark::Retry size:small variant:ghost tone:ink
                        on_press:(move |_| session.retry(id))
            if $versions.1 > 1
                row gap:2 align:center role:namedgroup a11y_label:t!("answer.versions")
                    button label:t!("answer.previous") icon:Mark::ChevronBack size:small variant:ghost tone:ink disabled:($versions.0 == 0)
                            on_press:(move |_| session.show_version(id, versions.peek().0.saturating_sub(1)))
                    text "{t!(\"answer.version\", shown = $versions.0 + 1, of = $versions.1)}" font_size:13 color:$theme.muted
                    button label:t!("answer.next") icon:Mark::ChevronForward size:small variant:ghost tone:ink disabled:($versions.0 + 1 == $versions.1)
                            on_press:(move |_| session.show_version(id, versions.peek().0 + 1))

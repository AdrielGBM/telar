[logic]
use crate::agent::session::turn_view::{TurnViewProps, turn_view};

use super::state::{Session, Turn};

const PEEK: f32 = 56.0;
const PAD: f32 = 20.0;

pub struct Props {
    pub session: Session,
}

let session = props.session;
let (turns, is_loading_earlier) = (session.turns, session.is_loading_earlier);
let following = session.following;
let view = signal(None::<ScrollViewport>);
let view_height = memo(move || view.get().map_or(0.0, |view| view.rect().get().height));
let last = memo(move || session.turns.with(|turns| turns.last().map(|turn| turn.id)));
let opens_at = last
    .peek()
    .map_or(OpenAt::End, |id| OpenAt::from(Turn::anchor(id)));
let room = move || (view_height.get() - PEEK - PAD).max(0.0);

[view]
box grow:1 min_height:0
    scroll width:100% height:100% follow_end following:following open_at:(opens_at) track_viewport:view arrival_margin_top:PAD fade_edges
        col align:center pad:PAD
            col role:log a11y_label:t!("session.thread") width:100% max_width:720 gap:24
                if session.has_earlier.get()
                    button label:t!("session.earlier") variant:ghost tone:ink size:small align_self:center
                            loading:$is_loading_earlier on_press:(move |_| session.load_earlier())
                for turn in $turns key turn.id
                    let id = turn.peek().id
                    col gap:24 min_width:0 page_anchor:(Turn::anchor(id)) silent:($turn.is_past) min_height:((!$turn.is_past && $last == Some(id)).then(room))
                        turn_view turn:turn session:session
                        if $last != Some(id)
                            separator
                                tooltip text:t!("session.restore_hint")
                                    button label:t!("session.restore") icon:"lucide:undo-2" size:small variant:ghost tone:ink
                                            on_press:(move |_| session.restore(id))
    if !$following
        box absolute inset_bottom:12 width:100% align:center justify:center
            button label:t!("session.latest") icon:Mark::ChevronDown size:small variant:outline
                    on_press:(move |_| following.set(true))

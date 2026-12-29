[logic]
use crate::feedback::notice::notice_content::{NoticeContentProps, notice_content};
use crate::feedback::notice::notice_frame::{NoticeFrameProps, notice_frame, stacks};
use crate::overlays::toast::toast::{
    Hold, Notice, ToastClosed, ToastEnd, ToastId, Toasts, keep_time,
};
use crate::overlays::toast::toast_action::action_of;
use crate::overlays::toast::toast_keyboard::ToastKeyboard;
use crate::overlays::toast::toast_swipe::ToastSwipe;
use crate::overlays::toast::toaster::ToastTokens;
use crate::shared;
use crate::strings;
use telar::{ControlSize, NodeId, OwnerCell, OwnerId, Side, Tone};

/// One notice of a [`toaster`](crate::toaster), which shows what the notice `id` of its `queue` says now and keeps its clock.
///
/// What the notice says is built again each time it is updated, so a reader hears the update as a notice just posted, while the card and its dismiss button stay where they are and keep the keyboard. It crosses in from its stack's `side` as it is posted and fades where it stands as it goes, or over the side it is swiped to. Out of view while `max_visible` newer notices are posted, its clock stopped, and back in its place once one of them goes.
pub(crate) struct Props {
    /// The notice it shows.
    pub id: ToastId,
    /// The queue the notice is posted to, which its dismiss button and its clock take it down from.
    pub queue: Toasts,
    /// What holds its clock.
    pub hold: Hold,
    /// Where the keyboard goes as it comes to the stack and as the notice it is on goes.
    pub keyboard: ToastKeyboard,
    /// The owner of the toaster showing it, which what its action builds belongs to.
    pub toaster: Option<OwnerId>,
    /// How many of the newest notices are in view.
    pub max_visible: usize,
    /// How large it is drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the card.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The side of the surface its stack stands against, above or below, which it crosses in from as it is posted.
    pub side: Side,
}

let id = props.id;
let queue = props.queue;
let size = props.size;
let max_visible = props.max_visible;
let side = props.side;
let hold = props.hold;
let toaster = props.toaster;
// Kept once the notice is taken down, so the card still says it while it fades out.
let last = OwnerCell::new(None::<Notice>);
let notice = memo(move || match queue.notice(id) {
    Some(posted) => {
        last.update(|last| *last = Some(posted.clone()));
        Some(posted)
    }
    None => last.get(),
});
let in_view = memo(move || queue.in_view(id, max_visible));
let tone = memo(move || {
    notice.with(|shown| {
        shown
            .as_ref()
            .map_or(Tone::Neutral, |shown| shown.toast.drawn_tone())
    })
});
let stacked = memo(move || {
    notice.with(|shown| {
        shown.as_ref().is_some_and(|shown| {
            let acts = matches!(shown.toast.end, ToastEnd::Action(_));
            stacks(shown.toast.title.is_some(), acts)
        })
    })
});
keep_time(
    notice,
    move || hold.is_held() || !in_view.get(),
    move || queue.close(id, ToastClosed::TimedOut),
);
let dismiss = move || queue.close(id, ToastClosed::Dismissed);
let acted = move || queue.close(id, ToastClosed::Acted);
let card: RwSignal<Option<NodeId>> = signal(None);
props.keyboard.stands_on(id, card);
let swipe = ToastSwipe::new(card);
let drag = move |_x, _y| swipe.drag();
let let_go = move |_x, _y| {
    if swipe.let_go() {
        queue.close(id, ToastClosed::Swiped);
    }
};
let give_up = move || swipe.give_up();
let revealed = signal(false);
let always = memo(|| ToastTokens::current().close_always_shown());
let dismiss_label = move || strings::text(strings::DISMISS);

[view]
col track_revealed:revealed shown:($in_view) presence:(shared::motion::posted(side))
    col track_node_id:card translate_x:(swipe.shift()) opacity:(swipe.opacity()) drag_threshold:(telar::DRAG_THRESHOLD)
            on_drag:(drag) on_drag_end:(let_go) on_drag_cancel:(give_up)
        notice_frame tone:tone stacked:stacked size:size style:props.style on_close:dismiss
                close_label:(dismiss_label()) close_shown:($revealed || $always)
            match $notice as shown key shown.as_ref().map(Notice::revision)
                Some(notice)
                    let notice = notice.peek()
                    notice_content tone:(notice.toast.drawn_tone()) loading:(notice.toast.is_loading())
                            title:(notice.toast.title.as_deref().map(str::to_string)) message:(notice.toast.message.to_string())
                            live:(notice.toast.role()) action:(action_of(&notice.toast, acted, toaster, size)) size:size
                None
                    row

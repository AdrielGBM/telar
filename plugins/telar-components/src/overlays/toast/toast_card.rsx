[logic]
use crate::overlays::toast::toast::{
    Hold, Notice, Toast, ToastEnd, ToastId, Toasts, keep_time,
};
use crate::overlays::toast::toaster::ToastTokens;
use crate::shared::{self, GlyphProps, Mark, glyph};
use crate::strings;
use std::cell::RefCell;
use std::rc::Rc;
use telar::{AlignItems, ControlSize, Handler, Side};

/// The size of a notice's dismiss button: a step under the toaster's, as a control set inside another is drawn.
fn button_size(size: ControlSize) -> ControlSize {
    match size {
        ControlSize::Large => ControlSize::Regular,
        ControlSize::Regular | ControlSize::Small => ControlSize::Small,
    }
}

/// What a notice's action builds, handed the handler that puts the notice away: `None` for a notice with no action.
fn action_of(toast: &Toast, dismiss: impl Fn() + Clone + 'static) -> Option<Children> {
    match &toast.end {
        ToastEnd::Action(action) => {
            let action = action.clone();
            Some(Children::new(move || {
                action.build(Handler::from(dismiss.clone()))
            }))
        }
        ToastEnd::After(_) | ToastEnd::Dismissed | ToastEnd::Loading => None,
    }
}

/// How a notice lines up what it holds: a title and a message from their top, and a message alone on one centered line with its icon and its buttons.
fn lined_up(toast: &Toast) -> AlignItems {
    match toast.title.is_some() {
        true => AlignItems::START,
        false => AlignItems::CENTER,
    }
}

/// One notice of a [`toaster`](crate::toaster), which shows what the notice `id` of its `queue` says now and keeps its clock.
///
/// What the notice says is built again each time it is updated, so a reader hears the update as a notice just posted, while the card and its dismiss button stay where they are and keep the keyboard. It crosses in from its stack's `side` as it is posted and fades where it stands as it goes. Out of view while `max_visible` newer notices are posted, its clock stopped, and back in its place once one of them goes.
pub(crate) struct Props {
    /// The notice it shows.
    pub id: ToastId,
    /// The queue the notice is posted to, which its dismiss button and its clock take it down from.
    pub queue: Toasts,
    /// What holds its clock.
    pub hold: Hold,
    /// How many of the newest notices are in view.
    pub max_visible: usize,
    /// How large it is drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the card.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The side of the surface its stack stands against, above or below, which it crosses in from as it is posted.
    pub side: Side,
}

let id = props.id;
let queue = props.queue;
let size = props.size;
let max_visible = props.max_visible;
let side = props.side;
let hold = props.hold;
// Kept once the notice is taken down, so the card still says it while it fades out.
let last = Rc::new(RefCell::new(None::<Notice>));
let notice = memo(move || match queue.notice(id) {
    Some(posted) => {
        last.replace(Some(posted.clone()));
        Some(posted)
    }
    None => last.borrow().clone(),
});
let in_view = memo(move || queue.in_view(id, max_visible));
let alignment = memo(move || {
    notice.with(|shown| {
        shown
            .as_ref()
            .map_or(AlignItems::START, |shown| lined_up(&shown.toast))
    })
});
let stripe = memo(move || {
    notice.with(|shown| {
        shown
            .as_ref()
            .filter(|shown| shown.toast.intent().stripe)
            .map(|shown| shown.toast.tone)
    })
});
let dismiss = move || queue.dismiss(id);
keep_time(notice, move || hold.is_held() || !in_view.get(), dismiss);
let revealed = signal(false);
let buttons = button_size(size);
let dismiss_label = move || strings::text(strings::DISMISS);
let tokens = memo(ToastTokens::current);

[view]
row revealed:revealed shown:($in_view) align:($alignment) gap:(shared::gap_md(size))
        pad:($tokens.pad(size)) fill:(shared::surface()) stroke:(shared::border()) stroke_width:(shared::border_width())
        radius:($tokens.radius()) surface:props.style font_size:(size.text_scale())em
        presence:(shared::motion::posted(side)) clip:($stripe.is_some())
    if let Some(tone) = $stripe
        box absolute inset_start:0 inset_top:0 inset_bottom:0 width:($tokens.stripe_width()) fill:(tone.color($text.ink)) a11y:hidden
    match $notice as shown key shown.as_ref().map(Notice::revision)
        Some(notice)
            row role:(notice.toast.role()) a11y_label:(notice.toast.spoken())
                    grow:1 shrink:1 min_width:0 align:(lined_up(&notice.toast)) gap:(shared::gap_md(size))
                if notice.toast.is_loading()
                    row shrink:0 min_height:1lh align:center a11y:hidden
                        spinner label:(strings::text(strings::LOADING)) label_hidden size:size
                else if let Some(mark) = notice.toast.intent().mark
                    row shrink:0 min_height:1lh align:center a11y:hidden color:(notice.toast.tone.color($text.ink))
                        glyph shape:mark size:size
                col grow:1 shrink:1 min_width:0 gap:(shared::gap_xs(size))
                    if let Some(title) = notice.toast.title.clone()
                        text "{title}" font_weight:$theme.font_weight_strong
                    text "{notice.toast.message}" text_wrap:wrap
                if let Some(action) = action_of(&notice.toast, dismiss)
                    row shrink:0 align:center
                        children action
        None
            row
    row shrink:0 opacity:(if $revealed { 1.0 } else { 0.0 }) reachable_when_faded
        button icon:Mark::Close label:(dismiss_label()) variant:ghost tone:ink size:buttons on_press:dismiss

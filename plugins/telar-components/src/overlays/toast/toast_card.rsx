[logic]
use crate::overlays::toast::toast::{
    Hold, Notice, Toast, ToastAction, ToastEnd, ToastId, Toasts, keep_time,
};
use crate::overlays::toast::toaster::ToastTokens;
use crate::shared::{self, GlyphProps, Mark, glyph};
use crate::strings;
use telar::focus;
use telar::{AlignItems, ControlSize, Handler, NodeId};

/// The size of a notice's buttons: a step under the toaster's, as a control set inside another is drawn.
fn button_size(size: ControlSize) -> ControlSize {
    match size {
        ControlSize::Large => ControlSize::Regular,
        ControlSize::Regular | ControlSize::Small => ControlSize::Small,
    }
}

/// What pressing a notice's action does: runs it, then puts the notice away.
fn acted(action: ToastAction, dismiss: impl Fn() + 'static) -> Handler {
    Handler::from(move || {
        action.run.run();
        dismiss();
    })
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
/// What the notice says is built again each time it is updated, so a reader hears the update as a notice just posted, while the card and its dismiss button stay where they are and keep the keyboard. Out of view while `max_visible` newer notices are posted, its clock stopped, and back in its place once one of them goes.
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
}

let id = props.id;
let queue = props.queue;
let size = props.size;
let max_visible = props.max_visible;
let hold = props.hold;
let notice = memo(move || queue.notice(id));
let in_view = memo(move || queue.in_view(id, max_visible));
let alignment = memo(move || {
    notice.with(|shown| {
        shown
            .as_ref()
            .map_or(AlignItems::START, |shown| lined_up(&shown.toast))
    })
});
let dismiss = move || queue.dismiss(id);
keep_time(notice, move || hold.is_held() || !in_view.get(), dismiss);
let hovered = signal(false);
let card = signal(None::<NodeId>);
let revealed = move || hovered.get() || card.get().is_some_and(focus::shows_focus_within);
let buttons = button_size(size);
let dismiss_label = move || strings::text(strings::DISMISS);
let tokens = memo(ToastTokens::current);

[view]
row node_id:card on_hover:(move |inside| hovered.set(inside)) shown:($in_view) align:($alignment) gap:(shared::gap_md(size))
        pad:($tokens.pad(size)) fill:(shared::surface()) stroke:(shared::border()) stroke_width:(shared::border_width())
        radius:($tokens.radius()) surface:props.style font_size:(size.text_scale())em
    match $notice as shown key shown.as_ref().map(Notice::revision)
        Some(notice)
            row role:(notice.toast.role()) a11y_label:(notice.toast.spoken())
                    grow:1 shrink:1 min_width:0 align:(lined_up(&notice.toast)) gap:(shared::gap_md(size))
                row shrink:0 min_height:1lh align:center a11y:hidden
                        color:(if notice.toast.is_loading() { $text.ink } else { notice.toast.tone.tone().color($text.ink) })
                    if notice.toast.is_loading()
                        spinner size:size
                    else
                        glyph shape:(notice.toast.tone.mark()) size:size
                col grow:1 shrink:1 min_width:0 gap:(shared::gap_xs(size))
                    if let Some(title) = notice.toast.title.clone()
                        text "{title}" font_weight:$theme.font_weight_strong
                    text "{notice.toast.message}" text_wrap:wrap
                if let ToastEnd::Action(action) = notice.toast.end.clone()
                    button label:(action.label.to_string()) size:buttons variant:soft tone:ink on_press:(acted(action.clone(), dismiss))
        None
            row
    // Its ink is withdrawn rather than its opacity, since a box at zero opacity takes no input and is told to no reader.
    row shrink:0 color:(if revealed() { $text.ink } else { Color::TRANSPARENT })
        button icon:Mark::Close label:(dismiss_label()) variant:ghost tone:ink size:buttons on_press:dismiss

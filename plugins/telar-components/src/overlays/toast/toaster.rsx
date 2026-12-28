[logic]
use crate::overlays::toast::toast::{Hold, Toasts, toasts};
use crate::overlays::toast::toast_card::{ToastCardProps, toast_card};
use crate::overlays::toast::toast_keyboard::ToastKeyboard;
use crate::shared;
use crate::shared::scrim::Clear;
use crate::strings;
use telar::{
    AlignItems, CommandScope, Commands, ControlSize, JustifyContent, NodeId, Side,
    commands_from,
};

/// A toaster's own tokens, which an application's theme supplies through a `#[theme(extension)]` field. Each notice is drawn as a [`notice`](crate::notice) is, from [`NoticeTokens`](crate::NoticeTokens).
///
/// Every field left `None` follows the theme measure named beside it, read when the toaster lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ToastTokens {
    /// A notice's width when the toaster names no `toast_width`, at the regular size, scaled with the toaster's text. `None` is 26 ems of the document's text.
    pub width: Option<f32>,
    /// Keeps the Close of every notice in view. `None` shows it while the pointer or the keyboard is on its notice, or a finger has touched it; a reader and Tab reach it either way.
    #[token(or = || false)]
    pub close_always_shown: Option<bool>,
}

impl ToastTokens {
    /// A notice's width in a toaster of `size` that names none.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, 26.0)
    }
}

/// Which corner or edge of the surface the stack stands against. The newest notice is always the one nearest the edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, telar::PreviewArg)]
pub enum ToastPlacement {
    /// The top corner at the start of the line.
    TopStart,
    /// The middle of the top edge.
    TopCenter,
    /// The top corner at the end of the line.
    TopEnd,
    /// The bottom corner at the start of the line.
    BottomStart,
    /// The middle of the bottom edge.
    BottomCenter,
    /// The bottom corner at the end of the line.
    #[default]
    BottomEnd,
}

impl ToastPlacement {
    fn is_top(self) -> bool {
        matches!(
            self,
            ToastPlacement::TopStart | ToastPlacement::TopCenter | ToastPlacement::TopEnd
        )
    }

    fn across(self) -> AlignItems {
        match self {
            ToastPlacement::TopStart | ToastPlacement::BottomStart => AlignItems::START,
            ToastPlacement::TopCenter | ToastPlacement::BottomCenter => AlignItems::CENTER,
            ToastPlacement::TopEnd | ToastPlacement::BottomEnd => AlignItems::END,
        }
    }

    fn along(self) -> JustifyContent {
        match self.is_top() {
            true => JustifyContent::START,
            false => JustifyContent::END,
        }
    }

    /// The side of the surface the stack stands against, which a notice arrives from.
    fn side(self) -> Side {
        match self.is_top() {
            true => Side::Above,
            false => Side::Below,
        }
    }
}

/// Where the notices of a [`Toasts`] queue show: a stack against one edge of the surface, clear of the bars and the notch the system keeps there, over the page and out of its scroll, announced to a reader as each one arrives or is updated, a dialog or a menu up or not.
///
/// Each notice is drawn as a [`notice`](crate::notice) is: a card holding its tone's mark on a tile washed in its tone where its tone has one, a stripe along its start edge for the accent or a color of the caller's, or a spinner in the ink of its text while it is [loading](crate::Toast::loading), then its title and message, the control its [action](crate::ToastEnd::Action) builds, and a button that dismisses it. That button shows while the pointer is over the notice, a finger pressed in it or the keyboard is inside it, and always where the pointer cannot hover, its room kept while it is hidden, and a reader and Tab reach it at all times. A notice swiped to either side goes over it.
///
/// F8, pressed anywhere on the surface while a notice shows and no modal is up, brings the keyboard to the newest one, and back to where it was when it is on one already. As the notice the keyboard is on goes, the keyboard moves on to the one after it, or to the one before, and back to where it was before it came to the stack once none is left; a notice put away with a press gives it back at once.
///
/// Mount one per surface. A notice on a clock puts itself away when its time is up, and the pointer resting on the stack, a finger pressed in it, the keyboard on one of its buttons or a modal layer up holds every clock until it leaves, and so does an application nobody can see until somebody can. The newest notice always shows at once: past [`max_visible`](Self::max_visible), the oldest shown steps out of view without being dismissed, its clock stopped, and comes back in its place once there is room again.
///
/// A reader hears the stack as a status, called by its `label`, and each notice as its tone's word, then its title and message: a warning or a danger as an alert, at once, and the others when the reader is next quiet. A loading notice, and one whose tone names no intent, as a neutral one, are heard with no tone's word, when the reader is next quiet, and the notice a loading one is updated to as a notice just posted.
#[props(layer)]
pub struct Props {
    /// The queue to show. `None` (the default) shows the shared one [`show_toast`](crate::show_toast) posts to.
    #[props(some, default)]
    pub toasts: Option<Toasts>,
    /// Which corner or edge of the surface the stack stands against: the bottom corner at the end of the line by default.
    #[props(default)]
    pub placement: ToastPlacement,
    /// How many notices show at once, the newest ones: three by default.
    pub max_visible: u32 = 3,
    /// Each notice's width in logical px, never wider than the surface leaves once its padding and the bars and notch the system keeps are taken off. `None` (the default) is [`ToastTokens::width`].
    #[props(some, default)]
    pub toast_width: Option<f32>,
    /// How large the notices are drawn: their padding, text, icons, buttons and the gaps between them, and the width they take when the toaster names none, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What a reader calls the stack. `None` (the default) uses the localized `telar_components.notifications` message.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// Amends the paint of each notice's card, its **principal surface**. See [`telar::amend_surface`] for when a theme token or [`ToastTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// What the keyboard asks of the notices from anywhere on the surface.
#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "toaster")]
enum StackCommand {
    #[command(label = strings::text(strings::NOTIFICATIONS), keys("F8"))]
    Reach,
}

let size = props.size;
let placement = props.placement;
let max_visible = props.max_visible as usize;
let toast_width = props.toast_width;
let queue = props.toasts.unwrap_or_else(toasts);
let hold = Hold::new();
let toaster = telar::owner_in_force();
let engaged = hold.engaged();
let posted = memo(move || queue.ids(placement.is_top()));
let in_view = move || {
    let mut ids = queue.ids(placement.is_top());
    ids.retain(|id| queue.in_view(*id, max_visible));
    ids
};
let keyboard = ToastKeyboard::new(in_view);
let reaches = {
    let keyboard = keyboard.clone();
    commands_from(
        CommandScope::Surface,
        move || match queue.is_empty() {
            true => Vec::new(),
            false => vec![StackCommand::Reach],
        },
        move |StackCommand::Reach: StackCommand| {
            keyboard.toggle(queue.ids(true).first().copied())
        },
    )
};
let tokens = memo(ToastTokens::current);
let stack: RwSignal<Option<NodeId>> = signal(None);
let pad = memo(move || Clear::kept(stack.get()).plus(shared::gap_xl(size)));
let width = move || toast_width.unwrap_or_else(|| tokens.get().width(size));
let name = {
    let label = props.label;
    move || {
        label
            .as_ref()
            .map_or_else(|| strings::text(strings::NOTIFICATIONS), Reactive::get)
    }
};

[view]
layer align:(placement.across()) justify:(placement.along())
        pad_top:($pad.top) pad_bottom:($pad.bottom) pad_start:($pad.start) pad_end:($pad.end)
    col role:status a11y_label:(name()) commands:reaches
            track_engaged:engaged track_node_id:stack
            width:(width()) max_width:100% gap:(shared::gap_md(size))
        for id in $posted key *id
            toast_card id:(id.peek()) queue:queue hold:hold keyboard:(keyboard.clone()) toaster:toaster max_visible:max_visible size:size style:props.style
                    side:(placement.side())

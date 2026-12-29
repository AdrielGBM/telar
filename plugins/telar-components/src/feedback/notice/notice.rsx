[logic]
use crate::feedback::notice::notice_content::{
    MostLines, NoticeContentProps, NoticePress, notice_content,
};
use crate::feedback::notice::notice_frame::{NoticeFrameProps, notice_frame, stacks};
use crate::layout::card::card_press::{CardPressProps, card_press, washed};
use crate::shared::{self, IconContent, Intent};
use crate::strings;
use std::num::NonZeroU16;
use telar::focus::FocusId;
use telar::{Binding, ControlSize, Handler, Rect, RectStyle, Tone, amend_surface};

/// Where the control in a notice's `action` stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, telar::PreviewArg)]
pub enum ActionPlacement {
    /// Beside what the notice says, at the end of the line, moving under it once there is no room for it there.
    #[default]
    Beside,
    /// Under what the notice says, on a line of its own, however much room there is.
    Under,
}

/// A notice's own tokens, shared by every [`notice`] and every notice of a [`toaster`](crate::toaster), which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the notice paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct NoticeTokens {
    /// Corner radius of the notice. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the notice's edge and what it says, at the regular size, scaled with the notice's own. `None` is [`metrics::gap_lg`](crate::metrics::gap_lg).
    #[token(or = shared::gap_lg, scaled)]
    pub pad: Option<f32>,
    /// Width of the stripe along the start edge of a notice in the accent or a color of the caller's. `None` is twice the theme's `border_width_strong`.
    #[token(or = default_stripe_width)]
    pub stripe_width: Option<f32>,
    /// How large the title is drawn, times the text of the notice. `None` is as large as that text.
    #[token(or = || 1.0)]
    pub title_scale: Option<f32>,
    /// Draws the notice's icon alone, in the ink of its tone and level with the first line it says, with no tile under it. `None` keeps the tile ([`TileTokens`](crate::TileTokens)).
    #[token(or = || false)]
    pub tile_hidden: Option<bool>,
    /// Where the control in the notice's `action` stands. `None` is [`ActionPlacement::Beside`].
    #[token(or = ActionPlacement::default)]
    pub action_placement: Option<ActionPlacement>,
}

fn default_stripe_width() -> f32 {
    shared::border_width_strong() * 2.0
}

/// A notice within the page: what the person should know about where they are or what they just did, a form that could not be sent, a file saved, a plan about to run out. A [`toaster`](crate::toaster) shows notices floating over the page and passing; this one stands in the page, where it is written, until its Close hides it or the page takes it away.
///
/// It is drawn as a toaster's notices are, on the theme's surface inside its border: an `icon` on a tile washed in its `tone` at its start, the tone's own mark where it is given none, then its `title` over its `message`, the control in its `action` at the end of the line, which moves under what it says once a long title leaves it no room there, and a Close at its end where `open` is bound or `on_close` set, which hides it. Right to left, the icon stands on the right and the action and the Close on the left. A tone that is a color and names no status, [`Tone::Accent`] or one of the caller's, also runs a stripe of it along the start edge.
///
/// What its tone means is never carried by its color alone: [`Tone::Info`], [`Tone::Success`], [`Tone::Warning`] and [`Tone::Danger`] draw their mark, and a reader hears their word before what it says, "Warning: Missing fonts. …"; every other tone, [`Tone::Neutral`] by default, names no intent, draws no mark and says no word, so a caller whose color means something says it in the words too.
///
/// One already in the page when it is shown is a note: read in its place, as one run of words, and saying nothing on its own. One that appears in answer to something the person did, a form that failed or a save, sets `announced`, and is heard as it appears and each time what it says changes, as a toaster's notices are: a status when the reader is next quiet, or for a warning and a danger an alert, at once, over what the reader is saying.
///
/// With `on_press` the whole notice is pressed, one that opens what it tells of, as a [`card`](crate::card) with one is: a press anywhere on it that nothing inside it takes runs it, it takes the hover wash under the pointer and draws the focus ring round itself, and a reader hears one button named by what the notice says. Its `action` and its Close stay pressed on their own, each its own Tab stop after it.
pub struct Props {
    /// What the notice says, under its title when it has one.
    #[props(into)]
    pub message: Reactive<String>,
    /// A few words standing out above the message, in the theme's strong weight. `None` (the default) draws the message alone.
    #[props(into, default)]
    pub title: Reactive<Option<String>>,
    /// The most lines the title is drawn on, ending in an ellipsis where it is cut (`title_max_lines:1`), for words the notice does not write itself; a reader hears it whole. `None` (the default) draws all of it.
    #[props(some, into, default)]
    pub title_max_lines: Option<NonZeroU16>,
    /// The most lines the message is drawn on, as `title_max_lines` is of the title. `None` (the default) draws all of it.
    #[props(some, into, default)]
    pub message_max_lines: Option<NonZeroU16>,
    /// Drawn at the notice's start on a tile washed in its `tone`: an icon, `set:name` (`icon:"lucide:info"`), or one of the catalog's marks. Not heard: the tone's word and what it says are. `None` (the default) draws the tone's own mark, or nothing for a tone that has none.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// What the notice is about, drawn and heard as the notice says: a status tone, [`Tone::Neutral`] (the default), the accent or a color of the caller's.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Neutral),
    /// Whether the notice is heard as it appears and each time what it says changes, for one shown in answer to something the person did. Off (the default), it is a note read in its place.
    #[props(default)]
    pub announced: bool,
    /// A control of the caller's that acts on what the notice says, a [`button`](crate::button) "Retry" or "Review": set at the end of its line, or under what it says once that leaves it no room, and a Tab stop of its own. Nothing by default.
    #[props(default)]
    pub action: Children,
    /// Makes the whole notice a button named by what it says, run on a press anywhere on it, Enter or Space, handed the [`Press`]. `None` (the default) is words, with nothing to press but its `action` and its Close.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// Whether the notice is shown, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which its Close writes false, as a [`dialog`](crate::dialog)'s `open` is. `None` (the default) keeps its own, shown until its Close is pressed. Either way the notice is drawn with a Close at its end, named by the localized `telar_components.close` message, only where `open` is bound or `on_close` is set.
    #[props(some, into, default)]
    pub open: Option<Binding<bool>>,
    /// Runs when the notice's Close is pressed, after the Close hides it. Draws the Close where `open` is not bound. `None` (the default) runs nothing.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// How large the notice is drawn: its padding, text, tile, Close and the gaps between them, as [`ControlSize`] works them out. What its `action` holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the notice, its **principal surface**, after the hover wash of one pressed as a whole. See [`telar::amend_surface`] for when a theme token or [`NoticeTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let live = {
    let (tone, announced) = (props.tone, props.announced);
    move || announced.then(|| Intent::of(tone.get()).live_role())
};
let close_label = move || strings::text(strings::CLOSE);
let closable = props.open.is_some() || props.on_close.is_some();
let open = props.open.unwrap_or_else(|| signal(true).into());
let close = {
    let on_close = props.on_close;
    closable.then(|| {
        Handler::from(move || {
            open.set(false);
            if let Some(on_close) = &on_close {
                on_close.run();
            }
        })
    })
};
let acts = props.action.is_handed();
let most_lines = MostLines {
    title: props.title_max_lines,
    message: props.message_max_lines,
};
let hovered = signal(false);
let held: RwSignal<Option<FocusId>> = signal(None);
let press = props.on_press.map(|run| NoticePress { focus: held, run });
let pressed = press.is_some();
let painted: Option<Handler<fn(RectStyle, Rect) -> RectStyle>> = match pressed {
    true => {
        let style = props.style;
        Some(Handler::from(move |rest: RectStyle, rect: Rect| {
            amend_surface(washed(rest, hovered.get()), rect, &style)
        }))
    }
    false => props.style,
};

[view]
if pressed
    card_press focus:held hovered:hovered radius:(NoticeTokens::current().radius()) style:props.style shown:($open)
        view card
else
    view card

[view "card"]
notice_frame tone:props.tone stacked:(stacks($props.title.is_some(), acts)) size:size style:painted
        on_close:close close_label:(close_label()) shown:($open)
    match live() as shown key shown.clone()
        live
            notice_content tone:props.tone icon:(props.icon.clone()) title:props.title
                    message:props.message most_lines:most_lines press:(press.clone())
                    live:live action:props.action size:size

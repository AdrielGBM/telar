[logic]
use crate::feedback::notice::notice::{ActionPlacement, NoticeTokens};
use crate::feedback::notice::notice_frame::{lined_up, stacks};
use crate::look::ToneLook;
use crate::shared::icon_tile::{IconTileProps, icon_tile};
use crate::shared::{self, IconContent, IconContentProps, Intent, icon_content};
use crate::strings;
use std::num::NonZeroU16;
use telar::focus::FocusId;
use telar::{AlignItems, ControlSize, Role, SizeDimension, Tone, Variant};

/// How many lines a notice draws what it says on, at most; `None` draws the whole of it.
#[derive(Clone, Copy, Default)]
pub(crate) struct MostLines {
    pub title: Option<NonZeroU16>,
    pub message: Option<NonZeroU16>,
}

/// The control a notice pressed as a whole is: what it says, a button named by its words.
#[derive(Clone)]
pub(crate) struct NoticePress {
    /// The id the button holds focus by, which the box round the notice passes its presses to and rings.
    pub focus: RwSignal<Option<FocusId>>,
    /// Runs on a press, Enter or Space.
    pub run: Handler<fn(Press)>,
}

/// How what a notice says and its action stand on a line they share: from their top under a title, and otherwise as tall as the line, the words and the action each centered in it, so the words never start below the action and a reader meets them first.
fn in_line(titled: bool) -> AlignItems {
    match titled {
        true => AlignItems::START,
        false => AlignItems::STRETCH,
    }
}

/// What a notice says and offers, inside the card [`notice_frame`](super::notice_frame) draws: its icon on a tile washed in its tone, or alone where the theme leaves the tile out, the tone's own mark where it is given none, or a spinner while the work it tells of is under way; its title over its message; and the control in its `action`, at the end of the line while there is room for it there and under what it says once there is not, or always there where the theme says so.
///
/// A reader hears it as one run of words, the tone's word first ("Warning: …"), so what the tone means is never its color alone: a note read in its place in the page with no `live` region, or a status or an alert with one. In a notice pressed as a whole those words name its button, which stands in the live region where there is one.
pub(crate) struct Props {
    /// The tone it is drawn and heard in.
    #[props(into)]
    pub tone: Reactive<Tone>,
    /// Drawn on the tile in place of the tone's own mark. `None` (the default) draws the tone's mark, or no tile for a tone that has none.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// Whether the work it tells of is under way: a spinner in the ink of its text in place of its icon.
    #[props(default)]
    pub loading: bool,
    /// A few words standing out above the message. `None` (the default) draws the message alone.
    #[props(into, default)]
    pub title: Reactive<Option<String>>,
    /// What it says.
    #[props(into)]
    pub message: Reactive<String>,
    /// The most lines its title and its message are drawn on, each ending in an ellipsis where it is cut and heard whole.
    #[props(default)]
    pub most_lines: MostLines,
    /// The button what it says is, in a notice pressed as a whole; `None` (the default) for words alone.
    #[props(some, default)]
    pub press: Option<NoticePress>,
    /// The live region what it says is, heard as it appears and each time it changes; `None` (the default) for one read in its place, saying nothing on its own.
    #[props(some, default)]
    pub live: Option<Role>,
    /// A control of the caller's that acts on what it says.
    #[props(default)]
    pub action: Children,
    /// How large it is drawn, as [`ControlSize`] works it out.
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;
let side = move || crate::TileTokens::current().side(size);
let picture = {
    let (tone, icon) = (props.tone, props.icon.clone());
    move || {
        icon.clone()
            .or_else(|| Intent::of(tone.get()).mark.map(IconContent::from))
    }
};
let most_lines = props.most_lines;
let tokens = memo(NoticeTokens::current);
let look = ToneLook::shown(props.tone, Variant::Ghost);
let acts = props.action.is_handed();
let under = move || acts && tokens.get().action_placement() == ActionPlacement::Under;
let words_width = move || match under() {
    true => SizeDimension::Percent(1.0),
    false => SizeDimension::Px(0.0),
};
let title_scale = {
    let title = props.title;
    move || match title.get().is_some() {
        true => tokens.get().title_scale(),
        false => 1.0,
    }
};
let spoken = {
    let (tone, title, message) = (props.tone, props.title, props.message);
    move || Intent::of(tone.get()).spoken(title.get().as_deref(), &message.get())
};

[view]
row grow:1 shrink:1 min_width:0 align:(lined_up(stacks($props.title.is_some(), acts))) gap:(shared::gap_md(size))
    if $tokens.tile_hidden()
        row shrink:0 height:$text.line font_size:(title_scale())em align:center color:(if props.loading { $text.ink } else { look.ink($text.ink) }) a11y:hidden
            if props.loading
                spinner label:(strings::text(strings::LOADING)) label_hidden size:size
            else if let Some(icon) = picture()
                icon_content icon:icon size:size
    else if props.loading
        row shrink:0 width:(side()) height:(side()) align:center justify:center a11y:hidden
            spinner label:(strings::text(strings::LOADING)) label_hidden size:size
    else if let Some(icon) = picture()
        icon_tile icon:icon tone:props.tone size:size
    row wrap grow:1 shrink:1 min_width:0 align:(in_line($props.title.is_some())) gap_x:(shared::gap_md(size)) gap_y:(shared::gap_sm(size))
        if let Some(press) = props.press.clone()
            let focus = press.focus
            col role:(props.live.clone()) grow:1 shrink:1 min_width:(words_width())
                col role:button a11y_label:(spoken()) track_focus_id:focus ringed_by_frame:true on_press:press.run
                        grow:1 justify:center gap:(shared::gap_xs(size))
                    view words
        else
            col role:(props.live.clone()) a11y_label:(spoken()) grow:1 shrink:1 min_width:(words_width()) justify:center gap:(shared::gap_xs(size))
                view words
        if props.action.is_handed()
            row shrink:0 align:center gap:(shared::gap_sm(size))
                children props.action

[view "words"]
if let Some(title) = $props.title
    text "{$title}" text_wrap:wrap max_lines:(most_lines.title) ellipsis font_size:($tokens.title_scale())em font_weight:$theme.font_weight_strong a11y:hidden
text "{$props.message}" text_wrap:wrap max_lines:(most_lines.message) ellipsis a11y:hidden

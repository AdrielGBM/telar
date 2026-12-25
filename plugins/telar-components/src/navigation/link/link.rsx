[logic]
use crate::layout::control_part::control_part::PartMember;
use crate::layout::framed::framed::{FramedContext, corner_in};
use crate::look::ToneLook;
use crate::navigation::navigation_menu::context;
use crate::shared::{self, IconContent, IconContentProps, IconContentSize, Mark, icon_content};
use crate::{TooltipProps, tooltip};
use telar::focus::FocusId;
use telar::{BoxText, ControlSize, Handler, LinkTarget, Tone, Variant, use_membership};

/// A link's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when the link paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct LinkTokens {
    /// Corner of the wash a pointer resting on the link lays behind it. `None` is the theme's `radius_item`.
    #[token(or = shared::radius_item)]
    pub radius: Option<f32>,
}

/// Words that go somewhere when pressed, or when Enter is pressed on them: a route is pushed onto the application's history, an anchor is scrolled to, and an address outside the application is handed to the system.
///
/// Drawn in its tone, the theme's accent unless the call names one, made readable on the surface, at the size of the text around it and always underlined, so it is told from the words around it by more than its color. One that leaves the application says so twice: a drawn arrow after it, and a reader hears it named an external link. Ctrl, Cmd or Shift on the press ask for a view beside this one where there is one, as on a web page.
///
/// With an `icon` it is drawn as the icon in place of its words, with no underline and no arrow, and a tooltip shows the label, which stays its name, an external link's included. The icon and the arrow scale with the text around the link, as an icon set in a line of text does.
///
/// In the panel of a [`navigation_menu`](crate::navigation_menu), following it puts the panel away.
///
/// It is one box sized to its words: for a link inside a wrapping paragraph, write the paragraph as [`Text::runs`](telar::Text::runs) with a [`TextRun::to`](telar::TextRun::to) run instead.
///
/// Set at the edge of a framed box ([`FramedContext`]), the wash under the pointer is rounded concentric with the frame.
///
/// In the `action` of a list's or a tree's row it is a cell of the grid the rows make, reached with the grid's arrows rather than Tab ([`PartMember`](crate::PartMember)).
pub struct Props {
    /// What the link says: the words drawn, or with an `icon` the words its tooltip shows, and always its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn in place of the words, as large beside the text around the link as the theme's icon size is beside the body text: an icon, `set:name` (`icon:"lucide:book-open"`), or one of the catalog's marks, as a [`button`](crate::button)'s `icon` is.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// Where it goes.
    #[props(into)]
    pub to: LinkTarget,
    /// Marks the link as the current one of its set — the page being shown, in a navigation's links — so it is drawn in the theme's strong weight and announced as current. Off by default.
    #[props(into, default)]
    pub current: Reactive<bool>,
    /// What the link's color says: a named tone, or a color of the caller's, taken just far enough toward the ink to read on the theme's surface. `ink` is the ink of the text around it, for a link told apart by its underline alone.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// What sits before the words, in the link's ink: an `icon`.
    #[props(default)]
    pub leading: Children,
    /// What sits after the words, in the link's ink, before the arrow of a link that leaves the application.
    #[props(default)]
    pub trailing: Children,
    /// Runs when the link is pressed, before it is followed, handed the [`Press`]: whether the link then opens in place or beside.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// Amends the paint of the link's box — its **principal surface** — at rest and hovered. See [`telar::amend_surface`] for when a theme token or [`LinkTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let to = props.to.clone();
let icon = props.icon.clone();
let hint = icon.is_some().then(|| props.label.clone());
let look = ToneLook {
    tone: props.tone.clone(),
    variant: Variant::Ghost,
    selected: None,
    held: Reactive::default(),
    interactive: true,
};
let tokens = memo(LinkTokens::current);
let framed = use_membership::<FramedContext>();
let laid = signal(telar::Rect::default());
let around = signal(BoxText::initial());
let in_text = move || IconContentSize::InText(Reactive::of(move || around.get().em));
let held: RwSignal<Option<FocusId>> = signal(None);
let reach = PartMember::find().reached_by(held);
let pressed = {
    let (on_press, followed) = (props.on_press.clone(), context::link_followed());
    move |press: Press| {
        if let Some(on_press) = &on_press {
            on_press.run(press);
        }
        followed();
    }
};
if let Some(frame) = &framed {
    frame.stands(move || laid.get().height);
}

[view]
tooltip text:hint names_trigger
    row align:center text_wrap:nowrap radius:(corner_in(framed.as_ref(), $tokens.radius(), $text.lh)) surface:props.style track_rect:laid track_text:around
            color:(look.ink($text.ink)) hover_style(fill:(look.hovered($text.ink)))
            role:link to:props.to current:$props.current on_press:pressed track_focus_id:held reached_by:reach
            a11y_label:(shared::link_name($props.label, to.leaves()))
        row align:center gap:(shared::gap_sm(ControlSize::Regular))
            children props.leading
            if let Some(icon) = icon.clone()
                icon_content icon:icon size:(in_text())
            else
                text "{$props.label}" underline font_weight:(if $props.current { Some($theme.font_weight_strong) } else { None })
            children props.trailing
        if to.leaves() && icon.is_none()
            row align:center pad_start:(shared::gap_sm(ControlSize::Regular))
                icon_content icon:Mark::External size:(in_text())

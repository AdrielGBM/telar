[logic]
use std::rc::Rc;

use crate::layout::card::card_press::{CardPressProps, card_press, washed};
use crate::shared::icon_tile::{IconTileProps, icon_tile};
use crate::shared::trigger::TriggerMember;
use crate::shared::work_status::WorkStatus;
use crate::shared::{self, IconContent, Mark, MarkBeside, MarkProps, mark};
use crate::strings;
use telar::focus::FocusId;
use telar::{
    Clip, Color, ControlSize, Handler, LinkTarget, Role, Tone, Variant, amend_surface,
};

/// What a [`card`]'s title is to a reader where the card is not pressed as a whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum CardTitle {
    /// The heading of the section the card is, at its `heading_level`, and the section's name.
    #[default]
    Heading,
    /// Words drawn as a heading is, standing in no outline: the card is no section, and what holds it says what it is, as a list does of its items or a group named by the same words. For a card among many alike, such as a file in a list of them, where a heading each would crowd a reader's list of headings.
    Plain,
}

/// A card's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the card paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct CardTokens {
    /// Corner radius of the card. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the card's frame and what it holds, and round its footer, at the regular size, scaled with the card's own; a `ghost` card has none unless it is pressed as a whole. `None` is [`metrics::gap_lg`](crate::metrics::gap_lg).
    #[token(or = shared::gap_lg, scaled)]
    pub pad: Option<f32>,
    /// Width of the card's frame and of the rule over its footer. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
}

/// A frame round what belongs together, setting it apart from what is around it: a setting with its explanation, a summary, a plan to choose, a file in a list of them. How far it is set apart is its `variant`: framed by default, filled, both, or a `ghost` with no frame and no padding, a titled block of the page such as a settings group, or a row of a list.
///
/// It holds its `cover` edge to edge across its top, then its `title` with its `description` under it, an `icon` on a tile or the `media` it is handed at their start and its `action` at their end, then its `children` in a column, and last its `footer`, a row on the theme's quiet surface across its bottom, under a rule. Each part is drawn only when it is handed. The title stands closer to what it heads than the rows it holds stand to each other. So a card is a block, with a picture across its top, or a row, with a picture at its start.
///
/// A card with a `title` is a section a reader hears named by it, holding what the card shows, which a call's `role:article` makes a piece that stands alone, or, with a plain `title_kind`, no section, its title words for what holds it to name; one without is nothing of its own, and what it holds is read as it would be without it. For a card that is the frame of a radio, a checkbox or a switch, see [`control_card`](crate::control_card).
///
/// With `to` or `on_press` the whole card is pressed: a press anywhere on it that nothing inside it takes goes where `to` points or runs `on_press`, it takes the hover wash under the pointer and draws the focus ring round itself, and a reader hears one control, a link or a button named by its title and described by its description, where a card that is not pressed is a section with a heading. The controls in its `action`, its body and its footer stay pressed on their own, each its own Tab stop after the card's. A `ghost` card pressed as a whole keeps the padding of the others, so its wash and its ring stand clear of what it holds.
///
/// Set in the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover), a [`dialog`](crate::dialog), a [`drawer`](crate::drawer) or a [`collapsible`](crate::collapsible), it is pressed as a whole too and joins it as every control there does ([`TriggerMember`]): a button by its title that opens and shuts what the component shows, before its own `on_press` runs, heard expanded while that is open; under a menu it also opens on the downward arrow and draws the mark that says it drops something, and under a collapsible the [`disclosure_chevron`](crate::disclosure_chevron), or what its `open_mark` holds in place of either. What its slots hold is no part of the trigger ([`TriggerMember::slot`]).
pub struct Props {
    /// The card's heading, over its body, and the name a reader hears the card by: a section's, or the control's when it is pressed as a whole, which cannot be built without one. `None` (the default) draws no heading and leaves the card unnamed.
    #[props(some, into, default)]
    pub title: Option<Reactive<String>>,
    /// Where the title sits in the page's outline, [`HeadingLevel::One`] the page's own title. A card pressed as a whole is a control rather than a heading, and takes no level.
    pub heading_level: HeadingLevel = HeadingLevel::Three,
    /// What the title is to a reader: the heading of the section the card is (the default), or plain words, the card no section, for what holds it to say what it is. A card pressed as a whole is a control named by its title either way.
    #[props(default)]
    pub title_kind: CardTitle,
    /// How large the title is drawn, times the text around it, whatever its `heading_level`, which a reader hears unchanged: `title_scale:1.0` for a small tile that is still a section of the page. `None` (the default) is the size a [`heading`](crate::heading) of its level has ([`metrics::heading_scale`](crate::metrics::heading_scale)).
    #[props(some, default)]
    pub title_scale: Option<f32>,
    /// What the card is about, in a sentence, drawn quiet under its title, and what a reader hears the control described by when it is pressed as a whole. `None` (the default) draws nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// How the work the card stands for stands, which its title shows as an [`activity_item`](crate::activity_item)'s label does: done (the default) draws it as it is, running makes it shimmer as the theme's loading placeholders move, held still where motion is reduced, pending mutes it and failed draws it in the theme's error color. Never its meaning alone: the description says it too ("Uploading…", "Upload failed").
    #[props(into, default)]
    pub status: Reactive<WorkStatus>,
    /// Drawn at the card's start, beside its title and description, on a tile washed in its `tone` ([`TileTokens`](crate::TileTokens)), as tall as a control of the card's size by default: an icon, `set:name` (`icon:"lucide:folder"`), or one of the catalog's marks. Not heard: the title names the card. Cannot be set with `media`, which stands in the same place.
    #[props(some, into, default, excludes(media))]
    pub icon: Option<IconContent>,
    /// What the icon's color says: `ink`, the default, draws it in the ink of the card's text on a wash of that ink; a named tone or a color of the caller's marks what the card is about.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Ink),
    /// What pictures the card at its start, beside its title and description, for anything an `icon` is not: an [`avatar`](crate::avatar), a thumbnail. Read where it stands, before the title. Nothing by default.
    #[props(default)]
    pub media: Children,
    /// What acts on the card as a whole, a [`button`](crate::button) or a [`tag`](crate::tag), set at the end of its title and description, level with their top. Each control there is pressed on its own, even on a card pressed as a whole. Nothing by default.
    #[props(default)]
    pub action: Children,
    /// What stands in place of the mark saying it opens something, in a component's `trigger` slot, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// A picture of what the card shows, an `image` or any box, laid edge to edge across the card's top, above its title, and cut to its top corners. Nothing by default.
    #[props(default)]
    pub cover: Children,
    /// What the card holds, in a column, under its title.
    #[props(default)]
    pub children: Children,
    /// The actions on what the card shows, a row of [`button`](crate::button)s set at its end, on the theme's quiet surface across the card's bottom, under a rule. Nothing by default.
    #[props(default)]
    pub footer: Children,
    /// Makes the whole card a link to where it goes, followed on a press anywhere on it or on Enter once `on_press` has run: heard as a link named by the title, and named an external link, with an arrow after its title, where it leaves the application, as a [`link`](crate::link) is.
    #[props(some, into, default, excludes(loading))]
    pub to: Option<LinkTarget>,
    /// Makes the whole card a button named by its title, run on a press anywhere on it, Enter or Space, handed the [`Press`]: whether a `to` then opens in place or beside.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// Whether a card pressed as a whole cannot be pressed now: no press anywhere on it is taken, Tab passes it, a reader hears it disabled and its title is drawn muted. The controls it holds keep their own state. A card not pressed as a whole has nothing to disable.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Whether a card pressed as a whole is at work on its last press: a spinner in place of its icon or media, or before its title where it has neither, no press taken, and a reader told it is busy; it keeps its focus. Cannot be set with `to`: a link goes where it points rather than waiting on its press.
    #[props(into, default)]
    pub loading: Reactive<bool>,
    /// Space between this card's frame and what it holds, and round its footer, in logical px, a `ghost` card's too. `None` (the default) is [`CardTokens::pad`] at the card's size, and none on a `ghost` card not pressed as a whole.
    #[props(some, default)]
    pub pad: Option<f32>,
    /// Space between the rows this card holds, and between its title and the first of them, in logical px. `None` (the default) is [`metrics::gap_md`](crate::metrics::gap_md) between the rows and the closer [`metrics::gap_sm`](crate::metrics::gap_sm) under the title, at the card's size.
    #[props(some, default)]
    pub gap: Option<f32>,
    /// How large the card is drawn: its padding, the space between what it holds and its icon's tile, as [`ControlSize`] works them out. Its title is a heading, whose size is the text's, and what it holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// How far the card is set apart from what it sits on: `outline` (the default), the theme's border with no fill; `soft`, the quiet surface with no frame; `solid`, the quiet surface inside the border, for a card a view leads with; `ghost`, no frame, no fill and no padding. A reader meets every variant alike.
    pub variant: Variant = Variant::Outline,
    /// Amends the paint of the card, its **principal surface**, after the hover wash of a card pressed as a whole. See [`telar::amend_surface`] for when a theme token or [`CardTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let opener = TriggerMember::find();
let held: RwSignal<Option<FocusId>> = signal(None);
opener.claim(held);
let pressed = opener.opens() || props.to.is_some() || props.on_press.is_some();
if pressed && props.title.is_none() {
    return Err(LayoutError::Engine(
        "card: a card pressed as a whole is a control a reader hears by its title, so it needs a `title`".into(),
    ));
}
let unavailable = opener.disabled(props.disabled.clone());
let answer = opener.on_key();
let kept = opener.consumes();
let open_mark = {
    let mark = opener.mark(props.open_mark, props.size, MarkBeside::Control);
    Children::new(move || match mark.build()? {
        mark if mark.is_empty() => Ok(mark),
        mark => {
            let beside_the_words = LayoutStyle::row()
                .shrink(0.0)
                .align_self(AlignItems::CENTER);
            Ok(vec![box_item(Container::new(beside_the_words, mark)?)])
        }
    })
};
let press = {
    let (opener, on_press, loading) = (
        opener.clone(),
        props.on_press.clone(),
        props.loading.clone(),
    );
    move |pressed: Press| {
        if loading.get() {
            return;
        }
        opener.press();
        if let Some(on_press) = &on_press {
            on_press.run(pressed);
        }
    }
};
let leaves = {
    let to = props.to.clone();
    move || to.as_ref().is_some_and(LinkTarget::leaves)
};
let media = TriggerMember::slot(&props.media);
let action = TriggerMember::slot(&props.action);
let cover = TriggerMember::slot(&props.cover);
let body = TriggerMember::slot(&props.children);
let footer = TriggerMember::slot(&props.footer);
let hovered = signal(false);
let painted: Option<Handler<fn(RectStyle, Rect) -> RectStyle>> = match pressed {
    true => {
        let (style, unavailable) = (props.style.clone(), unavailable.clone());
        Some(Handler::from(move |rest: RectStyle, rect: Rect| {
            amend_surface(washed(rest, hovered.get() && !unavailable()), rect, &style)
        }))
    }
    false => props.style.clone(),
};
let size = props.size;
let variant = props.variant;
let framed = matches!(variant, Variant::Solid | Variant::Outline);
let fill = move || match variant {
    Variant::Solid | Variant::Soft => shared::surface_alt(),
    Variant::Outline | Variant::Ghost => Color::TRANSPARENT,
};
let own_pad = props.pad;
let pad = move |tokens: &CardTokens| match (own_pad, variant, pressed) {
    (Some(pad), _, _) => pad,
    (None, Variant::Ghost, false) => 0.0,
    (None, _, _) => tokens.pad(size),
};
let gap = props.gap;
let under_title = move || gap.unwrap_or_else(|| shared::gap_sm(size));
let between_rows = move || gap.unwrap_or_else(|| shared::gap_md(size));
let border_width = move |tokens: &CardTokens| if framed { tokens.border_width() } else { 0.0 };
let tokens = memo(CardTokens::current);
let heading_level = props.heading_level;
let outlined = props.title_kind == CardTitle::Heading;
let title_scale = props
    .title_scale
    .unwrap_or_else(|| shared::heading_scale(heading_level));
let region = (props.title.is_some() && !pressed && outlined).then_some(Role::Section);
let name = {
    let (title, named) = (props.title.clone(), region.is_some());
    move || match named {
        true => title.as_ref().map(|title| title.get()).unwrap_or_default(),
        false => String::new(),
    }
};
let pictured = props.icon.is_some() || props.media.is_handed();
let headed = props.title.is_some()
    || shared::may_say(&props.description)
    || props.action.is_handed()
    || pictured;
let bodied = headed || props.children.is_handed();
let running = {
    let status = props.status.clone();
    move || status.get().is_running()
};
let title_ink = {
    let status = props.status.clone();
    move |around: Color| status.get().ink(around)
};
// A ghost card draws no corner, and its words start at its very edge, where a rounded clip would cut the first letter.
let bare = variant == Variant::Ghost && !pressed && !props.cover.is_handed();
let inner = move || {
    let tokens = tokens.get();
    let border = border_width(&tokens);
    let radius = if bare { 0.0 } else { tokens.radius() };
    Clip::both()
        .rounded((radius - border).max(0.0))
        .inset(border)
};

[view]
if pressed
    card_press focus:held hovered:hovered disabled:(unavailable()) radius:($tokens.radius()) style:(props.style.clone())
        view frame
else
    view frame

[view "frame"]
col grow:(if pressed { 1.0 } else { 0.0 }) radius:($tokens.radius()) fill:(fill()) stroke:(shared::border()) stroke_width:(border_width(&$tokens))
        surface:painted role:(region.clone()) a11y_label:(name())
    col grow:1 clip:(inner())
        if props.cover.is_handed()
            col
                children cover
        if bodied
            col grow:1 gap:(under_title()) pad:(pad(&$tokens))
                if headed
                    row align:start gap:(shared::gap_md(size))
                        if let Some(icon) = props.icon.clone()
                            if $props.loading
                                row shrink:0 width:(crate::TileTokens::current().side(size)) height:(crate::TileTokens::current().side(size)) align:center justify:center
                                    spinner label:(strings::text(strings::LOADING)) label_hidden size:size a11y:hidden
                            else
                                icon_tile icon:icon tone:(props.tone.clone()) size:size
                        else if props.media.is_handed()
                            row shrink:0
                                row opacity:(if $props.loading { 0.0 } else { 1.0 })
                                    children media
                                if $props.loading
                                    row absolute:fill align:center justify:center
                                        spinner label:(strings::text(strings::LOADING)) label_hidden size:size a11y:hidden
                        else if $props.loading
                            row shrink:0 height:(shared::control_height(size)) align:center
                                spinner label:(strings::text(strings::LOADING)) label_hidden size:size a11y:hidden
                        col grow:1 shrink:1 min_width:0 gap:(shared::gap_sm(size)) color:(title_ink($text.ink))
                            if let Some(title) = props.title.clone()
                                if pressed
                                    row align:center gap:(shared::gap_sm(size)) role:button to:props.to track_focus_id:held ringed_by_frame:true
                                            a11y_label:(shared::link_name($title, leaves())) described:($props.description) busy:$props.loading
                                            color:(if unavailable() { shared::muted() } else { title_ink($text.ink) })
                                            on_press:press on_key:answer consumes_keys:(kept()) disabled:(unavailable())
                                        text "{$title}" font_size:(title_scale)em font_weight:$theme.font_weight_strong shimmer:(running())
                                        if leaves()
                                            mark name:Mark::External size:size
                                else if outlined
                                    text "{$title}" role:(Role::Heading(heading_level)) font_size:(title_scale)em font_weight:$theme.font_weight_strong shimmer:(running())
                                else
                                    text "{$title}" font_size:(title_scale)em font_weight:$theme.font_weight_strong shimmer:(running())
                            if let Some(description) = $props.description
                                if pressed
                                    text "{$description}" color:(shared::muted()) a11y:hidden
                                else
                                    text "{$description}" color:(shared::muted())
                        children open_mark
                        if props.action.is_handed()
                            row shrink:0 gap:(shared::gap_sm(size))
                                children action
                if props.children.is_handed()
                    col gap:(between_rows())
                        children body
        if props.footer.is_handed()
            row justify:end align:center wrap gap:(shared::gap_md(size)) pad:(pad(&$tokens))
                    fill:(if framed { shared::surface_alt() } else { Color::TRANSPARENT }) stroke:(shared::border()) stroke_width_top:(border_width(&$tokens))
                children footer

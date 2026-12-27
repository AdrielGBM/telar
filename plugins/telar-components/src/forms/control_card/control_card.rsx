[logic]
use std::rc::Rc;

use crate::forms::control_card::context::ControlCardContext;
use crate::layout::card::card_press::{CardPressProps, card_press, washed};
use crate::shared::icon_tile::{IconTileProps, icon_tile};
use crate::shared::{self, IconContent};
use crate::{CardProps, CardTokens, card};
use telar::{Border, ControlSize, Tone, amend_surface};

/// A [`card`](crate::card) that is the frame of the one [`radio`](crate::radio), [`checkbox`](crate::checkbox) or [`switch`](crate::switch) it holds, for a choice that needs more than its name to be made: a plan with its price, an export format with what it keeps. The control's label is the card's title, the card's `description` stands under it and an `icon` at the card's start, where a card draws what pictures it.
///
/// The whole card is the control's: a press anywhere on it is a press on the control, its frame is drawn in the control's tone and at the theme's strong width while the control is chosen, muted while it is disabled, it takes the hover wash under the pointer, as a [`card`](crate::card) pressed as a whole does, and it draws the control's focus ring round itself, the control drawing none. A reader hears the control as it is, described by the card's description, and the card as nothing of its own.
///
/// It finds its control through a [`ControlCardContext`], which the control finds as it builds: a radio in a card is still one of the [`radio_group`](crate::radio_group) around the card. Drawn as a card is, from [`CardTokens`].
pub struct Props {
    /// The control the card is the frame of: one radio, checkbox or switch, which finds the card as it builds.
    #[props(default)]
    pub children: Children,
    /// What the card says of the choice, under the control's label in the quieter ink of a caption, and what the control is described by. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Drawn at the card's start, before the control, on a tile washed in the control's ink as a [`card`](crate::card)'s icon is ([`TileTokens`](crate::TileTokens)): a picture of the choice. Not heard: the control's label names it.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// How large the card is drawn: its padding, its description and its icon, as [`ControlSize`] works them out; the size of the control it holds.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the card, its **principal surface**, in every state, after the frame the control's state gives it. See [`telar::amend_surface`] for when a theme token or [`CardTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// The card's frame and fill as the control's state and the pointer leave them, then the caller's amendment.
fn framed(
    control: ControlCardContext,
    hovered: RwSignal<bool>,
    style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
) -> Handler<fn(RectStyle, Rect) -> RectStyle> {
    Handler::from(move |rest: RectStyle, rect: Rect| {
        let ink = telar::use_theme_tokens().ink();
        let (frame, width) = match (control.disabled(), control.chosen()) {
            (true, _) => (shared::muted(), CardTokens::current().border_width()),
            (false, true) => (control.tone().color(ink), shared::border_width_strong()),
            (false, false) => (
                shared::control_border(),
                CardTokens::current().border_width(),
            ),
        };
        let lit = hovered.get() && !control.disabled();
        let rest = washed(rest.with_border(Border::uniform(frame, width)), lit);
        amend_surface(rest, rect, &style)
    })
}

let size = props.size;
let control = ControlCardContext::new(props.description.clone());
let focus = control.focus();
let hovered = signal(false);
let frame = framed(control.clone(), hovered, props.style.clone());

[view]
card_press focus:focus hovered:hovered disabled:(control.disabled()) radius:(CardTokens::current().radius()) style:(props.style.clone())
    card size:size style:(frame.clone())
        row gap:(shared::gap_md(size)) align:start color:(if control.disabled() { shared::muted() } else { $text.ink })
            if let Some(icon) = props.icon.clone()
                icon_tile icon:icon tone:(Reactive::default_to(|| Tone::Ink)) size:size
            col grow:1 min_width:0
                children props.children member_of:control
                if let Some(description) = $props.description
                    // Hidden from a reader, whom the control's own description already tells.
                    col pad_start:(control.label_start()) font_size:(size.text_scale() * shared::CAPTION_RATIO)em
                            color:(if control.disabled() { shared::muted() } else { $text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA) }) a11y:hidden
                        text "{$description}"

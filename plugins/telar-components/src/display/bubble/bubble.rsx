[logic]
use std::rc::Rc;

use crate::display::bubble::bubble_group::BubbleGroupContext;
use crate::look::ToneLook;
use crate::shared::trigger::TriggerMember;
use crate::shared::{self, Mark, MarkProps, mark};
use crate::strings;
use telar::focus::FocusId;
use telar::{
    BorderRadius, ControlSize, Cursor, Handler, LinkTarget, NodeId, Rect, Role, SizeDimension,
    Tone, Variant, use_direction_at, use_membership,
};

/// Where a [`bubble`] stands across the line it is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum BubbleAlign {
    /// At the start of the line, the left in left-to-right text and the right in right-to-left text: what the others in a conversation said.
    #[default]
    Start,
    /// At the end of the line: what the person reading said.
    End,
}

/// Where along the edge of a [`bubble`] its reactions sit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum ReactionsAlign {
    /// On the side the bubble stands on ([`BubbleAlign`]): at the start of what the others said and at the end of what the person reading said, as a conversation places them.
    #[default]
    Bubble,
    /// At the start of the edge, wherever the bubble stands.
    Start,
    /// At the end of the edge, wherever the bubble stands.
    End,
}

/// Which edge of a [`bubble`] its reactions lie over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum ReactionsSide {
    /// Its top edge.
    Above,
    /// Its bottom edge.
    #[default]
    Below,
}

/// A bubble's own tokens, which an application's theme supplies through a `#[theme(extension)]` field: a [`bubble`]'s and a [`bubble_group`](crate::bubble_group)'s.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the bubble paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct BubbleTokens {
    /// Corner radius of a bubble. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Corner radius on a bubble's own side where it meets the bubble before it or after it in a group. `None` is the theme's `radius_item`.
    #[token(or = shared::radius_item)]
    pub joined_radius: Option<f32>,
    /// Space between a bubble's edge and what it holds, across, at the regular size, scaled with the bubble's own; its reactions are set in by as much from the edge they line up with. `None` is [`gap_lg`](crate::metrics::gap_lg).
    #[token(or = shared::gap_lg, scaled)]
    pub pad_x: Option<f32>,
    /// Space between a bubble's edge and what it holds, down, at the regular size, scaled with the bubble's own; its reactions lie over its edge by as much. `None` is [`gap_sm`](crate::metrics::gap_sm).
    #[token(or = shared::gap_sm, scaled)]
    pub pad_y: Option<f32>,
    /// The share of the width it is placed in that a bubble grows to at most, as wide as what it holds below that. `None` is three quarters.
    #[token(or = || 0.75)]
    pub max_share: Option<f32>,
    /// Space between the bubbles of a group. `None` is [`gap_xs`](crate::metrics::gap_xs) at the regular size.
    #[token(or = || shared::gap_xs(ControlSize::Regular))]
    pub group_gap: Option<f32>,
    /// Width of the outline variant's frame. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
}

/// Words, or short content, framed as said by someone: a message in a conversation, a quoted reply, a suggested answer.
///
/// It is as wide as what it holds, up to a share of the width it is placed in ([`BubbleTokens::max_share`]), and stands at the start of that width or at its end (`align`), each following the writing direction. Its look is a `variant` and a `tone`, as a [`button`](crate::button)'s and a [`tag`](crate::tag)'s are: a variant is emphasis alone, so a `ghost` bubble keeps its padding and its place, and one across the whole width is the caller's placement (`max_width:100%` on the call). What a tone means is never its color alone: a `danger` bubble says what went wrong in its words.
///
/// A reader hears what it holds, as it would without the bubble. With `to` or `on_press` the whole bubble is one control, a link or a button named by its words, with the focus ring round it; a link that leaves the application draws an arrow after them and is named an external link. Set in the `trigger` slot of a [`popover`](crate::popover), a [`menu`](crate::menu), a [`dialog`](crate::dialog) or a [`drawer`](crate::drawer), it joins it as every control there does ([`TriggerMember`]): a button by its words that opens and shuts what the component shows, heard expanded while that is open, the full error a failed message opens. It draws no caret there, since the mark would break its shape. A bubble pressed as a whole holds words and pictures, never a control of its own.
///
/// Its `reactions` lie over its top or its bottom edge (`reactions_side`), on the side the bubble stands on or at the edge's start or end (`reactions_align`), as far in as its padding, so they never cover what it holds, and the bubble keeps the room they stand out by, so the bubble before or after it is not covered either. Reactions a reader cannot press take a `reactions_label`, the words for what they show, and are heard once, as one picture: "Reactions: thumbs up, fire and 8 more", rather than each glyph and each count; reactions that are buttons take none, each heard by its own name, its own Tab stop.
///
/// In a [`bubble_group`](crate::bubble_group) the corners on its own side where it meets the bubble before it or after it are rounded less ([`BubbleTokens::joined_radius`]).
pub struct Props {
    /// What the bubble says: words, a picture, a quoted reply.
    #[props(default)]
    pub children: Children,
    /// What the bubble's color says: a named tone, or a color of the caller's (`tone:$theme.brand`, `tone:#ff8800`), from which every state and the ink are worked out alike.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How the bubble carries its color: filled, a wash, a frame, or no surface.
    #[props(default)]
    pub variant: Variant,
    /// How large the bubble is drawn: its padding and its words, as [`ControlSize`] works them out. What it holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Where the bubble stands across the line it is in: at its start, by default, or at its end, each following the writing direction.
    #[props(default)]
    pub align: BubbleAlign,
    /// Makes the whole bubble a link to where it goes, followed on a press or on Enter once `on_press` has run: heard as a link named by its words, and named an external link, with an arrow after them, where it leaves the application.
    #[props(some, into, default)]
    pub to: Option<LinkTarget>,
    /// Makes the whole bubble a button named by its words, run on a press, Enter or Space, handed the [`Press`]: whether a `to` then opens in place or beside.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// What the people who read the bubble answered it with: glyphs and counts drawn as one picture, named by `reactions_label`, or buttons each heard by its own name. Nothing by default.
    #[props(default)]
    pub reactions: Children,
    /// The words for what the `reactions` show, "thumbs up, fire", which makes them one picture a reader hears once, "Reactions: thumbs up, fire", in place of what they hold. `None` (the default) leaves them read as they are, for reactions that are buttons.
    #[props(some, into, default)]
    pub reactions_label: Option<Reactive<String>>,
    /// How many more reactions there are than the `reactions_label` names, heard after them, "and 8 more". `0` (the default) says nothing more.
    #[props(into, default)]
    pub reactions_more: Reactive<usize>,
    /// Which edge of the bubble the reactions lie over: its bottom, by default, or its top.
    #[props(default)]
    pub reactions_side: ReactionsSide,
    /// Where along that edge the reactions sit, set in from it by the bubble's padding: on the side the bubble stands on, by default, or at the edge's start or its end.
    #[props(default)]
    pub reactions_align: ReactionsAlign,
    /// Amends the paint of the bubble — its **principal surface** — at rest, hovered and pressed. See [`telar::amend_surface`] for when a theme token or [`BubbleTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let opener = TriggerMember::find();
let held: RwSignal<Option<FocusId>> = signal(None);
opener.claim(held);
let pressable = opener.opens() || props.to.is_some() || props.on_press.is_some();
let unavailable = opener.disabled(Reactive::default());
let answer = opener.on_key();
let kept = opener.consumes();
let press = {
    let (opener, on_press) = (opener.clone(), props.on_press.clone());
    move |pressed: Press| {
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
let words = TriggerMember::slot(&props.children).without_membership::<BubbleGroupContext>();
let reactions =
    TriggerMember::slot(&props.reactions).without_membership::<BubbleGroupContext>();
let size = props.size;
let align = props.align;
let tokens = memo(BubbleTokens::current);
let look = ToneLook {
    tone: props.tone.clone(),
    variant: props.variant,
    selected: None,
    held: Reactive::default(),
    interactive: pressable,
};
let me: RwSignal<Option<NodeId>> = signal(None);
let touching: Rc<dyn Fn() -> (bool, bool)> = match use_membership::<BubbleGroupContext>() {
    Some(group) => Rc::new(group.join(me)),
    None => Rc::new(|| (false, false)),
};
let corners = move || {
    let tokens = tokens.get();
    let (full, joined) = (tokens.radius(), tokens.joined_radius());
    let (before, after) = touching();
    let near = |meets: bool| if meets { joined } else { full };
    let (start, end) = match align {
        BubbleAlign::Start => ((near(before), near(after)), (full, full)),
        BubbleAlign::End => ((full, full), (near(before), near(after))),
    };
    let rtl = me.get().is_some_and(|node| use_direction_at(node).is_rtl());
    let ((top_left, bottom_left), (top_right, bottom_right)) = match rtl {
        true => (end, start),
        false => (start, end),
    };
    BorderRadius {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
};
let reacted = props.reactions.is_handed();
let side = props.reactions_side;
let reactions_align = match props.reactions_align {
    ReactionsAlign::Bubble => align,
    ReactionsAlign::Start => BubbleAlign::Start,
    ReactionsAlign::End => BubbleAlign::End,
};
let laid = signal(Rect::default());
let stands_out = move |on: ReactionsSide| match reacted && side == on {
    true => (laid.get().height - tokens.get().pad_y(size)).max(0.0),
    false => 0.0,
};
let holds_reactions = move || match reacted {
    true => laid.get().width + tokens.get().pad_x(size),
    false => 0.0,
};
let edge = move |at: BubbleAlign| match reactions_align == at {
    true => SizeDimension::Px(tokens.get().pad_x(size)),
    false => SizeDimension::Auto,
};
let at_edge = move |on: ReactionsSide| match side == on {
    true => SizeDimension::Px(0.0),
    false => SizeDimension::Auto,
};
let pictured = props.reactions_label.is_some();
let heard = {
    let (label, more) = (props.reactions_label.clone(), props.reactions_more.clone());
    move || {
        let names = label.as_ref().map(|label| label.get()).unwrap_or_default();
        match more.get() {
            0 => strings::text_with(strings::REACTIONS, &[("names", &names)]),
            more => strings::text_with(
                strings::REACTIONS_AND_MORE,
                &[("names", &names), ("count", &more.to_string())],
            ),
        }
    }
};

[style]
@face
    pad_x: ($tokens.pad_x(size))
    pad_y: ($tokens.pad_y(size))
    min_width: 0
    font_size: (size.text_scale())em
    radius_top_left: (corners().top_left)
    radius_top_right: (corners().top_right)
    radius_bottom_right: (corners().bottom_right)
    radius_bottom_left: (corners().bottom_left)
    stroke_width: ($tokens.border_width())

@reactions
    inset_top: (at_edge(ReactionsSide::Above))
    inset_bottom: (at_edge(ReactionsSide::Below))
    inset_start: (edge(BubbleAlign::Start))
    inset_end: (edge(BubbleAlign::End))

[view]
if align == BubbleAlign::Start
    col align_self:start track_node_id:me max_width:(SizeDimension::Percent($tokens.max_share())) min_width:(holds_reactions())
            pad_top:(stands_out(ReactionsSide::Above)) pad_bottom:(stands_out(ReactionsSide::Below))
        view surface
        if reacted
            view reactions
else
    col align_self:end track_node_id:me max_width:(SizeDimension::Percent($tokens.max_share())) min_width:(holds_reactions())
            pad_top:(stands_out(ReactionsSide::Above)) pad_bottom:(stands_out(ReactionsSide::Below))
        view surface
        if reacted
            view reactions

[view "surface"]
if pressable
    col @face role:button to:props.to track_focus_id:held disabled:(unavailable()) cursor:pointer
            on_press:press on_key:answer consumes_keys:(kept()) look:look surface:props.style
        view words
else
    col @face look:look surface:props.style
        view words

[view "words"]
row align:end gap:(shared::gap_sm(size)) min_width:0
    col grow:1 shrink:1 gap:(shared::gap_sm(size)) min_width:0
        children words
    if leaves()
        row shrink:0 a11y_label:(shared::external_link_mark())
            mark name:Mark::External size:size

[view "reactions"]
if pictured
    row @reactions absolute track_rect:laid role:(Role::Drawing) a11y_label:(heard())
        row align:center gap:(shared::gap_xs(size)) a11y:hidden
            children reactions
else
    row @reactions absolute track_rect:laid align:center gap:(shared::gap_xs(size))
        children reactions

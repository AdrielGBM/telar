[logic]
use crate::layout::control_part::control_part::PartMember;
use crate::layout::framed::framed::{FramedContext, corner_in};
use crate::look::ToneLook;
use crate::shared::trigger::TriggerMember;
use crate::shared::{self, Mark, MarkBeside, MarkProps, mark};
use telar::focus::FocusId;
use telar::{Binding, ControlSize, LayoutError, Rect, Tone, Variant, use_membership};

/// A tag's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when the tag paints and lays out, so a theme that moves the role still moves every tag it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TagTokens {
    /// Corner radius. `None` is the theme's `radius_item`, the corner of a key cap; a class with `radius:full` makes a pill of one tag.
    #[token(or = shared::radius_item)]
    pub radius: Option<f32>,
    /// Space between the edge and the label at the regular size, scaled with the tag's own. `None` is [`gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad_x: Option<f32>,
    /// Width of the outline variant's frame, and of the frame round a filter that is not selected. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
}

/// A short label for a status ("Saved"), a category ("Beta"), a value the user removes ("Logo ×") or a filter they select, at a caption's share of the text around it.
///
/// What it does follows from the props it is handed: none of them is static text, neither a control nor a Tab stop; `selected` or `on_toggle` makes the tag a filter, a toggle button, as `checkbox` takes them; a control in `action` is the caller's to act on the tag with, at its end. A filter with an action is a toggle with that control beside it, inside one tag. Set in the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover) or another component that opens something, it joins it as every control there does ([`TriggerMember`]): a button that a press, Enter or Space opens and shuts what the component shows with, heard expanded while that is open and pointing at it, as a button that opens a menu or a dialog. A press there does nothing else: a filter flips no state of its own and is heard as no toggle, drawn selected while `selected` reads true, as what the component shows sets it, the filter a menu of choices opens from; `on_toggle` there is refused as the tag builds. What its `leading`, `trailing` and `action` hold is no part of the trigger ([`TriggerMember::slot`]): a remove button in `action` removes and opens nothing. Under a menu it also opens on the downward arrow and draws the mark that says it drops something after what it holds, and under a [`collapsible`](crate::collapsible) the [`disclosure_chevron`](crate::disclosure_chevron), each at its words' caption scale, as the tick of a filter is, or what its `open_mark` holds in place of either. A counter names itself through `a11y_label` on the call: `tag label:"3" a11y_label:"3 unread comments"`.
///
/// A filter's toggle, and a tag in a trigger, answers the pointer in every variant: a filled tag steps its fill away from its ink, a soft or outline one deepens a wash of its color, and a ghost one shows the theme's wash. A static tag never reacts to the pointer.
///
/// A ghost tag has no surface: its label, and what sits beside it, carry the tone alone, in an ink that reads on the surface under it; its toggle shows a surface only under the pointer.
///
///
/// In the `action` of a list's or a tree's row, a filter is a cell of the grid the rows make, reached with the grid's arrows rather than Tab, as a remove button in its own `action` is ([`PartMember`](crate::PartMember)); a filter holding a remove button is two controls, which a row's action refuses in one box.
/// What it holds in `action` is set into its frame ([`FramedContext`]): a remove button there stands as far from the tag's end as from its top and bottom, and is rounded concentric with the corner the tag paints, a pill's included. A tag set at the edge of a framed box is rounded concentric with that frame in turn.
pub struct Props {
    /// The words on the tag, which also name it to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// What the tag's color says: a named tone, or a color of the caller's (`tone:$theme.brand`, `tone:#ff8800`), from which every state and the ink are worked out alike. `transparent` is transparent.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How large the tag is drawn: its height, text, padding and gaps, as [`ControlSize`] works them out. A control in `action` is sized where it is written: a small button drawn as an icon is as tall as a regular tag, and as a small tag round an action.
    #[props(default)]
    pub size: ControlSize,
    /// How the tag carries its color.
    #[props(default)]
    pub variant: Variant,
    /// What sits before the label, in the label's ink: an `icon`, a `spinner`. Inside the toggle when the tag is a filter.
    #[props(default)]
    pub leading: Children,
    /// What sits after the label, in the label's ink.
    #[props(default)]
    pub trailing: Children,
    /// What stands in place of the mark saying it opens something, in a component's `trigger` slot, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// A control the caller acts on the tag with, at its end: a remove button, an "Open in a new tab" one. It is outside the toggle when the tag is a filter, a Tab stop of its own; it brings its own name, behavior and pointer target, which the tag keeps clear of the toggle beside it.
    #[props(default)]
    pub action: Children,
    /// Makes the tag a filter bound to this state, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)): a toggle button a press flips, drawn in its variant and tone and ticked while on, and in a neutral frame while off; a soft one is framed in its tone while on as well, and a ghost one has no frame, and is held in the theme's wash while on. `None` with an `on_toggle` is a filter that keeps its own state, starting off. In a `trigger` slot a press flips nothing, so the state is drawn as the caller sets it alone.
    #[props(some, into, default)]
    pub selected: Option<Binding<bool>>,
    /// Makes the tag a filter too, and fires with the new state on every press. Refused in a `trigger` slot, where a press flips nothing.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(bool)>>,
    /// Whether the tag is unavailable. While true it draws muted, in a muted wash where its variant is filled and a muted frame where it is outlined, and is announced as disabled; a filter or a tag in a trigger takes no pointer, key or assistive press and is skipped by Tab, and the control in `action` is disabled with it.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of the tag — its **principal surface** — whatever it does. See [`telar::amend_surface`] for when a theme token or [`TagTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// How tall the tag's body stands at `size`: half a control and a spacing unit, so a tag moves half as far between sizes as a control does, and never below the smallest pointer target where it is `pressable`, a filter or in a trigger.
pub(crate) fn body_height(size: ControlSize, pressable: bool) -> f32 {
    let height =
        (shared::control_height(size) / 2.0 + shared::spacing(ControlSize::Regular)).round();
    match pressable {
        true => height.max(shared::MIN_TARGET),
        false => height,
    }
}

let opener = TriggerMember::find();
if opener.opens() && props.on_toggle.is_some() {
    return Err(LayoutError::Engine(
    "a `tag` set in a `trigger` slot opens what the component shows on a press and flips no state of its own: drop `on_toggle`, and hand `selected` the state the component it opens sets".into(),
));
}
let filter = shared::toggle_state(&props.selected, &props.on_toggle);
let toggle = filter.clone().filter(|_| !opener.opens());
let pressable = filter.is_some() || opener.opens();
let held: RwSignal<Option<FocusId>> = signal(None);
let unavailable = opener.disabled(props.disabled.clone());
let part = PartMember::find();
let reach = part.reached_by(held, {
    let unavailable = unavailable.clone();
    move || pressable && !unavailable()
});
let leading = TriggerMember::slot(&props.leading);
let trailing = TriggerMember::slot(&props.trailing);
let action = TriggerMember::slot(&props.action);
opener.claim(held);
let size = props.size;
let on_toggle = props.on_toggle.clone();
let look = ToneLook {
    tone: props.tone.clone(),
    variant: props.variant,
    selected: filter.clone(),
    held: Reactive::default(),
    interactive: pressable,
};
let tokens = memo(TagTokens::current);
let framed = use_membership::<FramedContext>();
if let Some(frame) = &framed {
    frame.stands(move || body_height(size, pressable));
}
let corner = {
    let framed = framed.clone();
    move || {
        corner_in(
            framed.as_ref(),
            tokens.get().radius(),
            body_height(size, pressable),
        )
    }
};
let laid = signal(Rect::default());
let own_frame = {
    let (style, corner) = (props.style.clone(), corner.clone());
    FramedContext::new(
        move || shared::painted_corner(corner(), laid.get(), &style),
        move |height| (body_height(size, pressable).max(height) - height) / 2.0,
    )
};
let action_end = {
    let frame = own_frame.clone();
    move || {
        frame
            .standing_height()
            .map_or(0.0, |height| frame.inset(height))
    }
};
let press = pressable.then(|| {
    let (part, toggle, opener) = (part.clone(), toggle.clone(), opener.clone());
    Handler::from(move |_: Press| {
        part.pressed();
        if let Some(selected) = &toggle {
            shared::flip(selected, on_toggle.as_ref());
        }
        opener.press();
    })
});
let min_width = if pressable { shared::MIN_TARGET } else { 0.0 };
let open_mark = opener.mark(props.open_mark, size, MarkBeside::Caption);
let answer = opener.on_key();
let kept = opener.consumes();
if let Some(answer) = answer.clone() {
    let kept = kept.clone();
    part.hears(answer, move || kept().unwrap_or_default());
}
let ink = {
    let (look, unavailable) = (look.clone(), unavailable.clone());
    move |around: Color| match unavailable() {
        true => shared::muted(),
        false => look.ink(around),
    }
};
let fill = {
    let (look, unavailable) = (look.clone(), unavailable.clone());
    move |around: Color| match (unavailable(), look.disabled_fill()) {
        (true, Some(muted)) => muted,
        _ => look.fill(around),
    }
};
let frame = {
    let (look, unavailable) = (look.clone(), unavailable.clone());
    move |around: Color| match (unavailable(), look.disabled_frame()) {
        (true, Some(muted)) => muted,
        _ => look.frame(around),
    }
};

[style]
@body
    align: center
    gap: (shared::gap_sm(size))
    pad_x: ($tokens.pad_x(size))
    color: (ink($text.ink))

[view]
row align:stretch font_size:(size.text_scale() * shared::CAPTION_RATIO)em text_wrap:nowrap surface:props.style track_rect:laid
        fill:(fill($text.ink)) stroke:(frame($text.ink)) disabled:(unavailable())
        radius:(corner()) stroke_width:($tokens.border_width())
    row @body role:(pressable.then_some(Role::Button)) toggled:toggle cursor:pointer on_press:(press.clone())
            track_focus_id:held reached_by:reach on_key:answer consumes_keys:(kept())
            min_height:(body_height(size, pressable)) min_width:(min_width)
            radius:(corner()) fill:transparent
            hover_style(fill:(look.hovered($text.ink))) active_style(fill:(look.pressed($text.ink)))
        if let Some(selected) = filter.clone()
            row shown:$selected
                mark name:Mark::Check size:size beside:MarkBeside::Caption
        children leading
        text "{$props.label}"
        children trailing
        children open_mark
    // The ink is declared on each part rather than on the tag, so every part reads the ink of the place the tag sits in rather than the one it works out from it.
    row align:center pad_end:(action_end()) color:(ink($text.ink))
        children action member_of:own_frame

[logic]
use crate::layout::control_part::control_part::PartMember;
use crate::navigation::breadcrumb::breadcrumb_gap::{BreadcrumbGapProps, breadcrumb_gap};
use crate::navigation::breadcrumb::context::{
    BreadcrumbContext, Crumb, FIT_SLACK, Standing, words_width,
};
use crate::shared::trigger::TriggerMember;
use crate::shared::{self, Mark, MarkBeside};
use crate::{TooltipProps, tooltip};
use telar::focus::FocusId;
use telar::{Handler, LinkTarget, NodeId, Rect, use_membership};

/// One level of a [`breadcrumb`](crate::breadcrumb)'s path, from the top down to the page shown, which its breadcrumb draws with a separator after every crumb but the last.
///
/// With `to` it is a link to the page of its level, followed on a press or on Enter once `on_press` has run; with `on_press` alone it is a button, for a level a press goes back to that has no address, as a page of a navigation stack; with neither it is words. The last crumb is the page shown: words in the theme's strong weight, heard as the current page and pressed nowhere, whatever it is handed, and cut short with an ellipsis where the breadcrumb has no more room, its words whole in a tooltip.
///
/// Set in the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover), a [`dialog`](crate::dialog) or a [`drawer`](crate::drawer), it joins it as every control there does ([`TriggerMember`]): a button by its label that a press, Enter or Space opens what the component shows with, heard expanded while that is open and pointing at it, and under a menu opening on the downward arrow and drawing the caret, or what its `open_mark` holds, after its words; the page shown set there is such a button too, heard as the current page. It goes nowhere there, so it takes no `to`. Built outside a breadcrumb, it is refused as it builds.
pub struct Props {
    /// What the crumb says, and the name a reader hears it by.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where it goes, which makes it a link: the page of its level, or an address outside the application, which it marks. Unused while it is the last crumb.
    #[props(some, into, default)]
    pub to: Option<LinkTarget>,
    /// Runs as it is pressed, before a link is followed, handed the [`Press`]: whether the link then opens in place or beside; alone, it makes the crumb a button. Unused while it is the last crumb, unless it stands in a trigger.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// What stands in place of the mark saying it opens something, in a component's `trigger` slot, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Amends the paint of the crumb, its **principal surface**, at rest and hovered.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let Some(trail) = use_membership::<BreadcrumbContext>() else {
    return Err(LayoutError::Engine(
        "a `breadcrumb_item` stands among the crumbs of a `breadcrumb`".into(),
    ));
};
let opener = TriggerMember::find();
if opener.opens() && props.to.is_some() {
    return Err(LayoutError::Engine(
    "a `breadcrumb_item` in a `trigger` opens what the trigger shows, so it goes nowhere: drop `to`".into(),
));
}
let held: RwSignal<Option<FocusId>> = signal(None);
opener.claim(held);
let size = trail.size();
let opens = opener.opens();
let pressable = opens || props.to.is_some() || props.on_press.is_some();
let unavailable = opener.disabled(Reactive::default());
let part = PartMember::find();
let reach = part.reached_by(held, {
    let unavailable = unavailable.clone();
    move || pressable && !unavailable()
});
let answer = opener.on_key();
let kept = opener.consumes();
if let Some(answer) = answer.clone() {
    let kept = kept.clone();
    part.hears(answer, move || kept().unwrap_or_default());
}
let open_mark = opener.mark(props.open_mark, size, MarkBeside::Control);
let press = {
    let (opener, on_press) = (opener.clone(), props.on_press.clone());
    move |pressed: Press| {
        part.pressed();
        opener.press();
        if let Some(on_press) = &on_press {
            on_press.run(pressed);
        }
    }
};
let leaves = props.to.as_ref().is_some_and(LinkTarget::leaves);
let separator = trail
    .separator()
    .map(|separator| TriggerMember::slot(&separator));
let gap = {
    let trail = trail.clone();
    TriggerMember::slot(&Children::one(move || {
        breadcrumb_gap(BreadcrumbGapProps::props().trail(trail.clone()).build())
    }))
};

let node: RwSignal<Option<NodeId>> = signal(None);
let width = signal(None::<f32>);
let me = trail.join(
    node,
    Crumb {
        label: props.label.clone(),
        to: props.to.clone(),
        on_press: props.on_press.clone(),
        width,
    },
);
let standing = {
    let trail = trail.clone();
    memo(move || trail.standing(me))
};
let current = move || standing.get() == Standing::Current;
let weight = move || current().then(shared::strong_weight);
let item_rect = signal(Rect::default());
let face_rect = signal(Rect::default());
let words_rect = signal(Rect::default());
let gap_rect = signal(Rect::default());
let natural = {
    let label = props.label.clone();
    memo(move || {
        let at = node.get()?;
        Some(words_width(&label.get(), at, size, current()))
    })
};
let cut = move || {
    let drawn = words_rect.get().width;
    face_rect.get().width > 0.0
        && natural
            .get()
            .is_some_and(|natural| natural > drawn + FIT_SLACK)
};
let around_words = signal(None::<f32>);
effect({
    let trail = trail.clone();
    move || {
        let Some(natural) = natural.get() else {
            return;
        };
        let (item, face, words) = (item_rect.get(), face_rect.get(), words_rect.get());
        // A crumb cut short tells nothing of how wide it stands whole, so the room around its words is kept from when they last stood whole.
        if face.width > 0.0 && words.width + FIT_SLACK >= natural {
            let around = face.width - words.width;
            if around_words
                .peek()
                .is_none_or(|was| (was - around).abs() > FIT_SLACK)
            {
                around_words.set(Some(around));
            }
            if untrack(|| standing.get()) == Standing::Level && item.width > face.width {
                untrack(|| trail.separator_drawn(item.width - face.width));
            }
        }
        let Some(around) = around_words.peek() else {
            return;
        };
        let whole = around + natural;
        if width
            .peek()
            .is_none_or(|was| (was - whole).abs() > FIT_SLACK)
        {
            width.set(Some(whole));
        }
    }
});
effect({
    let trail = trail.clone();
    move || {
        let laid = gap_rect.get().width;
        if laid > 0.0 {
            untrack(|| trail.gap_drawn(laid));
        }
    }
});

[style]
@face
    align: center
    gap: (shared::gap_sm(size))
    min_height: (shared::control_height(size))
    pad_x: (shared::gap_md(size))
    radius: (shared::radius_control())
    font_size: (size.text_scale())em

[view]
row track_node_id:node align:center min_width:0 shrink:(if current() && width.get().is_some() { 1.0 } else { 0.0 })
    match $standing as standing key *standing
        Standing::Level
            row role:listitem align:center gap:(shared::gap_sm(size)) track_rect:item_rect
                if pressable
                    view control
                else
                    row @face surface:props.style track_rect:face_rect
                        view words
                view separator
        Standing::Current
            if opens
                row role:listitem align:center shrink:1 min_width:0 track_rect:item_rect
                    view control
            else
                row role:listitem current a11y_label:$props.label align:center shrink:1 min_width:0 track_rect:item_rect
                    row @face shrink:1 min_width:0 a11y:hidden surface:props.style track_rect:face_rect
                        view words
        Standing::Gap
            row role:listitem align:center gap:(shared::gap_sm(size)) track_rect:gap_rect
                children gap
                view separator
        Standing::LeftOut

[view "control"]
row @face role:button to:props.to current:(current()) disabled:(unavailable())
        a11y_label:(shared::link_name($props.label, leaves)) track_focus_id:held reached_by:(reach.clone()) on_press:press on_key:answer consumes_keys:(kept())
        shrink:1 min_width:0 color:(if unavailable() { shared::muted() } else { $text.ink }) surface:props.style track_rect:face_rect
        hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash()))
    view words
    children open_mark
    if leaves
        mark name:Mark::External size:size

[view "words"]
row track_rect:words_rect shrink:1 min_width:0
    if cut()
        tooltip text:(props.label.clone()) names_trigger size:size shrink:1 min_width:0
            text "{$props.label}" max_lines:1 ellipsis text_wrap:nowrap shrink:1 min_width:0 font_weight:(weight())
    else
        text "{$props.label}" max_lines:1 ellipsis text_wrap:nowrap shrink:1 min_width:0 font_weight:(weight())

[view "separator"]
row a11y:hidden align:center pad_end:(shared::gap_sm(size)) color:(shared::muted()) font_size:(size.text_scale())em
    if let Some(separator) = separator.clone()
        children separator
    else
        mark name:Mark::ChevronForward size:size

[logic]
use crate::collections::list::list::ListTokens;
use crate::display::activity::activity::ActivityContext;
use crate::shared::row_detail::{RowDetailProps, row_detail};
use crate::shared::row_leading::{RowLeadingProps, row_leading};
use crate::shared::trigger::TriggerMember;
use crate::shared::work_status::WorkStatus;
use crate::shared::{
    self, IconContent, IconContentProps, Mark, MarkBeside, MarkProps, icon_content, mark,
};
use crate::{TooltipProps, tooltip};
use telar::focus::FocusId;
use telar::{Color, ControlSize, Handler, LinkTarget, Role, use_membership};

/// One thing that happened, is happening or will, on a line: a step an agent took, an entry of an audit log, a stage of a deploy, a "Synced" standing alone. Its rows stand in an [`activity`](crate::activity), or it stands alone outside one.
///
/// It is shaped as a [`list`](crate::list)'s row is: what sits in `leading`, its `label` on one line, ending in an ellipsis where it has no room, the `detail` after it, which is never cut (a count, a duration, a diff stat), and what sits in `trailing`. What it draws is not heard: a reader hears its label, described by its detail, so an icon in its slots says nothing, and an item drawn as an `icon` alone is still heard by its label, which a tooltip shows.
///
/// Its `status` says how the work stands, in looks its words say too: a running item's label shimmers as the theme's loading placeholders move, held still where motion is reduced; a failed one's label is in the theme's error color and a pending one's muted, as a list row's state colors its label alone, so "Failed to run tests" says what the color does. A running item is a status that a reader hears as it appears and each time its label changes, with nothing round it, and it stays one once it has run, so the words it ends on, "Ran 42 tests", are heard too. An item that is a control stands instead inside a status with no name, from the start wherever its status can ever read running, so a reader hears the control once and its new name each time it changes.
///
/// On its own it is words, no control and no Tab stop. With `to` it is a link named by its label, one that leaves the application named an external link and drawn with an arrow after what it holds; with `on_press` it is a button, a checkpoint's "Restore to here"; either is `disabled` while what it does is unavailable. Set in the `trigger` slot of a [`collapsible`](crate::collapsible), a [`dialog`](crate::dialog), a [`drawer`](crate::drawer), a [`popover`](crate::popover) or a [`menu`](crate::menu), it joins it as every control there does ([`TriggerMember`]): a button by its label that a press, Enter or Space opens and shuts what the component shows with, heard expanded while that is open and pointing at it. Under a menu it also opens on the downward arrow and draws the caret after what it holds; under a collapsible it draws the [`disclosure_chevron`](crate::disclosure_chevron) after itself and its label is muted, a summary the steps it opens into stand under; its `open_mark` replaces either mark, or leaves it out. What its `leading` and `trailing` hold is no part of the trigger.
pub struct Props {
    /// What the item says, on one line: the name a reader hears it by, drawn unless it has an `icon`.
    #[props(into)]
    pub label: Reactive<String>,
    /// Words after the label, quiet, never cut: a count, a duration, a diff stat. A reader hears them as the item's description. `None` (the default) draws none.
    #[props(into, default)]
    pub detail: Reactive<Option<String>>,
    /// Drawn in place of the label, which a tooltip then shows and which stays its name: an icon, `set:name` (`icon:"lucide:check"`), or one of the catalog's marks.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// How the work it stands for stands: done (the default), running, pending or failed.
    #[props(into, default)]
    pub status: Reactive<WorkStatus>,
    /// What sits before the label, in the ink round the item, whatever its status: an `icon`, a `spinner`. Every item of an activity keeps this column once one of them has something there, so the labels line up.
    #[props(default)]
    pub leading: Children,
    /// What sits after the label and its detail, in the ink round the item: an `icon`, a `tag`.
    #[props(default)]
    pub trailing: Children,
    /// What stands in place of the mark saying it opens something, in a component's `trigger` slot, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Makes the item a link to where it goes, followed on a press or on Enter once `on_press` has run: heard as a link named by its label, and named an external link, with an arrow after what it holds, where it leaves the application.
    #[props(some, into, default)]
    pub to: Option<LinkTarget>,
    /// Makes the item a button named by its label, run on a press, Enter or Space, handed the [`Press`]: whether a `to` then opens in place or beside.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// Whether the item, where it is a control, is unavailable: it takes no press, is heard disabled, and its label is muted. An item that is words alone is no control to disable, so it reads as ever.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// How large the item is drawn: its height, padding, text and the marks after it, as [`ControlSize`] works them out. What its slots hold is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the item, its **principal surface**: a border round it, for a row that stands apart from the ones around it.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let opener = TriggerMember::find();
let held: RwSignal<Option<FocusId>> = signal(None);
opener.claim(held);
let pressable = opener.opens() || props.to.is_some() || props.on_press.is_some();
let unavailable = {
    let unavailable = opener.disabled(props.disabled.clone());
    move || pressable && unavailable()
};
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
let leaves = props.to.as_ref().is_some_and(LinkTarget::leaves);
let discloses = opener.discloses();
let open_mark = opener.mark(props.open_mark, props.size, MarkBeside::Control);
let leading = TriggerMember::slot(&props.leading);
let trailing = TriggerMember::slot(&props.trailing);
let size = props.size;
let tokens = memo(ListTokens::current);
let activity = use_membership::<ActivityContext>();
let leads = props.leading.is_handed();
if leads && let Some(activity) = &activity {
    activity.leads();
}
let led = move || leads || activity.as_ref().is_some_and(ActivityContext::led);
let running = {
    let status = props.status.clone();
    move || status.get().is_running()
};
let ran = signal(untrack(&running));
// A control is never rebuilt, which would take the keyboard from it, so the region round it stands from the start wherever the status can ever read running.
let may_run = props
    .status
    .constant_value()
    .is_none_or(|status| status.is_running());
let around_control = (pressable && may_run).then_some(Role::Status);
{
    let running = running.clone();
    effect(move || {
        if running() && !ran.peek() {
            ran.set(true);
        }
    });
}
let ink = {
    let (status, unavailable) = (props.status.clone(), unavailable.clone());
    move |around: Color| match (status.get(), discloses || unavailable()) {
        (WorkStatus::Done | WorkStatus::Running, true) => shared::muted(),
        (status, _) => status.ink(around),
    }
};
let icon = props.icon.clone();
let hint = icon.is_some().then(|| props.label.clone());
let pictured = icon.is_some();
let read_alone = move |live: bool| match (live, pictured) {
    (true, _) => Some(Role::Status),
    (false, true) => Some(Role::Drawing),
    (false, false) => None,
};
let described = {
    let detail = props.detail.clone();
    move || detail.get()
};

[style]
@face
    align: center
    gap: (shared::gap_md(size))
    grow: 1
    min_width: 0
    min_height: (shared::control_height(size))
    pad_x: ($tokens.pad_x(size))
    radius: ($tokens.radius())

[view]
row min_width:0 role:(around_control)
    if hint.is_some()
        tooltip text:hint names_trigger size:size grow:1 shrink:1 min_width:0
            view face
    else
        view face

[view "face"]
if pressable
    row @face role:button to:props.to track_focus_id:held disabled:(unavailable()) cursor:pointer
            a11y_label:(shared::link_name($props.label, leaves)) described:(described())
            on_press:press on_key:answer consumes_keys:(kept()) surface:props.style
            hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash()))
        view content
else
    match $ran as live key *live
        live
            row @face role:(read_alone(live.peek())) a11y_label:"{$props.label}" described:(described())
                    surface:props.style
                view content

[view "content"]
row align:center gap:(shared::gap_md(size)) grow:1 shrink:1 min_width:0 a11y:hidden
    row_leading kept:(led()) size:size
        children leading
    row align:center shrink:1 min_width:0 color:(ink($text.ink))
        if let Some(icon) = icon.clone()
            icon_content icon:icon size:size
        else
            text "{$props.label}" max_lines:1 ellipsis text_wrap:nowrap shrink:1 min_width:0 font_size:(size.text_scale())em
                    shimmer:(running())
    if let Some(detail) = $props.detail
        row_detail text:$detail size:size
    children trailing
    children open_mark
    if leaves
        mark name:Mark::External size:size

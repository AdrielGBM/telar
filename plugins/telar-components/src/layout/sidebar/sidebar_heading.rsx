[logic]
use crate::layout::sidebar::context::SidebarWalk;
use crate::shared;
use crate::shared::disclosure_chevron::{DisclosureChevronProps, disclosure_chevron};
use crate::shared::trigger::TriggerMember;
use telar::focus::FocusId;
use telar::{ControlSize, use_context};

/// The heading of a [`sidebar_group`](crate::sidebar_group): quiet words, which a reader hears as the group's name instead, or the button that opens and shuts it.
pub(crate) struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(default)]
    pub size: ControlSize,
}

let size = props.size;
let opener = TriggerMember::find();
let opens = opener.opens();
let held: RwSignal<Option<FocusId>> = signal(None);
opener.claim(held);
let roving = use_context::<SidebarWalk>().filter(|_| opens).map(|walk| {
    let member = walk.0.claim(held, || false, || {}, ());
    (walk.0, member)
});
let press = {
    let opener = opener.clone();
    move |_: Press| opener.press()
};

[style]
@face
    align: center
    gap: (shared::gap_sm(size))
    grow: 1
    shrink: 1
    min_width: 0
    min_height: (shared::control_height(size))
    pad_x: (shared::gap_md(size))
    radius: (shared::radius_item())

[view]
if opens
    row @face role:button a11y_label:$props.label on_press:press roving:roving track_focus_id:held
            hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash()))
        view words
        disclosure_chevron open:(opener.is_open()) size:ControlSize::Small
else
    row @face a11y:hidden
        view words

[view "words"]
text "{$props.label}" max_lines:1 ellipsis grow:1 shrink:1 min_width:0 a11y:hidden
        font_size:(size.text_scale() * shared::CAPTION_RATIO)em font_weight:$theme.font_weight_strong
        color:($theme.ink.with_alpha($theme.ink.a * shared::QUIET_ALPHA))

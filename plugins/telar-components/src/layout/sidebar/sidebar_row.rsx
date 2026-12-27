[logic]
use crate::layout::sidebar::context::SidebarWalk;
use crate::shared::trigger::TriggerMember;
use crate::shared::{
    self, IconContent, IconContentProps, Mark, MarkBeside, MarkProps, icon_content, mark,
};
use telar::focus::FocusId;
use telar::{Color, ConsumedKeys, ControlSize, Key, LinkTarget, NodeId, Role, use_context};

/// The control a [`sidebar_item`](crate::sidebar_item) is: its icon and its words, in the trigger of what it opens or alone.
pub(crate) struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    #[props(some, into, default)]
    pub to: Option<LinkTarget>,
    #[props(into)]
    pub current: Reactive<bool>,
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    #[props(into)]
    pub disabled: Reactive<bool>,
    /// Whether the sidebar is folded to icons, so the words stay off it.
    #[props(into)]
    pub icons: Reactive<bool>,
    /// How much of its end what stands over it takes.
    #[props(into)]
    pub room: Reactive<f32>,
    /// What a link answers with the arrows along the line, for one with a level under it. Nothing by default.
    #[props(some, default)]
    pub on_key: Option<Handler<fn(Key) -> bool>>,
    #[props(default)]
    pub size: ControlSize,
    /// What stands in place of the mark saying it opens something.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Kept at its box.
    pub node: RwSignal<Option<NodeId>>,
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let opener = TriggerMember::find();
let held: RwSignal<Option<FocusId>> = signal(None);
opener.claim(held);
let unavailable = opener.disabled(props.disabled.clone());
let roving = use_context::<SidebarWalk>().map(|walk| {
    let member = walk.0.claim(held, || false, || {}, ());
    (walk.0, member)
});
let own_keys = props.on_key;
let answer = {
    let opened = opener.on_key();
    (opened.is_some() || own_keys.is_some()).then(|| {
        move |key: &Key| {
            opened.as_ref().is_some_and(|answers| answers(key))
                || own_keys.is_some_and(|answers| answers.run(key.clone()))
        }
    })
};
let kept = {
    let kept = opener.consumes();
    move || kept().or(own_keys.map(|_| ConsumedKeys::ARROW_LEFT | ConsumedKeys::ARROW_RIGHT))
};
let press = {
    let (opener, on_press) = (opener.clone(), props.on_press);
    move |pressed: Press| {
        opener.press();
        if let Some(on_press) = &on_press {
            on_press.run(pressed);
        }
    }
};
let role = opener.role(Role::Button);
let leaves = {
    let to = props.to.clone();
    move || to.as_ref().is_some_and(LinkTarget::leaves)
};
// A caret is as large as the item's icon, and the chevron of the level under it smaller, as the button that opens that level is.
let open_mark = opener.mark(
    props.open_mark,
    match opener.discloses() {
        true => ControlSize::Small,
        false => size,
    },
    MarkBeside::Control,
);
let icon = props.icon.clone();
let pictured = icon.is_some();
let node = props.node;
// Read from the first letter or digit, so "(Drafts)" is "D".
let initial = {
    let label = props.label.clone();
    move || {
        let first = label.get().chars().find(|c| c.is_alphanumeric());
        first
            .into_iter()
            .flat_map(char::to_uppercase)
            .collect::<String>()
    }
};
// The icon stands where it does alone in the strip, so folding the sidebar moves none.
let beside_icon = shared::beside_lone_icon(size);

[view]
row grow:1 shrink:1 min_width:0 role:(role.clone()) to:props.to current:$props.current disabled:(unavailable())
        a11y_label:(shared::link_name($props.label, leaves())) on_press:press on_key:answer consumes_keys:(kept())
        roving:roving track_focus_id:held track_node_id:node
        align:center gap:(shared::gap_md(size)) min_height:(shared::control_height(size)) pad_x:beside_icon
        text_wrap:nowrap font_size:(size.text_scale())em radius:(shared::radius_item()) surface:props.style
        fill:(if $props.current { shared::held_wash() } else { Color::TRANSPARENT })
        hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash()))
        color:(if unavailable() { shared::muted() } else { $text.ink })
    if let Some(icon) = icon.clone()
        icon_content icon:icon size:size
    if $props.icons && !pictured
        row width:(shared::icon_size(size)) shrink:0 justify:center a11y:hidden
            text "{initial()}" font_weight:$theme.font_weight_strong
    if !$props.icons
        row grow:1 shrink:1 min_width:0 align:center gap:(shared::gap_md(size)) a11y:hidden
            text "{$props.label}" max_lines:1 ellipsis grow:1 shrink:1 min_width:0
                    font_weight:(if $props.current { Some($theme.font_weight_strong) } else { None })
            if leaves()
                mark name:Mark::External size:size
            children open_mark
            box shrink:0 width:$props.room shown:($props.room > 0.0)

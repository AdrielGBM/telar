[logic]
use crate::navigation::navigation_menu::context::Entry;
use crate::shared::trigger::TriggerMember;
use crate::shared::{self, MarkBeside};
use telar::focus::FocusId;
use telar::{ControlSize, MemberId, NodeId, Rect, RovingGroup};

/// An item of a navigation menu's bar that opens a panel, the control standing in the trigger the item builds: words and a chevron pointing down while the panel is shut and up while it shows, held in the theme's wash while it shows.
pub(crate) struct Props {
    /// What it says, and the name a reader hears it by.
    #[props(into)]
    pub label: Reactive<String>,
    /// Whether the page shown is one its panel goes to: drawn in the theme's strong weight and announced as current.
    #[props(into)]
    pub current: Reactive<bool>,
    /// How large it is drawn.
    pub size: ControlSize,
    /// The signal it writes its focus id into, which the bar walks with the arrows.
    pub held: RwSignal<Option<FocusId>>,
    /// Its place among the items the arrows walk.
    pub roving: (RovingGroup<Entry>, MemberId),
    /// The signal it writes its node into, which the pointer rests on.
    pub node: RwSignal<Option<NodeId>>,
    /// The signal it writes where it is laid out into, which the line under the item whose panel shows moves to.
    pub rect: RwSignal<Rect>,
    /// Runs as the pointer comes onto it or leaves it.
    #[props(some, default)]
    pub on_hover: Option<Handler<fn(bool)>>,
    /// Runs as the pointer moves over it.
    #[props(some, default)]
    pub on_pointer_move: Option<Handler>,
    /// What stands in place of its chevron, as [`navigation_menu_item`](crate::navigation_menu_item) says.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Amends the paint of the item.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let opener = TriggerMember::find();
assert!(
    opener.opens(),
    "a navigation menu's item that opens a panel is built as its trigger"
);
let held = props.held;
opener.claim(held);
let size = props.size;
let open = {
    let opener = opener.clone();
    memo(move || opener.is_open())
};
let open_mark = opener.mark(props.open_mark, size, MarkBeside::Control);
let unavailable = opener.disabled(Reactive::default());
let answer = opener.on_key();
let kept = opener.consumes();
let press = move || opener.press();
let roving = Some(props.roving.clone());
let moved = props
    .on_pointer_move
    .map(|moved| move |_x: f32, _y: f32| moved.run());
let (node, rect) = (props.node, props.rect);

[view]
row role:button a11y_label:$props.label current:$props.current disabled:(unavailable()) on_press:(move |_| press())
        roving:roving track_focus_id:held track_node_id:node track_rect:rect
        on_hover:props.on_hover on_pointer_move:(moved.map(Handler::<fn(f32, f32)>::from))
        on_key:answer consumes_keys:(kept())
        align:center gap:(shared::gap_sm(size)) min_height:(shared::control_height(size)) pad_x:(shared::control_pad_x(size))
        text_wrap:nowrap font_size:(size.text_scale())em radius:(shared::radius_control())
        fill:(if $open { shared::held_wash() } else { Color::TRANSPARENT })
        hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash()))
        color:(if unavailable() { shared::muted() } else { $text.ink }) surface:props.style
    text "{$props.label}" font_weight:(if $props.current { Some($theme.font_weight_strong) } else { None })
    children open_mark

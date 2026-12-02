[logic]
use std::rc::Rc;

use crate::navigation::tabs::tabs::{Pass, TabsContext, panel_gap};
use crate::shared::{self, Picture, PictureProps, picture};
use crate::{TabsTokens, TabsVariant, TooltipProps, tooltip};
use telar::focus::{self, FocusId};
use telar::{Axis, ControlSize, KeySequence, NodeId, use_membership};

/// Which of its paints a tab is showing.
#[derive(Clone, Copy)]
enum State {
    Rest,
    Hovered,
    Pressed,
}

/// What a tab is filled with in `state`: a raised surface while it is the chosen tab of a segmented bar, and otherwise nothing until the pointer rests on it or presses it.
fn tab_fill(variant: TabsVariant, chosen: bool, state: State) -> Color {
    match (variant, chosen, state) {
        (TabsVariant::Segmented, true, _) => shared::surface(),
        (_, _, State::Rest) => Color::TRANSPARENT,
        (_, _, State::Hovered) => shared::hover_wash(),
        (_, _, State::Pressed) => shared::pressed_wash(),
    }
}

/// The frame a tab is drawn with: a hairline round the chosen tab of a segmented bar, and a line of the accent on the edge a line bar's rule runs along under the chosen tab of a line bar.
fn tab_frame(variant: TabsVariant, chosen: bool) -> Color {
    match (variant, chosen) {
        (_, false) => Color::TRANSPARENT,
        (TabsVariant::Segmented, true) => shared::border(),
        (TabsVariant::Line, true) => shared::accent(),
    }
}

/// How wide the frame of `tab_frame` is on each edge, as `[top, bottom, start, end]`.
fn frame_widths(variant: TabsVariant, orientation: Axis, tokens: &TabsTokens) -> [f32; 4] {
    match (variant, orientation) {
        (TabsVariant::Segmented, _) => [shared::border_width(); 4],
        (TabsVariant::Line, Axis::Horizontal) => [0.0, tokens.line_width(), 0.0, 0.0],
        (TabsVariant::Line, Axis::Vertical) => [0.0, 0.0, 0.0, tokens.line_width()],
    }
}

/// One tab of a [`tabs`](crate::tabs): a control in the bar named by its `label`, standing for `value`, and the panel it shows after the bar while it is chosen, its `children`. A tab with no children only chooses its value.
///
/// It draws what is `leading` it, its label or the `icon` in place of it, and what is `trailing` it, in the quiet ink of the text around the bar while it is not chosen and in that ink itself while it is. A segmented bar raises the chosen tab on the surface, framed by a hairline, and a line bar marks it with a line of the accent on the edge its rule runs along. A tab of a vertical bar is as wide as the bar, what it draws standing at its start.
///
/// Built outside a [`tabs`](crate::tabs) of its value's type, it is a tab of no bar, which nothing chooses and which shows no panel.
pub struct Props<T: Clone + PartialEq + 'static> {
    /// The value the tab stands for, which the bar holds while it is chosen.
    pub value: T,
    /// What the tab is called: the words drawn on it, or with an `icon` the words its tooltip shows, and always its name to assistive technology and the name of its panel.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn in place of the label, in a square tab: an icon, `set:name` (`icon:"lucide:layers"`), or one of the catalog's marks (`icon:Mark::Close`), as a [`button`](crate::button)'s icon is. A tooltip then shows the label, which stays its name.
    #[props(some, into, default)]
    pub icon: Option<Picture>,
    /// What stands before the label, in the tab's ink: an [`icon`](crate::icon). Nothing by default.
    #[props(default)]
    pub leading: Children,
    /// What stands after the label, in the tab's ink: a count of what the panel holds. Not part of the name a reader hears.
    #[props(default)]
    pub trailing: Children,
    /// The key binding that chooses the tab from anywhere, written portably as [`KeySequence`] reads it (`"Alt+1"`), shown in a tooltip over the tab as the platform writes it and announced with it.
    #[props(some, into, default)]
    pub shortcut: Option<KeySequence>,
    /// Whether it cannot be chosen now: it takes no press, the arrows pass over it, it is announced as disabled, and it draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of the tab's box, its **principal surface**, chosen or not, at rest, hovered and pressed. See [`telar::SurfaceStyle`] for when a theme token or [`TabsTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The tab's panel, shown after the bar while the tab is chosen: built the first time it is, and kept from then on.
    #[props(default)]
    pub children: Children,
}

let group = use_membership::<TabsContext<T>>();
let size = group
    .as_ref()
    .map_or(ControlSize::default(), |group| group.group.size);
let variant = group
    .as_ref()
    .map_or(TabsVariant::default(), |group| group.group.variant);
let orientation = group
    .as_ref()
    .map_or(Axis::Horizontal, |group| group.group.orientation);
let in_bar = group.as_ref().is_none_or(|group| group.pass == Pass::Bar);
let held = signal(None::<FocusId>);
let roving = group
    .as_ref()
    .filter(|_| in_bar)
    .map(|group| group.join(held, props.value.clone(), props.disabled.clone()));
let chosen: Rc<dyn Fn() -> bool> = match &group {
    Some(group) => {
        let (group, value) = (group.clone(), props.value.clone());
        Rc::new(move || group.chosen(&value))
    }
    None => Rc::new(|| false),
};
let press = {
    let (group, value) = (group.clone(), props.value.clone());
    move || {
        if let Some(group) = &group {
            group.choose(value.clone());
        }
    }
};
let panel = signal(None::<FocusId>);
let panel_node = signal(None::<NodeId>);
if let Some(group) = group.as_ref().filter(|_| !in_bar) {
    group.shows(props.value.clone(), panel);
}
let controlled = {
    let (group, value, chosen) = (group.clone(), props.value.clone(), Rc::clone(&chosen));
    move || match chosen() {
        true => group.as_ref().and_then(|group| group.panel_of(&value)),
        false => None,
    }
};
let reach = move || {
    if let Some(node) = panel_node.peek() {
        focus::focus_first_in(node);
    }
};
let is_chosen = Rc::clone(&chosen);
let is_chosen = move || is_chosen();
let disabled = props.disabled.clone();
let unavailable = move || disabled.get();
let icon = props.icon.clone();
let square = icon.is_some();
let hint = square.then(|| props.label.clone());
let chord = props
    .shortcut
    .as_ref()
    .and_then(KeySequence::chord)
    .cloned();
let tokens = memo(TabsTokens::current);
let face = memo(move || shared::face(size, square, tokens.get().pad_x(size)));
let edges = memo(move || frame_widths(variant, orientation, &tokens.get()));
let gap = panel_gap(orientation, size);
let (pad_top, pad_start) = match orientation {
    Axis::Horizontal => (gap, 0.0),
    Axis::Vertical => (0.0, gap),
};

[view]
if in_bar
    tooltip text:hint shortcut:props.shortcut names_trigger size:size
        row role:tab toggled:(is_chosen()) disabled:(unavailable()) a11y_label:$props.label on_press:press
                roving:(roving.clone()) focus_id:held keyboard_shortcut:(chord.clone()) controls:(controlled())
                align:center gap:(shared::gap_sm(size)) min_height:(shared::control_height(size))
                pad_x:($face.pad_x) pad_y:($face.pad_y) min_width:($face.min_width)
                text_wrap:nowrap font_size:($face.font_scale)em
                radius:(if variant == TabsVariant::Line { 0.0 } else { $tokens.radius() }) fill:(tab_fill(variant, is_chosen(), State::Rest))
                stroke:(tab_frame(variant, is_chosen()))
                stroke_top:($edges[0]) stroke_bottom:($edges[1]) stroke_start:($edges[2]) stroke_end:($edges[3])
                hover_style(fill:(tab_fill(variant, is_chosen(), State::Hovered)))
                active_style(fill:(tab_fill(variant, is_chosen(), State::Pressed)))
                color:(if unavailable() { shared::muted() } else if is_chosen() { $text.ink } else { $text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA) })
                surface:props.style
            children props.leading
            if let Some(icon) = icon.clone()
                picture icon:icon size:size
            else
                text "{$props.label}"
            children props.trailing
else if props.children.is_handed()
    lazy when:(is_chosen()) grow:1 min_width:0 min_height:0
        col role:tabpanel a11y_label:$props.label reached_by:reach focus_id:panel node_id:panel_node
                grow:1 min_width:0 min_height:0 pad_top:pad_top pad_start:pad_start
            children props.children

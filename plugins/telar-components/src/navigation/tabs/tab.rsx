[logic]
use crate::navigation::tabs::tabs::{Panel, TabsContext};
use crate::overlays::tooltip::tooltip::side_beside_items;
use crate::shared::{self, IconContent, IconContentProps, icon_content};
use crate::{TabsAppearance, TabsTokens, TooltipProps, tooltip};
use telar::focus::FocusId;
use telar::{AnyCommand, Axis, ControlSize, use_membership};

/// Which of its paints a tab is showing.
#[derive(Clone, Copy)]
enum State {
    Rest,
    Hovered,
    Pressed,
}

/// What a tab is filled with in `state`: a raised surface while it is the chosen tab of a segmented bar, and otherwise nothing until the pointer rests on it or presses it.
fn tab_fill(appearance: TabsAppearance, chosen: bool, state: State) -> Color {
    match (appearance, chosen, state) {
        (TabsAppearance::Segmented, true, _) => shared::surface(),
        (_, _, State::Rest) => Color::TRANSPARENT,
        (_, _, State::Hovered) => shared::hover_wash(),
        (_, _, State::Pressed) => shared::pressed_wash(),
    }
}

/// The frame a tab is drawn with: a hairline round the chosen tab of a segmented bar, and a line of the accent on the edge a line bar's rule runs along under the chosen tab of a line bar.
fn tab_frame(appearance: TabsAppearance, chosen: bool) -> Color {
    match (appearance, chosen) {
        (_, false) => Color::TRANSPARENT,
        (TabsAppearance::Segmented, true) => shared::border(),
        (TabsAppearance::Line, true) => shared::accent(),
    }
}

/// How wide the frame of `tab_frame` is on each edge, as `[top, bottom, start, end]`.
fn frame_widths(
    appearance: TabsAppearance,
    orientation: Axis,
    tokens: &TabsTokens,
) -> [f32; 4] {
    match (appearance, orientation) {
        (TabsAppearance::Segmented, _) => [shared::border_width(); 4],
        (TabsAppearance::Line, Axis::Horizontal) => [0.0, tokens.line_width(), 0.0, 0.0],
        (TabsAppearance::Line, Axis::Vertical) => [0.0, 0.0, 0.0, tokens.line_width()],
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
    /// What the tab is called: the words drawn on it, or with an `icon` the words its tooltip shows, and always its name to assistive technology and the name of its panel. A tab with a `command` that writes none is called what the command is.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn in place of the label, in a square tab: an icon, `set:name` (`icon:"lucide:layers"`), or one of the catalog's marks (`icon:Mark::Close`), as a [`button`](crate::button)'s icon is. A tooltip then shows the label, which stays its name.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// What stands before the label, in the tab's ink: an `icon`. Nothing by default.
    #[props(default)]
    pub leading: Children,
    /// What stands after the label, in the tab's ink: a count of what the panel holds. Not part of the name a reader hears.
    #[props(default)]
    pub trailing: Children,
    /// The command that chooses the tab from anywhere, which some box binds with `commands:`: it gives the tab its label where none is written, shows the keys that run it in a tooltip over the tab as the platform writes them and announces them, and disables the tab while it cannot run or nothing the tab reaches binds it. A press on the tab chooses it, as on any other, and leaves the command alone.
    #[props(some, into, default, fills(label))]
    pub command: Option<AnyCommand>,
    /// Whether it cannot be chosen now: it takes no press, the arrows pass over it, it is announced as disabled, and it draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of the tab's box, its **principal surface**, chosen or not, at rest, hovered and pressed. See [`telar::amend_surface`] for when a theme token or [`TabsTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The tab's panel, shown after the bar while the tab is chosen: built the first time it is, and kept from then on.
    #[props(default)]
    pub children: Children,
}

let group = use_membership::<TabsContext<T>>();
let size = group
    .as_ref()
    .map_or(ControlSize::default(), |group| group.size);
let appearance = group
    .as_ref()
    .map_or(TabsAppearance::default(), |group| group.appearance);
let orientation = group
    .as_ref()
    .map_or(Axis::Horizontal, |group| group.orientation);
let held = signal(None::<FocusId>);
let command = props.command.clone();
let disabled = {
    let (own, stuck) = (props.disabled, shared::cannot_run(command.as_ref(), held));
    Reactive::of(move || own.get() || stuck.get())
};
let roving = group
    .as_ref()
    .map(|group| group.join(held, props.value.clone(), disabled));
let member = roving.as_ref().map(|(_, member)| *member);
if let Some((group, tab)) = group.as_ref().zip(member)
    && props.children.is_handed()
{
    group.offer(Panel {
        tab,
        value: props.value.clone(),
        label: props.label,
        content: props.children,
    });
}
let value = props.value.clone();
let chosen = memo(move || group.is_some_and(|group| group.chosen(&value)));
let press = {
    let value = props.value.clone();
    move || {
        if let Some(group) = group {
            group.choose(value.clone());
        }
    }
};
let is_chosen = move || chosen.get();
let controlled = move || match is_chosen() {
    true => group
        .zip(member)
        .and_then(|(group, tab)| group.panel_of(tab)),
    false => None,
};
let unavailable = move || disabled.get();
let icon = props.icon.clone();
let square = icon.is_some();
let hint = square.then(|| props.label);
let keys = command.as_ref().and_then(AnyCommand::shown_keys);
let tokens = memo(TabsTokens::current);
let face = memo(move || shared::face(size, square, tokens.get().pad_x(size)));
let edges = memo(move || frame_widths(appearance, orientation, &tokens.get()));

[view]
tooltip text:hint shortcut:keys names_trigger size:size side:(side_beside_items(orientation))
    row role:tab toggled:(is_chosen()) disabled:(unavailable()) a11y_label:$props.label on_press:(move |_| press())
            roving:roving track_focus_id:held command:(command.clone()) controls:(controlled())
            align:center gap:(shared::gap_sm(size)) min_height:(shared::control_height(size))
            pad_x:($face.pad_x) pad_y:($face.pad_y) min_width:($face.min_width)
            text_wrap:nowrap font_size:($face.font_scale)em
            radius:(if appearance == TabsAppearance::Line { 0.0 } else { $tokens.radius() }) fill:(tab_fill(appearance, is_chosen(), State::Rest))
            stroke:(tab_frame(appearance, is_chosen()))
            stroke_width_top:($edges[0]) stroke_width_bottom:($edges[1]) stroke_width_start:($edges[2]) stroke_width_end:($edges[3])
            hover_style(fill:(tab_fill(appearance, is_chosen(), State::Hovered)))
            active_style(fill:(tab_fill(appearance, is_chosen(), State::Pressed)))
            color:(if unavailable() { shared::muted() } else if is_chosen() { $text.ink } else { $text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA) })
            surface:props.style
        children props.leading
        if let Some(icon) = icon.clone()
            icon_content icon:icon size:size
        else
            text "{$props.label}"
        children props.trailing

[logic]
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crate::layout::control_part::control_part::PartMember;
use crate::shared;
use crate::shared::hover::{HoverGroup, HoverIntent, HoverNeighbors, HoverTokens};
use telar::{
    Align, Anchored, Axis, CloseRequest, Color, ControlSize, DismissRegistration, KeySequence,
    NodeId, Side, focus, on_cleanup, use_theme_tokens,
};

/// Leading for a bubble's lines, which wrap at its maximum width: at the default the lines of a long hint sit almost on top of each other.
pub(crate) const LEADING: f32 = 1.375;
/// How many ems wide a bubble may get before its text wraps, when its tokens say nothing. A hint is read at a glance, and a sentence stretched across the window is not: about a dozen words is as much as a hint should ever say.
const MAX_WIDTH_EMS: f32 = 17.0;

/// A bubble's share of the text around whatever it is describing. The name line takes it whole and the sentence steps down from there, because a bubble that says several things has to rank them.
pub(crate) const BUBBLE_RATIO: f32 = 0.85;
const DESCRIPTION_RATIO: f32 = BUBBLE_RATIO * 0.92;

/// A tooltip's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when the bubble is laid out or painted. Its colors are the theme's `inverse_surface` and `inverse_ink`, which every transient label shares.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TooltipTokens {
    /// Corner of the bubble. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the bubble's sides and its text at the regular size, scaled with the tooltip's own. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad_x: Option<f32>,
    /// Space above and below the text, likewise. `None` is [`metrics::gap_sm`](crate::metrics::gap_sm).
    #[token(or = shared::gap_sm, scaled)]
    pub pad_y: Option<f32>,
    /// Space between the bubble and its trigger, likewise. `None` is [`metrics::popup_offset`](crate::metrics::popup_offset).
    #[token(or = shared::popup_offset, scaled)]
    pub offset: Option<f32>,
    /// How wide the bubble may get before its text wraps, likewise. `None` is 17 ems of the document's text.
    pub max_width: Option<f32>,
}

impl TooltipTokens {
    /// How wide the bubble of a tooltip of `size` may get before its text wraps.
    pub fn max_width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.max_width, MAX_WIDTH_EMS)
    }
}

/// A hint: wraps its `children` (the trigger) and shows a small bubble beside it once the pointer has rested on the trigger for its [`open_delay`](Self::open_delay), at once while the keyboard is on a control inside the trigger or the cursor of the grid whose row the trigger stands in, or of the toolbar it stands in, rests on one ([`PartMember::shows_cursor_within`](crate::PartMember::shows_cursor_within)), and at once as well when the pointer comes from another hint on the same surface that shows or has just gone, as [`HoverTokens`](crate::HoverTokens) times it. It stays while the pointer is over the trigger or the bubble, or crosses from the trigger toward the bubble, and goes while a control inside the trigger has the menu, dialog or list it opens open. A press on the trigger hides it, or keeps the one about to show from showing, until the pointer has left. Escape hides it without moving focus, Enter goes past it to the dialog it is raised over, and the keyboard moving to another control, or the cursor of the control holding it to another item, hides one the pointer raised, so the hint of the control just reached is not drawn over by it; either way it comes back once the pointer and the keyboard have left and return. What it says is the description a reader hears on the controls inside the trigger.
///
/// The bubble is drawn in the theme's inverse surface under its inverse ink, over every layer, and leaves the page behind it usable and its focus where it was.
///
/// A hint with nothing to say, no `text`, `shortcut` or `description`, is its trigger alone: no bubble, no pointer tracking, nothing a reader hears. So a control that has a hint only sometimes is written once, inside a tooltip.
///
/// Where a call places the tooltip (`width:`, `grow:`, `self:stretch`) is where its trigger is laid out: the trigger fills the box the call gives it, as it would placed without a hint.
#[props(former(color = "amend its paint with `style:`"))]
pub struct Props {
    /// The bubble's first line, naming what the trigger does, wrapping at the bubble's maximum width. `None` (the default) names nothing, for a hint that is only a shortcut or a sentence.
    #[props(some, into, default)]
    pub text: Option<Reactive<String>>,
    /// Whether `text` is already what a reader calls the trigger, as on a control that is only a picture named by the same words, so only [`description`](Self::description) is said as the trigger's description. Off by default: the trigger is described by `text`, then by `description`.
    #[props(default = false)]
    pub names_trigger: bool,
    /// The binding that does the same thing, written portably as [`KeySequence`] reads it (`"Mod+S"`, `"Mod+K S"`), drawn on keycaps as the platform names its keys at the far end of the first line.
    ///
    /// A hint that names its own shortcut is how a keyboard gets learned: the pointer finds the control, and the bubble says which key would have got there first. Separate from `text` because it is placed, not worded: folded into the sentence it wraps with it and stops lining up down a toolbar.
    #[props(some, into, default)]
    pub shortcut: Option<KeySequence>,
    /// A sentence under the name, saying what the control does rather than what it is called. `None` (the default) is the right shape for a control whose name already says everything.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Which side of the trigger the bubble takes, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads. It still flips when that side has no room.
    pub side: Side = Side::Below,
    /// Which part of that side's edge the bubble lines up with: the trigger's middle, by default, its start or its end, following the way the surface reads.
    pub align: Align = Align::Center,
    /// How long the pointer rests on the trigger before the bubble shows, for a hint that should come sooner or later than every other. `None` (the default) is the theme's [`HoverTokens::open_delay`](crate::HoverTokens::open_delay); the keyboard, and the pointer coming from a neighboring hint, show it at once either way.
    #[props(some, default)]
    pub open_delay: Option<Duration>,
    /// Whether the hint holds back now: its trigger stands alone, with no bubble and nothing more for a reader, as a hint repeating words the trigger shows does while it shows them. Off by default.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// How large the bubble is drawn: its padding, its text, its keycaps, the width it wraps at and its distance from the trigger, as [`ControlSize`] works them out. The trigger is the caller's, sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the bubble, this component's **principal surface**, the thing a caller means when they point at a tooltip. See [`telar::amend_surface`] for when a theme token or [`TooltipTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The trigger the bubble describes.
    #[props(default)]
    pub children: Children,
}

/// The side the hint of an item takes in a set of items running along `axis`: below one in a row, beside one in a column at the end the surface reads toward, so it never covers the items next to it.
pub(crate) fn side_beside_items(axis: Axis) -> Side {
    match axis {
        Axis::Horizontal => Side::Below,
        Axis::Vertical => Side::End,
    }
}

/// What a reader hears after the trigger's name: `text` unless it already is that name, then `description`, a line each. `None` when that leaves nothing to say.
fn described_as(
    text: Option<Reactive<String>>,
    description: Reactive<Option<String>>,
    names_trigger: bool,
    disabled: Reactive<bool>,
) -> impl Fn() -> Option<String> {
    move || {
        if disabled.get() {
            return None;
        }
        let lines: Vec<String> = text
            .as_ref()
            .filter(|_| !names_trigger)
            .map(Reactive::get)
            .into_iter()
            .chain(description.get())
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

/// The ink of the description: the theme's inverse ink at `strength` over the bubble, taken back toward full strength only as far as it has to go to read on the bubble at 4.5:1.
fn quiet_ink(strength: f32) -> Color {
    let theme = use_theme_tokens();
    let fill = theme.inverse_surface();
    shared::readable_on(theme.inverse_ink().with_alpha(strength).over(fill), fill)
}

let size = props.size;
let (side, align) = (props.side, props.align);
let named = props.text.is_some() || props.shortcut.is_some();
let speaks = named || shared::may_say(&props.description);
let says_now = {
    let (description, disabled) = (props.description.clone(), props.disabled.clone());
    move || !disabled.get() && (named || description.get().is_some())
};
let tokens = memo(TooltipTokens::current);
let trigger: RwSignal<Option<NodeId>> = signal(None);
let bubble: RwSignal<Option<NodeId>> = signal(None);
let own_wait = props.open_delay;
let pointer = HoverIntent::new(
    HoverGroup::on_surface(HoverNeighbors::Hints),
    move |tokens: &HoverTokens| own_wait.unwrap_or_else(|| tokens.open_delay()),
    move || trigger.peek(),
    move || bubble.peek(),
);

let said = Rc::new(described_as(
    props.text.clone(),
    props.description.clone(),
    props.names_trigger,
    props.disabled.clone(),
));
effect(move || {
    let Some(node) = trigger.get().filter(|_| speaks) else {
        return;
    };
    for control in focus::controls_within(node) {
        let said = said.clone();
        focus::set_description(control, focus::DescriptionPart::Wrapper, move || said());
    }
});

let part = PartMember::find();
let keyboard_on: Rc<dyn Fn() -> bool> = Rc::new(move || {
    trigger
        .get()
        .is_some_and(|node| focus::shows_focus_within(node) || part.shows_cursor_within(node))
});
// What the control opened stands where the hint would, and is what the person is looking at now.
let popup_open = move || {
    trigger.get().is_some_and(|node| {
        focus::controls_within(node).into_iter().any(|control| {
            focus::has_popup_state(control).is_some()
                && focus::expanded_state(control) == Some(true)
        })
    })
};

let dismissed = signal(false);
let near = {
    let pointer = pointer.clone();
    move || pointer.near()
};
effect({
    let (near, keyboard_on) = (near.clone(), keyboard_on.clone());
    move || {
        if !near() && !keyboard_on() && dismissed.peek() {
            dismissed.set(false);
        }
    }
});
// Follows focus, and the cursor of what holds it, only while the pointer is near: every hint on a page following them woke them all at each Tab.
let last_place = Cell::new(None);
effect({
    let keyboard_on = keyboard_on.clone();
    move || {
        if !near() {
            last_place.set(None);
            return;
        }
        let now = focus::current();
        let place = now.map(|control| (control, focus::active_descendant_state(control)));
        let Some(before) = last_place.replace(Some(place)) else {
            return;
        };
        if place != before && now.is_some_and(focus::is_focus_visible) && !keyboard_on() {
            dismissed.set(true);
        }
    }
});

let showing = pointer.shown_when(move |rested| {
    speaks && says_now() && !dismissed.get() && !popup_open() && (rested || keyboard_on())
});
let dismissal: Rc<Cell<Option<DismissRegistration>>> = Rc::default();
effect({
    let dismissal = dismissal.clone();
    move || match (showing.get(), trigger.peek()) {
        (true, Some(node)) => {
            dismissal.set(Some(DismissRegistration::hint_within(
                node,
                move |_: CloseRequest| dismissed.set(true),
            )));
        }
        _ => {
            if dismissal.take().is_some() {
                bubble.set(None);
            }
        }
    }
});
on_cleanup(move || drop(dismissal.take()));
let (to_trigger, moved, pressed, to_bubble) =
    (pointer.clone(), pointer.clone(), pointer.clone(), pointer);

[view]
if !speaks
    children props.children
else
    col align:stretch
        // A grid of one cell the trigger stretches across, so the size a call places the tooltip at reaches the trigger on both axes, where a flex box would hand it on along one only.
        grid cols:1 grow:1 track_node_id:trigger on_hover:(move |over| to_trigger.over_trigger(over)) on_pointer_move:(move |_x, _y| moved.moved()) on_press_within:(move || pressed.pressed())
            children props.children
        if $showing
            overlay click_through
                col anchored:(Anchored::new(trigger, side).align(align).gap($tokens.offset(size)))
                        track_node_id:bubble on_hover:(move |over| to_bubble.over_panel(over))
                        max_width:($tokens.max_width(size)) pad_x:($tokens.pad_x(size)) pad_y:($tokens.pad_y(size)) text_wrap:wrap
                        fill:$theme.inverse_surface radius:($tokens.radius()) surface:(props.style.clone())
                        color:$theme.inverse_ink presence:(shared::motion::emerging())
                    row align:center justify:between gap:(shared::gap_lg(size)) align_self:stretch
                        if let Some(name) = props.text.clone()
                            text "{$name}" line_height:LEADING font_size:(size.text_scale() * BUBBLE_RATIO)em
                        if let Some(shortcut) = props.shortcut.clone()
                            kbd shortcut:shortcut size:size
                    if let Some(description) = $props.description
                        text "{$description}" font_size:(size.text_scale() * DESCRIPTION_RATIO)em
                                line_height:LEADING color:(quiet_ink(0.72))

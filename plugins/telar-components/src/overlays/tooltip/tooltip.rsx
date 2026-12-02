[logic]
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::shared;
use telar::{
    AnchorAlign, Anchored, Color, ControlSize, DismissRegistration, KeySequence, NodeId, Side,
    Timer, focus, kept, on_cleanup, pointer_position, run_after, use_theme_tokens, visible_rect,
};

/// How long the pointer rests on a trigger before its hint shows: long enough that a pointer passing over a row of controls on its way elsewhere raises none of them.
pub(crate) const OPEN_DELAY: Duration = Duration::from_millis(500);
/// How long after a hint goes another on the same surface shows the moment the pointer reaches it: the pointer moving along a toolbar reads each control in turn without waiting at each.
pub(crate) const PASS_ON: Duration = Duration::from_millis(300);
/// How long the bubble stays while the pointer stands in the gap between it and the trigger: long enough to cross it without the bubble closing under the pointer, short enough that a pointer that stops there does not hold it open.
pub(crate) const LINGER: Duration = Duration::from_millis(150);

/// Leading for the description line, the only one that wraps.
pub(crate) const DESCRIPTION_LEADING: f32 = 1.375;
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

/// A hint: wraps its `children` (the trigger) and shows a small bubble beside it once the pointer has rested on the trigger for [`OPEN_DELAY`], at once while the keyboard is on a control inside the trigger, and at once as well when the pointer comes from another hint on the same surface that went less than [`PASS_ON`] ago. It stays while the pointer is over the trigger or the bubble, and goes while a control inside the trigger has the menu, dialog or list it opens open. Escape hides it without moving focus, Enter goes past it to the dialog it is raised over, and the keyboard moving to another control hides one the pointer raised, so the hint of the control just reached is not drawn over by it; either way it comes back once the pointer and the keyboard have left and return. What it says is the description a reader hears on the controls inside the trigger.
///
/// The bubble is drawn in the theme's inverse surface under its inverse ink, over every layer, and leaves the page behind it usable and its focus where it was.
///
/// A hint with nothing to say, no `text`, `shortcut` or `description`, is its trigger alone: no bubble, no pointer tracking, nothing a reader hears. So a control that has a hint only sometimes is written once, inside a tooltip.
///
/// Where a call places the tooltip (`width:`, `grow:`, `self:stretch`) is where its trigger is laid out: the trigger fills the box the call gives it, as it would placed without a hint.
pub struct Props {
    /// The bubble's first line, naming what the trigger does. `None` (the default) names nothing, for a hint that is only a shortcut or a sentence.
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
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// Which side of the trigger the bubble takes, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads. It still flips when that side has no room.
    pub side: Side = Side::Below,
    /// Which part of that side's edge the bubble lines up with: the trigger's middle, by default, its start or its end, following the way the surface reads.
    pub align: AnchorAlign = AnchorAlign::Center,
    /// How large the bubble is drawn: its padding, its text, its keycaps, the width it wraps at and its distance from the trigger, as [`ControlSize`] works them out. The trigger is the caller's, sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the bubble, this component's **principal surface**, the thing a caller means when they point at a tooltip. See [`telar::SurfaceStyle`] for when a theme token or [`TooltipTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The trigger the bubble describes.
    #[props(default)]
    pub children: Children,
}

/// What a reader hears after the trigger's name: `text` unless it already is that name, then `description`, a line each. `None` when that leaves nothing to say.
fn described_as(
    text: Option<Reactive<String>>,
    description: Option<Reactive<String>>,
    names_trigger: bool,
) -> impl Fn() -> Option<String> {
    move || {
        let lines: Vec<String> = text
            .as_ref()
            .filter(|_| !names_trigger)
            .into_iter()
            .chain(description.as_ref())
            .map(Reactive::get)
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

/// Whether the pointer is near the hint: over the trigger or the bubble, or crossing the space between the two for less than [`LINGER`], unless another hint on the surface has shown since it arrived.
struct Pointer {
    trigger: RwSignal<Option<NodeId>>,
    bubble: RwSignal<Option<NodeId>>,
    over_trigger: Cell<bool>,
    over_bubble: Cell<bool>,
    aside: Cell<bool>,
    near: RwSignal<bool>,
    linger: Cell<Option<Timer>>,
    gone: Cell<bool>,
}

impl Pointer {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            trigger: signal(None),
            bubble: signal(None),
            over_trigger: Cell::new(false),
            over_bubble: Cell::new(false),
            aside: Cell::new(false),
            near: signal(false),
            linger: Cell::new(None),
            gone: Cell::new(false),
        })
    }

    fn over_trigger(&self, over: bool) {
        self.over_trigger.set(over);
        self.settle();
    }

    fn over_bubble(&self, over: bool) {
        self.over_bubble.set(over);
        self.settle();
    }

    fn settle(&self) {
        if self.gone.get() {
            return;
        }
        let over = self.over_trigger.get() || self.over_bubble.get();
        if !over {
            self.aside.set(false);
        }
        if over || !self.crossing() {
            self.linger.take();
            let near = over && !self.aside.get();
            if self.near.peek() != near {
                self.near.set(near);
            }
        } else if self.near.peek() {
            let near = self.near;
            self.linger
                .set(Some(run_after(LINGER, move || near.set(false))));
        }
    }

    /// Whether the pointer stands between the trigger and the bubble, off both: where it passes on its way from one to the other. One that left the surface is still where it last moved, inside what it left, so it is not crossing.
    fn crossing(&self) -> bool {
        let rects = (
            self.trigger.peek().and_then(visible_rect),
            self.bubble.peek().and_then(visible_rect),
        );
        let (Some((x, y)), (Some(trigger), Some(bubble))) = (pointer_position(), rects) else {
            return false;
        };
        trigger.union(bubble).contains(x, y) && !trigger.contains(x, y) && !bubble.contains(x, y)
    }

    /// Puts the hint away for another one shown on the same surface, and while the pointer is still over it, as over two triggers one inside the other, keeps it away until the pointer has left.
    fn put_away(&self) {
        self.aside
            .set(self.over_trigger.get() || self.over_bubble.get());
        self.linger.take();
        if !self.gone.get() && self.near.peek() {
            self.near.set(false);
        }
    }

    fn forget(&self) {
        self.gone.set(true);
        self.linger.take();
    }
}

/// The hints a surface is showing, the latest of them, and whether one went too recently for the next to wait: kept on the surface, so every tooltip on it shares one and two windows never do.
#[derive(Default)]
struct Shown {
    count: Cell<usize>,
    latest: RefCell<Weak<Pointer>>,
    passing_on: Cell<bool>,
    cooling: Cell<Option<Timer>>,
}

impl Shown {
    fn on_surface() -> Rc<Self> {
        kept("telar_components.tooltip.shown", || Rc::new(Self::default()))
    }

    /// Whether a hint the pointer reaches now shows without waiting.
    fn warm(&self) -> bool {
        self.count.get() > 0 || self.passing_on.get()
    }

    /// One more hint shows, `pointer`'s, and the one shown before it goes: the pointer moving along a row of controls crosses the bubble it leaves behind, which would otherwise linger over the next.
    fn opened(&self, pointer: &Rc<Pointer>) {
        let before = self.latest.replace(Rc::downgrade(pointer)).upgrade();
        if let Some(before) = before.filter(|before| !Rc::ptr_eq(before, pointer)) {
            before.put_away();
        }
        self.count.set(self.count.get() + 1);
        self.cooling.take();
        self.passing_on.set(true);
    }

    fn closed(self: &Rc<Self>) {
        self.count.set(self.count.get().saturating_sub(1));
        if self.count.get() > 0 {
            return;
        }
        let shown: Weak<Self> = Rc::downgrade(self);
        self.cooling.set(Some(run_after(PASS_ON, move || {
            if let Some(shown) = shown.upgrade() {
                shown.passing_on.set(false);
            }
        })));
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
let speaks = props.text.is_some() || props.shortcut.is_some() || props.description.is_some();
let tokens = memo(TooltipTokens::current);
let pointer = Pointer::new();
let (trigger, bubble, near) = (pointer.trigger, pointer.bubble, pointer.near);

let said = Rc::new(described_as(
    props.text.clone(),
    props.description.clone(),
    props.names_trigger,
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

let keyboard_on = move || trigger.get().is_some_and(focus::shows_focus_within);
// What the control opened stands where the hint would, and is what the person is looking at now.
let popup_open = move || {
    trigger.get().is_some_and(|node| {
        focus::controls_within(node).into_iter().any(|control| {
            focus::has_popup_state(control).is_some() && focus::expanded_state(control) == Some(true)
        })
    })
};

let shown = Shown::on_surface();
let rested = signal(false);
let waiting: Rc<Cell<Option<Timer>>> = Rc::default();
effect({
    let (shown, waiting) = (shown.clone(), waiting.clone());
    move || {
        if !near.get() {
            waiting.take();
            if rested.peek() {
                rested.set(false);
            }
        } else if shown.warm() {
            rested.set(true);
        } else {
            waiting.set(Some(run_after(OPEN_DELAY, move || rested.set(true))));
        }
    }
});

let dismissed = signal(false);
effect(move || {
    if !near.get() && !keyboard_on() && dismissed.peek() {
        dismissed.set(false);
    }
});
// Follows focus only while the pointer is near: every hint on a page following it woke them all at each Tab.
let last_focus = Cell::new(None);
effect(move || {
    if !near.get() {
        last_focus.set(None);
        return;
    }
    let now = focus::current();
    let Some(before) = last_focus.replace(Some(now)) else {
        return;
    };
    if now != before && now.is_some_and(focus::is_focus_visible) && !keyboard_on() {
        dismissed.set(true);
    }
});

let showing = memo(move || {
    speaks && !dismissed.get() && !popup_open() && ((near.get() && rested.get()) || keyboard_on())
});
let dismissal: Rc<Cell<Option<DismissRegistration>>> = Rc::default();
effect({
    let (shown, dismissal, pointer) = (shown.clone(), dismissal.clone(), pointer.clone());
    move || match (showing.get(), trigger.peek()) {
        (true, Some(node)) => {
            dismissal.set(Some(DismissRegistration::hint_within(node, move || dismissed.set(true))));
            shown.opened(&pointer);
        }
        _ => {
            if dismissal.take().is_some() {
                shown.closed();
                bubble.set(None);
                pointer.over_bubble(false);
            }
        }
    }
});
on_cleanup({
    let pointer = pointer.clone();
    move || {
        pointer.forget();
        waiting.take();
        if dismissal.take().is_some() {
            shown.closed();
        }
    }
});
let (to_trigger, to_bubble) = (pointer.clone(), pointer);

[view]
if !speaks
    children props.children
else
    col align:stretch
        // A grid of one cell the trigger stretches across, so the size a call places the tooltip at reaches the trigger on both axes, where a flex box would hand it on along one only.
        grid cols:1 grow:1 node_id:trigger on_hover:(move |over| to_trigger.over_trigger(over))
            children props.children
        if $showing
            overlay click_through
                // Placing it caps it to the room beside the trigger, over any width it declares, so the bubble's own cap is a box inside.
                col anchored:(Anchored::new(trigger, side).align(align).gap($tokens.offset(size)))
                    col node_id:bubble on_hover:(move |over| to_bubble.over_bubble(over))
                            max_width:($tokens.max_width(size)) pad_x:($tokens.pad_x(size)) pad_y:($tokens.pad_y(size))
                            fill:$theme.inverse_surface radius:($tokens.radius()) surface:(props.style.clone())
                            color:$theme.inverse_ink
                        row align:center justify:between gap:(shared::gap_lg(size)) self:stretch
                            if let Some(name) = props.text.clone()
                                text "{$name}" text_wrap:nowrap font_size:(size.text_scale() * BUBBLE_RATIO)em
                            if let Some(shortcut) = props.shortcut.clone()
                                kbd chord:shortcut size:size
                        if let Some(description) = props.description.clone()
                            text "{$description}" font_size:(size.text_scale() * DESCRIPTION_RATIO)em
                                    line_height:DESCRIPTION_LEADING color:(quiet_ink(0.72))

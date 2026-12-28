[logic]
use std::rc::Rc;
use std::time::Duration;

use crate::layout::control_part::control_part::PartMember;
use crate::overlays::popover::popover_body::{PopoverBodyProps, popover_body};
use crate::shared;
use crate::shared::hover::{HoverGroup, HoverIntent, HoverNeighbors, HoverTokens};
use crate::shared::sheet::{OnPanel, Presentation, Scrim, Sheet, standing};
use telar::{
    Align, AlignItems, Anchored, Border, BorderRadius, CloseRequest, ControlSize, Movable,
    NodeId, OverlayAnchor, OverlayOpen, PressAway, Rect, Role, Side, focus,
};

/// How many ems wide a card may get before what it holds wraps, when its tokens say nothing: as wide as a short profile or the preview of a page reads at a glance.
const MAX_WIDTH_EMS: f32 = 20.0;

/// A hover card's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the card paints and lays out. Its colors are a [`popover`](crate::popover)'s: the theme's `surface` inside its `border`.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct HoverCardTokens {
    /// Corner radius of the card. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the card's edge and what it holds, at the regular size, scaled with the card's own. `None` is [`metrics::gap_lg`](crate::metrics::gap_lg).
    #[token(or = shared::gap_lg, scaled)]
    pub pad: Option<f32>,
    /// Space between the card and its trigger, likewise. `None` is [`metrics::popup_offset`](crate::metrics::popup_offset).
    #[token(or = shared::popup_offset, scaled)]
    pub offset: Option<f32>,
    /// How wide the card may get beside its trigger before what it holds wraps, likewise. `None` is 20 ems of the document's text. On a sheet it takes the sheet's width.
    pub max_width: Option<f32>,
}

impl HoverCardTokens {
    /// How wide a card of `size` may get beside its trigger.
    pub fn max_width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.max_width, MAX_WIDTH_EMS)
    }
}

/// A card of rich content about its `trigger`, a person behind a [`link`](crate::link) or an [`avatar`](crate::avatar), the page a link leads to, shown beside it once the pointer has rested on the trigger for its [`open_delay`](Self::open_delay), or the keyboard on a control inside it for as long. The trigger's own press still does what it does: the card only previews it. Use a [`tooltip`](crate::tooltip) for words alone and a [`popover`](crate::popover) for controls opened by a press.
///
/// The pointer crossing from the trigger into the card keeps it, and so does the pointer coming back within the theme's [`HoverTokens::leave_delay`] after it left both for anywhere else; with one card shown, the pointer reaching another card's trigger on the same surface shows that one at once in its place, as [`HoverTokens`] times it. A menu or another layer opened from a control in the card keeps it until it is put away. The card leaves the page usable and the keyboard where it is. While it shows, Tab from the trigger goes into it, the controls it holds coming right after the trigger's, and it stays while the keyboard is inside it. Escape puts it away while the keyboard is on the trigger or inside it, as does a press anywhere else; it comes back once the pointer and the keyboard have left and return. It scrolls what it holds where the window is too short for it.
///
/// Touch has no hover: a tap does what the trigger does, and a long press shows the card and holds it, as a press away from it then puts it away. `held_open` holds it open from outside the same way.
///
/// On a surface narrower than the theme's `breakpoint_narrow` it shows only when held, on a sheet pinned to the bottom of the window over a scrim, as a `popover` does there: a press on the scrim or a swipe down puts it away. Resting on the trigger shows nothing there, since a sheet would cover the page a person only paused over.
///
/// What it holds is extra: a reader does not hear the card as part of the trigger, which is described by nothing of it, and a reader or a keyboard that never waits on the trigger, as a finger that never holds it, never meets it. So everything it holds must be reachable another way, on the page its link leads to. A reader that does meet it hears a dialog called by its `label` that shuts nothing out, right after the trigger.
pub struct Props {
    /// Whether it is held open, as a long press holds it: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), or a signal the caller holds, written false as the card is put away. The card also shows while the pointer or the keyboard rests on the trigger, which writes nothing here. `None` (the default) keeps its own, which only a long press and the card being put away change.
    #[props(some, into, default)]
    pub held_open: Option<OverlayOpen>,
    /// What the card is called: what a reader hears the card by, usually whom or what the trigger names.
    #[props(into)]
    pub label: Reactive<String>,
    /// How long the pointer, or the keyboard, rests on the trigger before the card shows, for a card that should come sooner or later than every other. `None` (the default) is the theme's [`HoverTokens::open_delay`]; the pointer coming from a neighboring card's trigger shows it at once either way.
    #[props(some, default)]
    pub open_delay: Option<Duration>,
    /// Which side of the trigger the card takes, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads. It still flips when that side has no room.
    pub side: Side = Side::Below,
    /// Which part of that side's edge the card lines up with: the trigger's middle, by default, its start or its end, following the way the surface reads.
    pub align: Align = Align::Center,
    /// How large the card is drawn: its padding, the space between what it holds, the width it wraps at and its distance from the trigger, as [`ControlSize`] works them out. What it holds and the trigger are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the card, this component's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`HoverCardTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What the card is about: a link, an avatar, anything whose press does its own thing. None, the default, leaves showing it to whoever holds `held_open`, and `anchor` then says where.
    #[props(default)]
    pub trigger: Children,
    /// What the card is shown beside in place of the trigger: a box, by its node id, or a [`Rect`] of the surface, as a card is shown beside a chip another window draws; either held in a signal is followed. `None` (the default) shows it beside the trigger.
    #[props(some, into, default)]
    pub anchor: Option<OverlayAnchor>,
    /// What the card holds, in a column.
    #[props(default)]
    pub children: Children,
}

let held = props
    .held_open
    .map_or_else(|| signal(false), OverlayOpen::state);
let size = props.size;
let (side, align) = (props.side, props.align);
let tokens = memo(HoverCardTokens::current);
let trigger: RwSignal<Option<NodeId>> = signal(None);
let panel: RwSignal<Option<NodeId>> = signal(None);
let anchor = props
    .anchor
    .clone()
    .unwrap_or_else(|| OverlayAnchor::from(trigger));
let own_wait = props.open_delay;
let wait = move |tokens: &HoverTokens| own_wait.unwrap_or_else(|| tokens.open_delay());
let pointer = HoverIntent::new(
    HoverGroup::on_surface(HoverNeighbors::Cards),
    wait,
    move || trigger.peek(),
    move || panel.peek(),
);
pointer.lingers(HoverTokens::leave_delay);

let part = PartMember::find();
let keyboard_on = memo(move || {
    trigger
        .get()
        .is_some_and(|node| focus::shows_focus_within(node) || part.shows_cursor_within(node))
});
let keyboard_inside = memo(move || {
    let panel = panel.get();
    panel.is_some_and(focus::shows_focus_within) || focus::opened_within(panel)
});
let keyboard_rested = pointer.held_for(keyboard_on, wait);
let dismissed = signal(false);
let narrow = move || Presentation::now() == Presentation::Sheet;
let showing = pointer.shown_when(move |rested| {
    let rests = rested || keyboard_rested.get() || keyboard_inside.get();
    held.get() || (rests && !dismissed.get() && !narrow())
});
effect({
    let pointer = pointer.clone();
    move || {
        let away = !pointer.near() && !keyboard_on.get() && !keyboard_inside.get();
        if away && dismissed.get() {
            dismissed.set(false);
        }
    }
});
effect(move || {
    if !showing.get() && panel.peek().is_some() {
        panel.set(None);
    }
});
let dismiss = Handler::from(move |_: CloseRequest| {
    dismissed.set(true);
    if held.peek() {
        held.set(false);
    }
});
let long_pressed = move || {
    dismissed.set(false);
    held.set(true);
};

let card = {
    let (label, children, style, dismiss, pointer) = (
        props.label.clone(),
        props.children.clone(),
        props.style.clone(),
        dismiss.clone(),
        pointer.clone(),
    );
    Children::one(move || {
        let body_box = move || {
            LayoutStyle::column()
                .pad_y(tokens.get().pad(size))
                .shrink(1.0)
                .min_height(0.0)
        };
        let held = popover_body(
            PopoverBodyProps::props()
                .label(label.clone())
                .pad(Reactive::of(move || tokens.get().pad(size)))
                .size(size)
                .children({
                    let children = children.clone();
                    Children::new(move || children.build_with(OnPanel))
                })
                .build(),
        )?;
        let (named, pointer) = (label.clone(), pointer.clone());
        let body = Movable::new(move || {
            let body = StyledContainer::new(body_box(), |_| RectStyle::default(), vec![held])?
                .styled_by(body_box)
                .role(Role::Dialog)
                .a11y_label(move || named.get())
                .on_hover(move |over| pointer.over_panel(over));
            panel.set(Some(body.layout_node()));
            Ok(box_item(body))
        })?;
        let paint = {
            let style = style.clone();
            move |radius: BorderRadius, rect: Rect| {
                let card = RectStyle::default()
                    .with_fill(shared::surface())
                    .with_border(Border::uniform(shared::border(), shared::border_width()))
                    .with_radius(radius);
                amend_surface(card, rect, &style)
            }
        };
        let beside = {
            let (paint, anchor) = (paint.clone(), anchor.clone());
            move |outlet| {
                let (paint, anchor) = (paint.clone(), anchor.clone());
                let frame = move || {
                    LayoutStyle::column()
                        .align(AlignItems::STRETCH)
                        .max_width(tokens.get().max_width(size))
                        .bordered()
                };
                let card = StyledContainer::new(
                    frame(),
                    move |rect| paint(BorderRadius::all(tokens.get().radius()), rect),
                    vec![outlet],
                )?
                .styled_by(frame)
                .anchored(move || {
                    Anchored::new(anchor.target(), side)
                        .align(align)
                        .gap(tokens.get().offset(size))
                })?
                .input_opaque()
                .presence(shared::motion::emerging());
                Ok(box_item(card))
            }
        };
        let standing = standing(
            body,
            Presentation::now,
            beside,
            Sheet {
                size,
                dismiss: dismiss.clone(),
                press_away: PressAway::DismissesOnRelease,
                scrim: Scrim::OnSheet,
                on_arrived: None,
            },
            move |rect| paint(BorderRadius::default(), rect),
        )?;
        Ok(standing.item)
    })
};
let (to_trigger, moved) = (pointer.clone(), Rc::clone(&pointer));

[view]
col align:stretch
    // A grid of one cell the trigger stretches across, so the size a call places the card at reaches the trigger on both axes, as a tooltip's does.
    grid cols:1 grow:1 track_node_id:trigger on_hover:(move |over| to_trigger.over_trigger(over)) on_pointer_move:(move |_x, _y| moved.moved())
            on_long_press:long_pressed
        children props.trigger
    if $showing
        overlay disclosed on_dismiss:(dismiss.clone()) press_away:dismisses_on_release owned_by:trigger
            children card

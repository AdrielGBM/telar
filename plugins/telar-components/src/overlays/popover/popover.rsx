[logic]
use crate::overlays::dialog::dialog::InitialFocus;
use crate::overlays::popover::popover_body::{PopoverBodyProps, popover_body};
use crate::shared;
use crate::shared::openings::Openings;
use crate::shared::sheet::{OnPanel, Presentation, Scrim, Sheet, standing};
use crate::shared::trigger::TriggerContext;
use telar::{
    Align, AlignItems, Anchored, Border, BorderRadius, CloseRequest, ControlSize, Modality,
    Movable, NodeId, OverlayAnchor, OverlayOpen, PressAway, Role, Side,
};

/// A popover's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the panel paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct PopoverTokens {
    /// Corner radius of the panel. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the panel's edge and what it holds, at the regular size, scaled with the popover's own. `None` is [`metrics::gap_lg`](crate::metrics::gap_lg).
    #[token(or = shared::gap_lg, scaled)]
    pub pad: Option<f32>,
    /// Space between the panel and its trigger, at the regular size, scaled with the popover's own. `None` is [`metrics::popup_offset`](crate::metrics::popup_offset).
    #[token(or = shared::popup_offset, scaled)]
    pub offset: Option<f32>,
}

/// A panel of controls that opens beside its `trigger`, for what is set on the spot and does not need the whole window: a color, a filter, a short form. The trigger is the caller's, a control that joins it ([`TriggerMember`](crate::TriggerMember)), a [`button`](crate::button) or a [`tag`](crate::tag) among them, which the popover makes the control that opens and shuts it.
///
/// It takes the keyboard as it opens, where its `initial_focus` says, and keeps Tab inside it; one that leaves the page usable beside it (`modality`) lets Tab walk out into the page. Escape, a press away from it or `open` going false closes it: the keyboard goes back to where it was at once, and the panel fades out back into the trigger, out of reach meanwhile, as it faded in out of it. It opens on its `side` of the trigger, or on the other one where that side has no room, and scrolls what it holds when even that is too little.
///
/// On a surface narrower than the theme's `breakpoint_narrow` it opens instead on a sheet pinned to the bottom of the window over a scrim, as a drawer below does: it crosses in from the edge, and a press on the scrim or a swipe down puts it away; a modeless one has no scrim there. A surface resized across the breakpoint while it is open moves the panel from one to the other in place, keeping what it holds, the keyboard inside it and what a reader knows of it; the keyboard and a reader meet it the same either way.
///
/// A reader hears the panel as a dialog called by its `label`, and the control in the trigger as one that opens a dialog, expanded while it is open.
pub struct Props {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the panel itself change.
    #[props(some, into, default)]
    pub open: Option<OverlayOpen>,
    /// What the panel is called: its name to assistive technology, usually the words on its trigger.
    #[props(into)]
    pub label: Reactive<String>,
    /// What the panel is for, in a sentence: drawn quiet at its top, over what it holds, and what a reader hears the dialog described by. `None` (the default) draws and says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Run as the panel opens, however it was opened, before what it holds is built.
    #[props(some, default)]
    pub on_open: Option<Handler>,
    /// Run as a person asks it to close, before it does, with what they did ([`CloseCause`](telar::CloseCause)): it closes once this returns unless this [holds](telar::CloseRequest::hold) it, for what closing would throw away. Held, it stays as it was, the keyboard inside it and a panel a swipe had moved back where it rested, and whoever holds its `open` closes it by writing it false, which is not asked about.
    #[props(some, default)]
    pub on_closing: Option<Handler<fn(CloseRequest)>>,
    /// Run when the panel closes, however it closes: Escape, a press away or on its trigger, a swipe down its sheet, or its `open` set false.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// What the popover does to the page while it is open. [`Modality::Modal`], the default, takes every press on it, one away from the panel closing it, holds Tab inside the panel and leaves a reader nothing else to hear. [`Modality::Modeless`] leaves the page usable: a press on it reaches it and leaves the panel open, Tab walks out of the panel into the page and back, a reader still hears the page, and the sheet it stands on when the surface is narrow has no scrim. Either way it takes the keyboard as it opens, and Escape or Back closes it and gives the keyboard back; a modeless one hears them only while the keyboard is inside it or on the control that opened it.
    #[props(default = Modality::Modal)]
    pub modality: Modality,
    /// Where the keyboard lands as the popover opens: its first control, the default, or the panel itself. A control inside marked `autofocus` takes it over either.
    #[props(default)]
    pub initial_focus: InitialFocus,
    /// Which side of the trigger it opens on, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads.
    #[props(default = Side::Below)]
    pub side: Side,
    /// Which part of that side's edge it lines up with: its start, by default, its middle or its end, following the way the surface reads.
    #[props(default = Align::Start)]
    pub align: Align,
    /// How large the panel is drawn: its padding, the space between what it holds, and its distance from the trigger, as [`ControlSize`] works them out. What it holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the panel — the popover's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`PopoverTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What the popover opens beside: a control that joins it ([`TriggerMember`](crate::TriggerMember)), a [`button`](crate::button) or a [`tag`](crate::tag) among them, which the popover makes the control that opens it.
    /// None, the default, leaves it to whoever holds its `open`, and `anchor` then says where it opens.
    #[props(default)]
    pub trigger: Children,
    /// What the panel opens beside in place of the trigger: a box, by its node id, as a field opens its picker under its whole frame while only the button in it opens the picker, or a [`Rect`](telar::Rect) of the surface, as a panel opens beside a chip another window draws; either held in a signal is followed. `None` (the default) opens it beside the trigger.
    #[props(some, into, default)]
    pub anchor: Option<OverlayAnchor>,
    /// What the panel holds, in a column.
    #[props(default)]
    pub children: Children,
}

let open = props.open.map_or_else(|| signal(false), OverlayOpen::state);
let size = props.size;
let (side, align) = (props.side, props.align);
let modality = props.modality;
let panel_first = props.initial_focus == InitialFocus::Panel;
let opened_from: RwSignal<Option<NodeId>> = signal(None);
let anchor = props
    .anchor
    .clone()
    .unwrap_or_else(|| OverlayAnchor::from(opened_from));
let tokens = memo(PopoverTokens::current);
let described = {
    let description = props.description.clone();
    move || description.get()
};
let openings = Openings::new(
    move || open.get(),
    props.on_open.clone(),
    props.on_close.clone(),
);
let dismiss = openings.closer(open, props.on_closing.clone());
let opener = TriggerContext::dialog(open, dismiss.clone());
let panel = {
    let (label, description, children, style, dismiss) = (
        props.label.clone(),
        props.description.clone(),
        props.children.clone(),
        props.style.clone(),
        dismiss.clone(),
    );
    Children::one(move || {
        openings.begin();
        let body = popover_body(
            PopoverBodyProps::props()
                .label(label.clone())
                .description(description.clone())
                .pad(Reactive::of(move || tokens.get().pad(size)))
                .size(size)
                .children({
                    let children = children.clone();
                    Children::new(move || children.build_with(OnPanel))
                })
                .build(),
        )?;
        let dialog_box = move || {
            LayoutStyle::column()
                .pad_y(tokens.get().pad(size))
                .shrink(1.0)
                .min_height(0.0)
        };
        let (named, described) = (label.clone(), described.clone());
        let dialog = Movable::new(move || {
            let dialog =
                StyledContainer::new(dialog_box(), |_| RectStyle::default(), vec![body])?
                    .styled_by(dialog_box)
                    .takes_focus(Role::Dialog)
                    .described(described)
                    .autofocus(move || panel_first)
                    .a11y_label(move || named.get());
            Ok(box_item(dialog))
        })?;
        let paint = {
            let style = style.clone();
            move |radius: BorderRadius, rect: Rect| {
                let panel = RectStyle::default()
                    .with_fill(shared::surface())
                    .with_border(Border::uniform(shared::border(), shared::border_width()))
                    .with_radius(radius);
                amend_surface(panel, rect, &style)
            }
        };
        let beside = {
            let (paint, anchor) = (paint.clone(), anchor.clone());
            move |outlet| {
                let (paint, anchor) = (paint.clone(), anchor.clone());
                let frame = LayoutStyle::column().align(AlignItems::STRETCH).bordered();
                let panel = StyledContainer::new(
                    frame,
                    move |rect| paint(BorderRadius::all(tokens.get().radius()), rect),
                    vec![outlet],
                )?
                .anchored(move || {
                    Anchored::new(anchor.target(), side)
                        .align(align)
                        .gap(tokens.get().offset(size))
                })?
                .input_opaque()
                .presence(shared::motion::emerging());
                Ok(box_item(panel))
            }
        };
        standing(
            dialog,
            Presentation::now,
            beside,
            Sheet {
                size,
                dismiss: dismiss.clone(),
                press_away: PressAway::DismissesOnRelease,
                scrim: match modality {
                    Modality::Modal => Scrim::OnSheet,
                    Modality::Modeless => Scrim::Never,
                },
                on_arrived: None,
            },
            move |rect| paint(BorderRadius::default(), rect),
        )
        .map(|standing| standing.item)
    })
};

[view]
col
    col track_node_id:opened_from
        children props.trigger member_of:opener
    if $open
        overlay on_dismiss:(dismiss.clone()) modality:(modality) owned_by:opened_from
            children panel

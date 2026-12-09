[logic]
use crate::overlays::popover::popover_body::{PopoverBodyProps, popover_body};
use crate::shared;
use crate::shared::sheet::{Presentation, Sheet, sheet};
use crate::shared::trigger::TriggerContext;
use telar::{AnchorAlign, Anchored, Border, ControlSize, NodeId, OverlayControl, Role, Side};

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

/// A panel of controls that opens beside its `trigger`, for what is set on the spot and does not need the whole window: a color, a filter, a short form. The trigger is the caller's, a [`button`](crate::button), which the popover makes the control that opens and shuts it.
///
/// It takes the keyboard as it opens, on the first control it holds, and keeps Tab inside it. Escape, a press away from it or `control` going false closes it: the keyboard goes back to where it was at once, and the panel fades out back into the trigger, out of reach meanwhile, as it faded in out of it. It opens on its `side` of the trigger, or on the other one where that side has no room, and scrolls what it holds when even that is too little.
///
/// On a surface narrower than the theme's `breakpoint_narrow` it opens instead on a sheet pinned to the bottom of the window over a scrim, as a drawer below does: it crosses in from the edge, and a press on the scrim or a swipe down puts it away. Which of the two it is is decided each time it opens and holds until it closes, whatever the surface does meanwhile; the keyboard and a reader meet it the same either way.
///
/// A reader hears the panel as a dialog called by its `label`, and the button in the trigger as one that opens a dialog, expanded while it is open.
pub struct Props {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the panel itself change.
    #[props(some, into, default)]
    pub control: Option<OverlayControl>,
    /// What the panel is called: its name to assistive technology, usually the words on its trigger.
    #[props(into)]
    pub label: Reactive<String>,
    /// What the panel is for, in a sentence: drawn quiet at its top, over what it holds, and what a reader hears the dialog described by. `None` (the default) draws and says nothing.
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// Which side of the trigger it opens on, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads.
    #[props(default = Side::Below)]
    pub side: Side,
    /// Which part of that side's edge it lines up with: its start, by default, its middle or its end, following the way the surface reads.
    #[props(default = AnchorAlign::Start)]
    pub align: AnchorAlign,
    /// How large the panel is drawn: its padding, the space between what it holds, and its distance from the trigger, as [`ControlSize`] works them out. What it holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the panel — the popover's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`PopoverTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What the popover opens beside: a [`button`](crate::button), which the popover makes the control that opens it.
    pub trigger: Children,
    /// What the panel holds, in a column.
    #[props(default)]
    pub children: Children,
}

let open = props
    .control
    .map_or_else(|| signal(false), OverlayControl::state);
let size = props.size;
let (side, align) = (props.side, props.align);
let opener = TriggerContext::dialog(open);
let anchor: RwSignal<Option<NodeId>> = signal(None);
let tokens = memo(PopoverTokens::current);
let described = {
    let description = props.description.clone();
    move || description.as_ref().map(|description| description.get())
};
let on_sheet = {
    let (label, description, children, style) = (
        props.label.clone(),
        props.description.clone(),
        props.children.clone(),
        props.style.clone(),
    );
    let described = described.clone();
    Children::one(move || {
        let body = popover_body(
            PopoverBodyProps::props()
                .label(label.clone())
                .maybe_description(description.clone())
                .size(size)
                .children(children.clone())
                .build(),
        )?;
        let panel_box = move || {
            LayoutStyle::column()
                .padding_all(tokens.get().pad(size))
                .flex_shrink(1.0)
                .min_height(0.0)
        };
        let named = label.clone();
        let panel = StyledContainer::new(panel_box(), |_| RectStyle::default(), vec![body])?
            .styled_by(panel_box)
            .role(Role::Dialog)
            .described(described.clone())
            .a11y_label(move || named.get());
        let style = style.clone();
        sheet(
            Sheet {
                size,
                dismiss: Handler::from(move || open.set(false)),
            },
            box_item(panel),
            move |_| {
                let panel = RectStyle::default()
                    .with_fill(shared::surface())
                    .with_border(Border::uniform(shared::border(), shared::border_width()));
                amend_surface(panel, &style)
            },
        )
    })
};

[view]
col
    col node_id:anchor
        children props.trigger member_of:opener
    if $open
        overlay on_dismiss:(move || open.set(false)) owned_by:anchor
            match Presentation::opening()
                Presentation::Beside
                    col anchored:(Anchored::new(anchor, side).align(align).gap($tokens.offset(size)))
                            pad:($tokens.pad(size)) fill:$theme.surface stroke:$theme.border
                            stroke_width:(shared::border_width()) radius:($tokens.radius())
                            surface:(props.style.clone()) role:dialog a11y_label:$props.label described:(described())
                            presence:(shared::motion::emerging())
                        popover_body label:props.label description:props.description size:size children:props.children
                Presentation::Sheet
                    children on_sheet

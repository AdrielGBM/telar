[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::shared;
use crate::shared::{dropdown, popup};
use telar::{
    Anchoring, Border, BorderRadius, Container, ControlSize, Handler, HasPopup, LayoutError,
    LayoutScrollArea, NodeId, Overlay, OverlayControl, Rect, RectStyle, RwSignal, Side, Size,
    StyledContainer, Transform, amend_surface, box_item, children, focus, on_cleanup,
    track_layout,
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

/// The box a panel opens beside, named once the trigger is built.
type Anchor = Rc<Cell<Option<(NodeId, RwSignal<Rect>)>>>;

fn panel_paint(style: &Option<SurfaceAmendment>) -> RectStyle {
    let rest = RectStyle::default()
        .with_fill(shared::surface())
        .with_border(Border::uniform(shared::border(), shared::border_width()))
        .with_radius(BorderRadius::all(PopoverTokens::current().radius()));
    amend_surface(rest, style)
}

/// The panel's box: at the top-left of the overlay, moved beside the trigger by a transform, and never larger than the room `anchoring` leaves.
fn sheet(anchoring: &dyn Fn() -> Anchoring, size: ControlSize) -> LayoutStyle {
    telar::use_surface_size();
    let room = anchoring().room();
    LayoutStyle::column()
        .absolute()
        .inset_top(0.0)
        .inset_start(0.0)
        .max_width(room.width)
        .max_height(room.height)
        .padding_all(PopoverTokens::current().pad(size))
}

/// The panel, named `label`, holding `content` and placed beside its trigger as `anchoring` says. Placed by a transform rather than by layout, as a menu's is, so it opens on the side that has the room in the frame it is first laid out in.
fn panel(
    anchoring: Rc<dyn Fn() -> Anchoring>,
    size: ControlSize,
    label: Reactive<String>,
    content: Vec<Box<dyn LayoutItem>>,
    style: Option<SurfaceAmendment>,
) -> Result<StyledContainer, LayoutError> {
    let body_name = label.clone();
    let body = LayoutScrollArea::new(
        LayoutStyle::new().flex_shrink(1.0).min_height(0.0),
        box_item(Container::new(
            LayoutStyle::column().gap(shared::gap_md(size)),
            content,
        )?),
    )?
    .stop_label(move || body_name.get());
    let (laying, placing) = (Rc::clone(&anchoring), anchoring);
    Ok(StyledContainer::new(
        sheet(&*laying, size),
        move |_r| panel_paint(&style),
        children![body],
    )?
    .styled_by(move || sheet(&*laying, size))
    .with_transform(move |laid| {
        let spot = placing().place(Size::new(laid.width, laid.height));
        Some(Transform::translate(spot.x - laid.x, spot.y - laid.y))
    })
    .holds_stroke()
    .role(Role::Dialog)
    .a11y_label(move || label.get()))
}

/// A panel of controls that opens beside its `trigger`, for what is set on the spot and does not need the whole window: a color, a filter, a short form. The trigger is the caller's, a [`button`](crate::button) whose press opens the popover through the same `control`.
///
/// It takes the keyboard as it opens, on the first control it holds, and keeps Tab inside it. Escape, a press away from it or `control` going false closes it, and the keyboard goes back to where it was. It opens on its `side` of the trigger, or on the other one where that side has no room, and scrolls what it holds when even that is too little.
///
/// A reader hears the panel as a dialog called by its `label`, and the controls in the trigger as ones that open a dialog, expanded while it is open.
pub struct Props {
    /// What opens and closes it: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), or a signal the caller holds, which its trigger's press writes.
    #[props(into)]
    pub control: OverlayControl,
    /// What the panel is called: its name to assistive technology, usually the words on its trigger.
    #[props(into)]
    pub label: Reactive<String>,
    /// Which side of the trigger it opens on, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads.
    #[props(default = Side::Below)]
    pub side: Side,
    /// How large the panel is drawn: its padding, the space between what it holds, and its distance from the trigger, as [`ControlSize`] works them out. What it holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the panel — the popover's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`PopoverTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What the popover opens beside: a control whose press writes `control`.
    pub trigger: Children,
    /// What the panel holds, in a column.
    #[props(default)]
    pub children: Children,
}

let open = props.control.state();
let size = props.size;
let anchor: Anchor = Rc::default();
let trigger = {
    let (built, anchor) = (props.trigger.clone(), Rc::clone(&anchor));
    Children::one(move || {
        let wrapper = Container::new(LayoutStyle::new().display_grid(), built.build()?)?;
        let node = wrapper.layout_node();
        for control in focus::controls_within(node) {
            focus::set_has_popup(control, HasPopup::Dialog);
            focus::set_expanded(control, move || open.get());
        }
        let laid = track_layout(node).expect("a trigger is a laid-out node");
        anchor.set(Some((node, laid)));
        dropdown::dismissable(open, node);
        Ok(box_item(wrapper))
    })
};
let holder = {
    let (anchor, label, content, style) = (
        Rc::clone(&anchor),
        props.label.clone(),
        props.children.clone(),
        props.style.clone(),
    );
    let side = props.side;
    Children::one(move || {
        let (anchor, label, content, style) =
            (Rc::clone(&anchor), label.clone(), content.clone(), style.clone());
        let holder = dropdown::while_open(open, move || {
            let (trigger, laid) = anchor.get().expect("a popover opens once its trigger is built");
            let anchoring: Rc<dyn Fn() -> Anchoring> = Rc::new(move || {
                laid.get();
                Anchoring::new(
                    telar::anchor_rect(trigger, &laid),
                    side,
                    popup::viewport(),
                    telar::use_direction(),
                )
                .gap(PopoverTokens::current().offset(size))
            });
            let mut opened = None;
            let overlay = Overlay::new(LayoutStyle::column(), || {
                let panel = panel(anchoring, size, label.clone(), content.build()?, style.clone())?;
                opened = Some(panel.layout_node());
                let backdrop = StyledContainer::new(
                    LayoutStyle::column().flex_grow(1.0),
                    |_r| RectStyle::default(),
                    children![panel],
                )?;
                Ok(children![shared::closed_by_stroke(
                    backdrop,
                    Handler::from(move || open.set(false)),
                )])
            })?
            .owned_by(trigger);
            let handback = popup::Handback::default();
            handback.remember(overlay.content_node());
            if let Some(panel) = opened {
                focus::focus_first_in(panel);
            }
            on_cleanup(move || handback.give_back());
            Ok(box_item(overlay))
        })?;
        Ok(box_item(holder))
    })
};

[view]
col
    children trigger
    children holder

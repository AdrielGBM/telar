[logic]
use crate::overlays::dialog::dialog_card::{DialogCardProps, dialog_card};
use crate::overlays::trigger::trigger::TriggerContext;
use crate::shared;
use crate::shared::scrim::Room;
use telar::{
    Axis, BorderRadius, ControlSize, Direction, JustifyContent, NodeId, OverlayControl, PressAway,
    Side, current_direction,
};

/// A drawer's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the panel paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct DrawerTokens {
    /// Radius of the two corners away from the edge the panel is pinned to. `None` is the theme's `radius_dialog`.
    #[token(or = shared::radius_dialog)]
    pub radius: Option<f32>,
    /// Space between the panel's edge and its content, at the regular size, scaled with the drawer's own. `None` is [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = shared::gap_xl, scaled)]
    pub pad: Option<f32>,
    /// How far a panel at the start or the end reaches in from its edge when the drawer names no extent, at the regular size, scaled with the drawer's own: a panel above or below is as tall as what it holds instead. `None` is 20 ems of the document's text.
    pub extent: Option<f32>,
    /// How much of the page a drawer always leaves in view past its far edge, so the page still reads beside it and a press there closes it, at the regular size, scaled with the drawer's own. `None` is 4 ems of the document's text.
    pub peek: Option<f32>,
    /// Space between the panel and the window's edges, at the regular size, scaled with the drawer's own. `None` is none: the panel is flush with the edge it is pinned to and rounded only on the corners facing the page; any space floats it there, rounded on every corner.
    pub inset: Option<f32>,
}

impl DrawerTokens {
    /// How far the panel reaches in from its edge in a drawer of `size` whose call names no extent.
    pub fn extent(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.extent, 20.0)
    }

    /// How much of the page a drawer of `size` leaves in view past its far edge.
    pub fn peek(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.peek, 4.0)
    }

    /// How far a drawer of `size` stands from the window's edges.
    pub fn inset(&self, size: ControlSize) -> f32 {
        self.inset.map_or(0.0, |inset| inset * size.scale())
    }
}

/// `radius` on the two corners away from the edge the panel is pinned to, that edge resolved against the way the surface reads.
fn inner_corners(side: Side, radius: f32) -> BorderRadius {
    let start_is_left = current_direction() != Direction::Rtl;
    let left = match side {
        Side::Start => start_is_left,
        Side::End => !start_is_left,
        Side::Above | Side::Below => false,
    };
    let right = matches!(side, Side::Start | Side::End) && !left;
    let (top, bottom) = (side == Side::Above, side == Side::Below);
    let corner = |on_pinned_edge: bool| match on_pinned_edge {
        true => 0.0,
        false => radius,
    };
    BorderRadius {
        top_left: corner(top || left),
        top_right: corner(top || right),
        bottom_right: corner(bottom || right),
        bottom_left: corner(bottom || left),
    }
}

/// A panel pinned to an edge of the window over a scrim that dims the page, for what is worked on beside the page rather than answered before going on: a set of filters, the layers of a document, settings. It holds its `title` beside a Close, a `description` under them when it has one, then its `children`, which scroll when the panel is too short for them, and last its `footer`, which stays in view while the body scrolls. The panel spans the edge it is pinned to and is rounded only on the corners that face the page, or floats there rounded on every corner where its tokens inset it. One at the start or the end reaches its extent in; one above or below is as tall as what it holds. Either leaves some of the page in view.
///
/// It is built each time it opens and taken out as it closes, so what it holds starts over on every open; what has to last from one opening to the next is held by the caller. It appears in place, without sliding in from its edge. Close, Escape, Back or a press on the scrim closes it and runs `on_close`, while a press on the panel stays there. It takes the keyboard as it opens: onto the first control of its body, else of its footer, else onto the panel itself, which shows no ring and which Tab leaves for the first control inside it. It keeps Tab inside it, and as it closes gives the keyboard back to where it was.
///
/// It opens from the [`button`](crate::button) in its `trigger` slot, when it has one, which it makes the control that opens it and gives the keyboard back to as it closes, or from its `control` alone.
///
/// A reader hears it as a dialog named by its `title` and described by its `description`, the Close as a button named by `close_label`, and the button in its trigger as one that opens a dialog, expanded while it is open.
pub struct Props {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), each surface keeping its own, or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the drawer itself change.
    #[props(some, into, default)]
    pub control: Option<OverlayControl>,
    /// The drawer's heading, shown beside its Close, and its name to a reader.
    #[props(into, default)]
    pub title: Reactive<String>,
    /// Where the title sits in the page's outline: 1 for the page's own title, down to 6; a number outside is the nearest of the two.
    #[props(control = range(1, 6))]
    pub heading_level: u8 = 2,
    /// What the drawer is for, in a sentence: drawn quiet under its title, and what a reader hears the drawer described by. `None` (the default) draws and says nothing.
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// Which edge the panel is pinned to, [`Side::Start`] by default: the start and the end of a line follow the way the surface reads, so a drawer at the end opens on the right of a left-to-right surface and on the left of a right-to-left one.
    #[props(default = Side::Start)]
    pub side: Side,
    /// How far the panel reaches in from its edge, in logical px: its width at the start or the end, its height above or below. Never so far that less than [`DrawerTokens::peek`] of the page is left in view. `None` (the default) is [`DrawerTokens::extent`] at the start or the end, and as tall as what it holds above or below.
    #[props(some, default)]
    pub extent: Option<f32>,
    /// How large the panel is drawn: its padding, gaps, Close and, unless it names one, its extent, as [`ControlSize`] works them out. Its title is a heading, whose size is the text's, and its body is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Runs after the drawer closes on its own: from its Close, Escape, Back or a press on the scrim.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// The name of the Close, drawn as a mark and named by these words to a reader and in its tooltip. `None` (the default) uses the localized `telar_components.close` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub close_label: Option<Reactive<String>>,
    /// The panel's surface color. `None` (the default) is the theme's `surface`.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// Amends the paint of the panel — its **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`DrawerTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What opens the drawer: a [`button`](crate::button), which the drawer makes the control that opens it. Nothing by default, for a drawer its `control` opens.
    #[props(default)]
    pub trigger: Children,
    /// The drawer's body, under its title.
    #[props(default)]
    pub children: Children,
    /// The actions that settle what the drawer holds, a row of [`button`](crate::button)s set at its end, under the body and out of its scroll. Nothing by default.
    #[props(default)]
    pub footer: Children,
}

let open = props.control.map_or_else(|| signal(false), OverlayControl::state);
let opener = TriggerContext::dialog(open);
let anchor: RwSignal<Option<NodeId>> = signal(None);
let size = props.size;
let heading_level = props.heading_level;
let side = props.side;
let extent = props.extent;
let tokens = memo(DrawerTokens::current);
let dismiss = {
    let on_close = props.on_close.clone();
    Handler::from(move || {
        open.set(false);
        if let Some(on_close) = &on_close {
            on_close.run();
        }
    })
};
let room = Room::new();
let backdrop = room.backdrop();
let across = matches!(side, Side::Start | Side::End);
let flow = match across {
    true => Axis::Horizontal,
    false => Axis::Vertical,
};
let pinned = match side {
    Side::Start | Side::Above => JustifyContent::START,
    Side::End | Side::Below => JustifyContent::END,
};
let reach = move || extent.unwrap_or_else(|| tokens.get().extent(size));
let inset = move || tokens.get().inset(size);
let window = move || room.inside(inset());
let short_of_peek = move |room: f32| (room - tokens.get().peek(size)).max(0.0);
let corners = move || {
    let radius = tokens.get().radius();
    match inset() > 0.0 {
        true => BorderRadius::all(radius),
        false => inner_corners(side, radius),
    }
};

[view]
col
    if props.trigger.is_handed()
        col node_id:anchor
            children props.trigger member_of:opener
    if $open
        overlay on_dismiss:(dismiss.clone()) press_away:(PressAway::Dismisses) owned_by:anchor
            col grow:1 min_width:0 min_height:0 axis:(flow) align:stretch justify:(pinned)
                    pad:(inset()) fill:(shared::overlay()) node_id:backdrop
                dialog_card title:props.title heading_level:heading_level description:props.description size:size
                        pad:($tokens.pad(size)) corners:(corners())
                        on_close:dismiss close_label:props.close_label color:props.color style:props.style
                        children:props.children footer:props.footer
                        min_width:0 min_height:0
                        width:(across.then(|| reach().min(short_of_peek(window().width))))
                        height:((!across).then(|| extent.map(|extent| extent.min(short_of_peek(window().height)))).flatten())
                        max_height:((!across).then(|| short_of_peek(window().height)))

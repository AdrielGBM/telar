[logic]
use crate::TabsTokens;
use crate::shared::{self, Mark, mark};
use std::rc::Rc;
use telar::{Children, Color, ControlSize, NodeId, Rect, ScrollViewport};

/// What a strip's arrows move and what it keeps in view: the tabs it scrolls, in the order they are drawn.
pub(crate) trait Walked {
    /// The box of the tab chosen now, read reactively; `None` while none is drawn.
    fn chosen(&self) -> Option<NodeId>;
    /// Whether a tab stands past the chosen one for an arrow to choose, toward the end of the line or its start, read reactively.
    fn can_step(&self, toward_end: bool) -> bool;
    /// Chooses the tab past the chosen one, toward the end of the line or its start, if there is one.
    fn step(&self, toward_end: bool);
}

/// Whether a list `list` wide overflows the view `view` wide it scrolls in: by more than the pixel snapping can open between the two, since the view's edges are snapped to whole pixels and the list's width is not. Against the view the arrows leave rather than the whole strip. Showing the arrows can only narrow the view, so a list found overflowing stays so; the whole strip widens with its arrows instead wherever it shares a short row with another box that gives way, and would find the list fitting, drop them, and be too narrow again the next frame.
fn overflows(list: f32, view: f32) -> bool {
    list > view + 1.0
}

/// What it holds, the tab list, in a strip that scrolls it sideways, by the wheel as well, once it is wider than the room it is given, with the tab chosen kept in its middle, fading toward each edge past which more tabs run where asked, and an arrow at either end that chooses the tab before or after it. The arrows are no Tab stops and say nothing to a reader: the keys that walk the tabs already do what they do.
pub(crate) struct Props {
    /// How large its arrows are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the tabs fade toward each edge past which more of them run.
    #[props(default)]
    pub fade_edges: bool,
    /// The tabs its arrows choose among and the one it keeps in view.
    pub walked: Rc<dyn Walked>,
    /// The tab list.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let tokens = memo(TabsTokens::current);
let walked = props.walked;
let viewport = signal(None::<ScrollViewport>);
let list = signal(Rect::default());
let centering = Rc::clone(&walked);
// Follows where the chosen tab stands and how wide the view is, never the offset, so scrolling the strip by hand is left alone until another tab is chosen.
effect(move || {
    if let (Some(viewport), Some(tab)) = (viewport.get(), centering.chosen()) {
        viewport.reveal_at_center(tab);
    }
});
let scrolls = move || {
    viewport
        .get()
        .is_some_and(|viewport| overflows(list.get().width, viewport.rect().get().width))
};
let drawn = Rc::clone(&walked);
let ink = move |toward_end: bool, ink: Color| {
    let share = match drawn.can_step(toward_end) {
        true => shared::QUIET_ALPHA,
        false => shared::QUIET_ALPHA * shared::QUIET_ALPHA,
    };
    ink.with_alpha(ink.a * share)
};
let pressed = Rc::clone(&walked);
let wash = move |toward_end: bool, fill: fn() -> Color| match pressed.can_step(toward_end) {
    true => fill(),
    false => Color::TRANSPARENT,
};

[view]
row align:center shrink:1 min_width:0
    if scrolls()
        view arrow with:(false, Mark::ChevronBack)
    scroll shrink:1 min_width:0 wheel_scrolls_sideways fade_edges:props.fade_edges track_viewport:viewport
        row track_rect:list
            children props.children
    if scrolls()
        view arrow with:(true, Mark::ChevronForward)

[view "arrow" with:(toward_end: bool, shape: Mark)]
row align:center justify:center shrink:0 a11y:hidden on_press:(move |_| walked.step(toward_end))
        width:(shared::side_around(shared::icon_size(size), shared::icon_pad(size))) min_height:(shared::control_height(size))
        radius:($tokens.radius())
        hover_style(fill:(wash(toward_end, shared::hover_wash)))
        active_style(fill:(wash(toward_end, shared::pressed_wash)))
        color:(ink(toward_end, $text.ink))
    mark name:shape size:size

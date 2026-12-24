//! [`tab_strip`]: the strip a horizontal [`tabs`](crate::tabs) bar scrolls its tabs in once they are wider than its room.

use std::rc::Rc;

use telar::{
    Accessible, AlignItems, BorderRadius, Children, Color, Container, ControlSize, JustifyContent,
    LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle, NodeId, Props, RectStyle, ShapeStyle,
    StyledContainer, box_item, effect, layout_signal,
};

use crate::TabsTokens;
use crate::shared;

/// What a strip's arrows move and what it keeps in view: the tabs it scrolls, in the order they are drawn.
pub(crate) trait Walked {
    /// The box of the tab chosen now, read reactively; `None` while none is drawn.
    fn chosen(&self) -> Option<NodeId>;
    /// Whether a tab stands past the chosen one for an arrow to choose, toward the end of the line or its start, read reactively.
    fn can_step(&self, toward_end: bool) -> bool;
    /// Chooses the tab past the chosen one, toward the end of the line or its start, if there is one.
    fn step(&self, toward_end: bool);
}

/// What [`tab_strip`] scrolls.
#[derive(Props)]
pub(crate) struct TabStripProps {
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

/// What it holds, the tab list, in a strip that scrolls it sideways, by the wheel as well, once it is wider than the room it is given, with the tab chosen kept in its middle, fading toward each edge past which more tabs run where asked, and an arrow at either end that chooses the tab before or after it. The arrows are no Tab stops and say nothing to a reader: the keys that walk the tabs already do what they do.
pub(crate) fn tab_strip(props: TabStripProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let TabStripProps {
        size,
        fade_edges,
        walked,
        children,
    } = props;
    let list = Container::new(LayoutStyle::row(), children.build()?)?;
    let list_rect = layout_signal(list.layout_node()).expect("a tab list is registered");
    let mut held = None;
    let scroll = LayoutScrollArea::new_with(
        LayoutStyle::row().flex_shrink(1.0).min_width(0.0),
        |viewport| {
            held = Some(viewport);
            Ok(box_item(list))
        },
    )?
    .wheel_scrolls_sideways();
    let scroll = match fade_edges {
        true => scroll.fade_edges(),
        false => scroll,
    };
    let viewport = held.expect("a scroll area builds its content before it returns");
    let view = viewport.rect();
    let centering = Rc::clone(&walked);
    // Follows where the chosen tab stands and how wide the view is, never the offset, so scrolling the strip by hand is left alone until another tab is chosen.
    effect(move || {
        if let Some(tab) = centering.chosen() {
            viewport.reveal_at_center(tab);
        }
    });
    let overflows = move || overflows(list_rect.get().width, view.get().width);
    let strip_box = || {
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .flex_shrink(1.0)
            .min_width(0.0)
    };
    let (back, forward) = (Rc::clone(&walked), walked);
    let strip = Container::new(
        strip_box(),
        vec![
            shared::shown_while(overflows, LayoutStyle::row(), move || {
                arrow(size, Rc::clone(&back), false)
            })?,
            box_item(scroll),
            shared::shown_while(overflows, LayoutStyle::row(), move || {
                arrow(size, Rc::clone(&forward), true)
            })?,
        ],
    )?
    .styled_by(strip_box);
    Ok(box_item(strip))
}

/// Whether a list `list` wide overflows the view `view` wide it scrolls in: by more than the pixel snapping can open between the two, since the view's edges are snapped to whole pixels and the list's width is not. Against the view the arrows leave rather than the whole strip. Showing the arrows can only narrow the view, so a list found overflowing stays so; the whole strip widens with its arrows instead wherever it shares a short row with another box that gives way, and would find the list fitting, drop them, and be too narrow again the next frame.
fn overflows(list: f32, view: f32) -> bool {
    list > view + 1.0
}

fn arrow(
    size: ControlSize,
    walked: Rc<dyn Walked>,
    toward_end: bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let spent = {
        let walked = Rc::clone(&walked);
        move || !walked.can_step(toward_end)
    };
    let shape = move || match toward_end {
        true => shared::Mark::ChevronForward,
        false => shared::Mark::ChevronBack,
    };
    let faded = spent.clone();
    let face = shared::drawn_mark(
        size,
        shared::MarkBeside::Control,
        shape,
        move |text| match faded() {
            true => text.color.faded(shared::QUIET_ALPHA * shared::QUIET_ALPHA),
            false => text.color.faded(shared::QUIET_ALPHA),
        },
    )?;
    let wash = |fill: fn() -> Color| {
        let spent = spent.clone();
        move |_r| {
            let rect =
                RectStyle::default().with_radius(BorderRadius::all(TabsTokens::current().radius()));
            match spent() {
                true => rect,
                false => rect.with_fill(fill()),
            }
        }
    };
    let arrow_box = move || {
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .justify_content(JustifyContent::CENTER)
            .flex_shrink(0.0)
            .width(shared::side_around(
                shared::icon_size(size),
                shared::icon_pad(size),
            ))
            .min_height(shared::control_height(size))
    };
    let pressed = spent.clone();
    let arrow = StyledContainer::new(arrow_box(), |_r| RectStyle::default(), vec![face])?
        .styled_by(arrow_box)
        .hover_style(wash(shared::hover_wash))
        .active_style(wash(shared::pressed_wash))
        .on_press(move |_| {
            if !pressed() {
                walked.step(toward_end);
            }
        })
        .a11y_hidden();
    Ok(box_item(arrow))
}

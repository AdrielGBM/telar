use geometry_core::Rect;
use layout_core::{AvailableSpace, LayoutStyle, NodeId};
use ui_tree::RenderNode;

use super::*;
use crate::canvas::Canvas;
use crate::context::{compute_layout, layout_signal, reset_layout_runtime};
use crate::layout_item::LayoutItem;

fn block(style: LayoutStyle) -> Canvas {
    Canvas::new(style, |_| RenderNode::Empty).unwrap()
}

/// A 300×200 viewport over a 100px header, a 40px bar sticking to the top, and 1000px more.
fn page() -> (LayoutScrollArea, NodeId) {
    reset_layout_runtime();
    let bar = block(LayoutStyle::new().sticky().inset_top(0.0).height(40.0));
    let bar_node = bar.layout_node();
    let content = crate::container::Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            Box::new(block(LayoutStyle::new().height(100.0))) as Box<dyn LayoutItem>,
            Box::new(bar),
            Box::new(block(LayoutStyle::new().height(1000.0))),
        ],
    )
    .unwrap();
    let scroll = LayoutScrollArea::new(
        LayoutStyle::new().width(300.0).height(200.0),
        Box::new(content),
    )
    .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    (scroll, bar_node)
}

#[test]
fn a_sticky_box_rests_in_the_flow_until_the_viewport_reaches_it() {
    let (scroll, bar) = page();
    scroll.core.scroll_y.set(60.0);
    assert_eq!(layout_signal(bar).unwrap().get().y, 100.0);
}

#[test]
fn scrolling_past_a_sticky_box_keeps_it_at_the_viewports_edge() {
    let (scroll, bar) = page();
    scroll.core.scroll_y.set(500.0);
    assert_eq!(
        layout_signal(bar).unwrap().get(),
        Rect::new(0.0, 500.0, 300.0, 40.0),
        "the rect every backend draws from is the stuck one"
    );
    scroll.core.scroll_y.set(0.0);
    assert_eq!(
        layout_signal(bar).unwrap().get().y,
        100.0,
        "and it comes back"
    );
}

/// Hit-testing reads the same rect, so a press lands on the box where it is drawn rather than where layout first put it.
#[test]
fn a_stuck_box_is_found_where_it_is_drawn() {
    let (scroll, bar) = page();
    scroll.core.scroll_y.set(500.0);
    let shown = crate::input_region::visible_rect(bar).expect("the bar is on screen");
    assert_eq!((shown.x, shown.y, shown.height), (0.0, 0.0, 40.0));
}

/// A header that sticks over the rows scrolling under it, each pressable, in the order a document reads them: the header first.
fn header_over_rows(
    header_pressed: std::rc::Rc<std::cell::Cell<u32>>,
    rows_pressed: std::rc::Rc<std::cell::Cell<u32>>,
) -> ui_tree::ComponentList {
    use renderer_core::{Color, RectStyle};
    reset_layout_runtime();
    let header = crate::StyledContainer::new(
        LayoutStyle::new().sticky().inset_top(0.0).height(40.0),
        |_| RectStyle::default().with_fill(Color::WHITE),
        Vec::new(),
    )
    .unwrap()
    .on_press(move |_| header_pressed.set(header_pressed.get() + 1));
    let rows = crate::StyledContainer::new(
        LayoutStyle::new().height(1000.0),
        |_| RectStyle::default().with_fill(Color::BLACK),
        Vec::new(),
    )
    .unwrap()
    .on_press(move |_| rows_pressed.set(rows_pressed.get() + 1));
    let content = crate::container::Container::new(
        LayoutStyle::new().flex_column(),
        vec![Box::new(header) as Box<dyn LayoutItem>, Box::new(rows)],
    )
    .unwrap();
    let scroll = LayoutScrollArea::new(
        LayoutStyle::new().width(300.0).height(200.0),
        Box::new(content),
    )
    .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    scroll.core.scroll_y.set(500.0);
    crate::context::relayout_if_dirty();
    let tree = ui_tree::ComponentList::new(scroll);
    let _ = tree.commands();
    tree
}

fn tap(tree: &mut ui_tree::ComponentList, x: f64, y: f64) {
    use platform_core::{Event, PointerButton, PointerSource};
    for event in [
        Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        },
        Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
    ] {
        tree.on_event(&event);
    }
}

/// A box that sticks over the content scrolling under it is drawn over that content, as a document stacks a `position: sticky` box, though it comes first in the order a reader meets them.
#[test]
fn a_stuck_box_is_drawn_over_what_scrolls_under_it() {
    use renderer_core::{Color, DrawCommand};
    let tree = header_over_rows(Default::default(), Default::default());
    let fills: Vec<Color> = tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { style, .. } => style.fill.map(|paint| paint.solid_color()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fills[..2],
        [Color::BLACK, Color::WHITE],
        "the rows first, the header over them"
    );
}

/// The pointer meets the boxes in the order they are drawn, so a press on a stuck header is the header's and not the row's under it.
#[test]
fn a_press_on_a_stuck_box_is_its_own_and_not_the_content_s_under_it() {
    let header = std::rc::Rc::new(std::cell::Cell::new(0));
    let rows = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut tree = header_over_rows(header.clone(), rows.clone());
    tap(&mut tree, 150.0, 20.0);
    assert_eq!((header.get(), rows.get()), (1, 0));
    tap(&mut tree, 150.0, 120.0);
    assert_eq!((header.get(), rows.get()), (1, 1));
}

/// A box stuck to the top of the view is in it already, wherever that is scrolled to and however much of the top an arrival keeps clear.
#[test]
fn revealing_a_stuck_box_or_one_inside_it_leaves_the_view_where_it_is() {
    reset_layout_runtime();
    let handed = std::rc::Rc::new(std::cell::Cell::new(None));
    let given = handed.clone();
    let scroll = LayoutScrollArea::new_with(
        LayoutStyle::new().width(300.0).height(200.0),
        move |viewport| {
            let inner = block(LayoutStyle::new().height(40.0));
            let node = inner.layout_node();
            let bar = crate::container::Container::new(
                LayoutStyle::new().sticky().inset_top(0.0).height(40.0),
                vec![Box::new(inner) as Box<dyn LayoutItem>],
            )?;
            given.set(Some((viewport, node)));
            let content = crate::container::Container::new(
                LayoutStyle::new().flex_column(),
                vec![
                    Box::new(bar) as Box<dyn LayoutItem>,
                    Box::new(block(LayoutStyle::new().height(1000.0))),
                ],
            )?;
            Ok(Box::new(content))
        },
    )
    .unwrap()
    .arrival_margin(|| geometry_core::Insets {
        top: 60.0,
        ..Default::default()
    });
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let (viewport, inner) = handed.take().expect("the scroll is built");
    viewport.scroll_to(0.0, 500.0);
    viewport.reveal(inner, 0.0);
    assert_eq!(viewport.peek_offset(), (0.0, 500.0));
}

/// A box that sticks is drawn over those written after it though a loop or a branch stands between it and their parent, and the boxes are stacked again as it starts and ceases to stick.
#[test]
fn a_sticky_box_standing_in_a_loop_or_a_branch_is_drawn_over_those_beside_it() {
    use renderer_core::{Color, DrawCommand};
    reset_layout_runtime();
    let filled = |color: Color, style: LayoutStyle| {
        crate::StyledContainer::new(
            style.width(100.0).height(40.0),
            move |_| {
                renderer_core::ShapeStyle::with_fill(renderer_core::RectStyle::default(), color)
            },
            Vec::new(),
        )
        .unwrap()
    };
    let stuck = || LayoutStyle::new().sticky().inset_start(0.0);
    let pinned = filled(Color::WHITE, stuck());
    let node = pinned.layout_node();
    let branch =
        crate::container::Container::new(LayoutStyle::new().contents(), vec![Box::new(pinned)])
            .unwrap();
    let row = crate::container::Container::new(
        LayoutStyle::new().flex_row(),
        vec![
            Box::new(branch) as Box<dyn LayoutItem>,
            Box::new(filled(Color::BLACK, LayoutStyle::new().margin_start(-50.0))),
        ],
    )
    .unwrap();
    compute_layout(
        row.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let tree = ui_tree::ComponentList::new(row);
    let drawn = || {
        let commands = tree.commands();
        let fills = commands.iter().filter_map(|command| match command {
            DrawCommand::Rect { style, .. } => style.fill.map(|paint| paint.solid_color()),
            _ => None,
        });
        Vec::from_iter(fills)
    };
    assert_eq!(drawn(), [Color::BLACK, Color::WHITE]);
    let sized = |style: LayoutStyle| style.width(100.0).height(40.0);
    crate::context::set_layout_style(node, sized(LayoutStyle::new()));
    crate::context::relayout_if_dirty();
    assert_eq!(drawn(), [Color::WHITE, Color::BLACK]);
    crate::context::set_layout_style(node, sized(stuck()));
    crate::context::relayout_if_dirty();
    assert_eq!(drawn(), [Color::BLACK, Color::WHITE]);
}

/// What stands outside a scroll says nothing of where its own content is, though it is stuck there itself.
#[test]
fn revealing_an_item_of_a_scroll_inside_a_stuck_box_scrolls_to_it() {
    reset_layout_runtime();
    let handed = std::rc::Rc::new(std::cell::Cell::new(None));
    let given = handed.clone();
    let last = block(LayoutStyle::new().height(40.0));
    let item = last.layout_node();
    let inner = LayoutScrollArea::new_with(
        LayoutStyle::new().width(100.0).height(100.0),
        move |viewport| {
            given.set(Some(viewport));
            let content = crate::container::Container::new(
                LayoutStyle::new().flex_column(),
                vec![
                    Box::new(block(LayoutStyle::new().height(400.0))) as Box<dyn LayoutItem>,
                    Box::new(last),
                ],
            )?;
            Ok(Box::new(content))
        },
    )
    .unwrap();
    let side = crate::container::Container::new(
        LayoutStyle::new().sticky().inset_top(0.0).height(100.0),
        vec![Box::new(inner) as Box<dyn LayoutItem>],
    )
    .unwrap();
    let content = crate::container::Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            Box::new(side) as Box<dyn LayoutItem>,
            Box::new(block(LayoutStyle::new().height(1000.0))),
        ],
    )
    .unwrap();
    let page = LayoutScrollArea::new(
        LayoutStyle::new().width(300.0).height(200.0),
        Box::new(content),
    )
    .unwrap();
    compute_layout(
        page.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    page.core.scroll_y.set(500.0);
    let viewport = handed.take().expect("the scroll is built");
    viewport.reveal(item, 0.0);
    assert_eq!(viewport.peek_offset(), (0.0, 340.0));
}

/// A loop that gains its first sticky box, or is shown again with one, is stacked as it then stands.
#[test]
fn a_loop_is_stacked_again_as_sticky_boxes_come_to_it_and_go() {
    use renderer_core::{Color, DrawCommand};
    reset_layout_runtime();
    let filled = |color: Color, style: LayoutStyle| {
        crate::StyledContainer::new(
            style.width(100.0).height(40.0),
            move |_| {
                renderer_core::ShapeStyle::with_fill(renderer_core::RectStyle::default(), color)
            },
            Vec::new(),
        )
        .unwrap()
    };
    let shown = reactive_core::signal(Vec::<i32>::new());
    let rows = crate::reactive_list::ReactiveList::new(
        LayoutStyle::new().contents(),
        move || shown.get(),
        |at: &i32| *at,
        move |_| {
            let stuck = LayoutStyle::new().sticky().inset_start(0.0);
            Ok(Box::new(filled(Color::WHITE, stuck)))
        },
    )
    .unwrap();
    let list = rows.layout_node();
    let row = crate::container::Container::new(
        LayoutStyle::new().flex_row(),
        vec![
            Box::new(rows) as Box<dyn LayoutItem>,
            Box::new(filled(Color::BLACK, LayoutStyle::new().margin_start(-50.0))),
        ],
    )
    .unwrap();
    compute_layout(
        row.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let tree = ui_tree::ComponentList::new(row);
    let drawn = || {
        crate::context::relayout_if_dirty();
        let commands = tree.commands();
        let fills = commands.iter().filter_map(|command| match command {
            DrawCommand::Rect { style, .. } => style.fill.map(|paint| paint.solid_color()),
            _ => None,
        });
        Vec::from_iter(fills)
    };
    assert_eq!(drawn(), [Color::BLACK]);
    shown.set(vec![1]);
    assert_eq!(drawn(), [Color::BLACK, Color::WHITE]);
    shown.set(Vec::new());
    assert_eq!(drawn(), [Color::BLACK]);
    crate::context::set_display(list, false);
    shown.set(vec![1]);
    drawn();
    crate::context::set_display(list, true);
    assert_eq!(drawn(), [Color::BLACK, Color::WHITE]);
}

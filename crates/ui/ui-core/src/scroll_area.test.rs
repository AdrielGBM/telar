use crate::context::reset_layout_runtime;
use crate::test_support::tick_at;
use geometry_core::Rect;
use layout_core::{AvailableSpace, LayoutStyle, NodeId, SizeDimension};
use platform_core::{Event, PointerSource, ScrollDelta};
use renderer_core::DrawCommand;
use ui_tree::{Component, EventResult, RenderNode};

use super::*;
use crate::Container;
use crate::OwnedBuild;
use crate::canvas::Canvas;
use crate::context::{compute_layout, layout_signal, new_container};
use crate::layout_item::LayoutItem;
use crate::layout_leaf::LayoutLeaf;

#[test]
fn scroll_area_lays_out_its_content() {
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(400.0).height(1000.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let content_node = content.layout_node();
    let scroll = LayoutScrollArea::new(
        LayoutStyle::new().width(300.0).height(160.0),
        Box::new(content),
    )
    .unwrap();
    let scroll_node = scroll.layout_node();
    compute_layout(
        scroll_node,
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(160.0),
    )
    .unwrap();
    let content_rect = layout_signal(content_node).unwrap().get();
    assert_eq!((content_rect.width, content_rect.height), (400.0, 1000.0));
}

/// Torn down the way a container retires a child: its owner first, then its node. Left behind, the content would be walked by the next relayout into rect signals its owner already freed.
#[test]
fn freeing_the_viewport_frees_its_content() {
    reset_layout_runtime();
    let baseline = crate::context::live_node_count();
    let scope = reactive_core::owner_scope();
    let owner = scope.id();
    let row = Canvas::new(LayoutStyle::new().width(300.0).height(40.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let content = Container::new(
        LayoutStyle::new().flex_column(),
        vec![Box::new(row) as Box<dyn LayoutItem>],
    )
    .unwrap();
    let content_node = content.layout_node();
    let scroll = LayoutScrollArea::new(
        LayoutStyle::new().width(300.0).height(160.0),
        Box::new(content),
    )
    .unwrap();
    drop(scope);
    let scroll_node = scroll.layout_node();
    compute_layout(
        scroll_node,
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(160.0),
    )
    .unwrap();

    crate::context::mark_dirty(content_node).unwrap();
    reactive_core::dispose_owner(owner);
    crate::context::remove_node(scroll_node);
    drop(scroll);
    crate::context::relayout_if_dirty();

    assert!(
        layout_signal(content_node).is_none(),
        "the content goes with the viewport that shows it"
    );
    assert_eq!(
        crate::context::live_node_count(),
        baseline,
        "every node the scroll area built is freed"
    );
}

/// A page swapped for a shorter one must not leave the viewport looking at nothing.
///
/// This is the bug as a user meets it: scroll down a long page, switch to a short one, and the panel is blank — the offset is still 600 while there is 200 of content, so the transform has pushed all of it out of the clip. It comes back on the next wheel tick, which is what makes it read as a repaint bug rather than a scroll one. Nothing here touches an input event: the layout alone has to put it right.
#[test]
fn content_that_gets_shorter_pulls_the_view_back_into_it() {
    reset_layout_runtime();
    let tall = Canvas::new(LayoutStyle::new().width(300.0).height(900.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let short = Canvas::new(LayoutStyle::new().width(300.0).height(120.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let short_node = short.layout_node();
    let page = crate::container::Container::new(
        LayoutStyle::new().flex_column(),
        vec![Box::new(tall) as Box<dyn LayoutItem>],
    )
    .unwrap();
    let page_node = page.layout_node();
    let scroll = LayoutScrollArea::new(
        LayoutStyle::new().width(300.0).height(200.0),
        Box::new(page),
    )
    .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    scroll.core.scroll_y.set(600.0);
    assert_eq!(scroll.core.scroll_y.get(), 600.0, "600 of 700 scrollable");

    crate::context::set_children(page_node, &[short_node]).unwrap();
    crate::context::mark_dirty(page_node).unwrap();
    crate::context::relayout_if_dirty();

    assert_eq!(
        scroll.core.scroll_y.get(),
        0.0,
        "a page shorter than the viewport has nothing to scroll, so the view is at its top — not \
         600px past the end of it, drawing nothing"
    );
}

/// A viewport command called from an effect must not subscribe that effect to the offset it writes.
///
/// This is how the fix for "the page changed, put the view back at the top" turned into "the page can no longer be scrolled at all": the effect noticing the page change also *read* the offset, so every wheel tick re-ran it, and it dutifully put the view back at the top. Both commands are `peek`-only for this reason, and both are exercised here — the launcher's follow-the-selection effect calls `reveal` from exactly the same place.
#[test]
fn a_viewport_command_run_from_an_effect_does_not_undo_the_users_own_scrolling() {
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(300.0).height(900.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let row = content.layout_node();
    let captured: Rc<RefCell<Option<ScrollViewport>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&captured);
    let scroll = LayoutScrollArea::new_with(
        LayoutStyle::new().width(300.0).height(200.0),
        move |viewport| {
            *sink.borrow_mut() = Some(viewport);
            Ok(Box::new(content) as Box<dyn LayoutItem>)
        },
    )
    .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let viewport = captured.borrow().clone().expect("the builder ran");

    let page = signal(0u32);
    let watched = page.read_only();
    let commanded = viewport.clone();
    let followed = watched;
    effect(move || {
        followed.get();
        commanded.scroll_to_top();
    });

    scroll.core.scroll_y.set(150.0);
    reactive_core::batch(|| {});
    assert_eq!(
        scroll.core.scroll_y.get(),
        150.0,
        "scrolling is not a page change, so the effect must not have run and pulled the view back"
    );

    page.set(1);
    reactive_core::batch(|| {});
    assert_eq!(
        scroll.core.scroll_y.get(),
        0.0,
        "and the command still does its job when the thing it follows actually changes"
    );

    let revealing = viewport.clone();
    effect(move || {
        watched.get();
        revealing.reveal(row, 4.0);
    });
    scroll.core.scroll_y.set(80.0);
    reactive_core::batch(|| {});
    assert_eq!(
        scroll.core.scroll_y.get(),
        80.0,
        "a row already in view is left alone, and scrolling must not re-ask about it"
    );
}

/// A viewport's edges are snapped to whole pixels and its content's are not, so a last row can end a fraction past a view that has nowhere to scroll.
#[test]
fn a_reveal_leaves_the_view_still_over_content_that_only_a_fraction_of_a_pixel_overflows() {
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(300.0).height(200.4), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let captured: Rc<RefCell<Option<ScrollViewport>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&captured);
    let scroll = LayoutScrollArea::new_with(
        LayoutStyle::new().width(300.0).height(200.0),
        move |viewport| {
            *sink.borrow_mut() = Some(viewport);
            Ok(Box::new(content) as Box<dyn LayoutItem>)
        },
    )
    .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let viewport = captured.borrow().clone().expect("the builder ran");

    viewport.reveal_rect(Rect::new(0.0, 160.0, 300.0, 40.4), 0.0);

    assert_eq!(viewport.peek_offset(), (0.0, 0.0));
}

/// The same rule from the other side: the content stayed, the window grew.
#[test]
fn a_taller_viewport_pulls_the_view_back_into_the_content() {
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(300.0).height(500.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    // Inside a column that fills the surface, which is how a page area gets its height: the viewport is whatever is left over, so resizing the surface resizes it.
    let scroll = LayoutScrollArea::new(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .grow(1.0)
            .min_height(0.0),
        Box::new(content),
    )
    .unwrap();
    let scroll_node = scroll.layout_node();
    let surface = new_container(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
        &[scroll_node],
    )
    .unwrap();
    compute_layout(
        surface,
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    scroll.core.scroll_y.set(400.0);

    // The surface is resized taller — a float dragged by its grip, a monitor that changed mode.
    crate::context::mark_dirty(surface).unwrap();
    compute_layout(
        surface,
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(450.0),
    )
    .unwrap();

    assert_eq!(
        scroll.core.scroll_y.get(),
        50.0,
        "500 of content in 450 of window leaves 50 to scroll, and that is where the view lands"
    );
}

/// A rebuilt tree — a shell following a config edit — is a second scroll area over the same offsets.
#[test]
fn a_scroll_built_on_kept_offsets_opens_where_the_last_one_left_off() {
    reset_layout_runtime();
    let offset = (signal(0.0f32), signal(0.0f32));
    let content = Canvas::new(LayoutStyle::new().width(300.0).height(900.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let first = LayoutScrollArea::new_keeping(
        LayoutStyle::new().width(300.0).height(200.0),
        offset,
        |_| Ok(Box::new(content) as Box<dyn LayoutItem>),
    )
    .unwrap();
    compute_layout(
        first.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    first.core.scroll_y.set(320.0);
    drop(first);

    let content = Canvas::new(LayoutStyle::new().width(300.0).height(900.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let rebuilt = LayoutScrollArea::new_keeping(
        LayoutStyle::new().width(300.0).height(200.0),
        offset,
        |_| Ok(Box::new(content) as Box<dyn LayoutItem>),
    )
    .unwrap();
    assert_eq!(
        rebuilt.core.scroll_y.get(),
        320.0,
        "the tree was replaced, the reader's place in it was not"
    );
    compute_layout(
        rebuilt.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    assert_eq!(
        rebuilt.core.scroll_y.get(),
        320.0,
        "and laying the rebuilt content out does not throw it away — a 0×0 rect is 'not measured yet', \
         not 'nothing to show'"
    );
}

#[test]
fn a_trigger_scrolled_inside_a_scroll_area_anchors_where_it_is_drawn() {
    reset_layout_runtime();
    let spacer = Canvas::new(LayoutStyle::new().width(400.0).height(600.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let trigger = Canvas::new(LayoutStyle::new().width(80.0).height(24.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let trigger_node = trigger.layout_node();
    let content = crate::container::Container::new(
        LayoutStyle::new().flex_column(),
        vec![Box::new(spacer) as Box<dyn LayoutItem>, Box::new(trigger)],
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

    let laid_out = crate::context::use_absolute_rect(trigger_node).unwrap();
    assert!(laid_out.y > 200.0, "the trigger starts below the fold");
    assert_eq!(
        crate::input_region::visible_rect(trigger_node),
        Some(laid_out),
        "unscrolled, drawn position and laid-out position agree"
    );

    scroll.core.scroll_y.set(150.0);
    let drawn = crate::input_region::visible_rect(trigger_node).unwrap();
    assert_eq!(
        drawn.y,
        laid_out.y - 150.0,
        "scrolling down draws the trigger higher, and that is where a panel must anchor"
    );

    // Dropping the area withdraws its registration, so a later query is not shifted by a dead viewport.
    drop(scroll);
    assert_eq!(
        crate::input_region::visible_rect(trigger_node),
        Some(laid_out)
    );
}

pub(crate) fn make_scroll_area() -> (ScrollArea, OwnedBuild) {
    reset_layout_runtime();
    let ((sa, node), built) = OwnedBuild::run(|| {
        let content = Canvas::new(LayoutStyle::new().width(400.0).height(1000.0), |_| {
            RenderNode::Empty
        })
        .unwrap();
        let node = content.layout_node();
        (
            ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(content)),
            node,
        )
    });
    compute_layout(
        node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    (sa, built)
}

/// A wheel turn in the middle of the 400×300 viewport every fixture here uses.
fn settle() {
    let start = reactive_core::thread_clock_now();
    for frame in 1..=40 {
        tick_at(start + std::time::Duration::from_millis(16 * frame));
    }
}

fn wheel_over(delta: ScrollDelta) -> Event {
    Event::Scrolled {
        delta,
        x: 100.0,
        y: 100.0,
        delivery: Delivery::Direct,
    }
}

fn make_scroll_area_small() -> (ScrollArea, OwnedBuild) {
    reset_layout_runtime();
    let ((sa, node), built) = OwnedBuild::run(|| {
        let content = Canvas::new(LayoutStyle::new().width(400.0).height(200.0), |_| {
            RenderNode::Empty
        })
        .unwrap();
        let node = content.layout_node();
        (
            ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(content)),
            node,
        )
    });
    compute_layout(
        node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    (sa, built)
}

#[test]
fn a_click_inside_scrolled_content_that_rerenders_it_does_not_panic() {
    use crate::container::Container;
    use crate::context::layout_signal;
    use crate::styled_container::StyledContainer;
    use platform_core::PointerButton;
    use reactive_core::{OpenBatch, signal};

    reset_layout_runtime();
    let s = signal(0i32);
    let s_cb = s;
    let btn = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| s_cb.update(|n| *n += 1));
    let btn_node = btn.layout_node();
    let s_txt = s;
    let txt = crate::text::Text::new(
        move || format!("{}", s_txt.get()),
        LayoutStyle::new().width(50.0).height(20.0),
        || renderer_core::TextStyle::new(14.0, renderer_core::Color::BLACK),
    )
    .unwrap();
    let content = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(1000.0),
        vec![Box::new(btn), Box::new(txt)],
    )
    .unwrap();
    let content_node = content.layout_node();
    let sa = ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(content));
    compute_layout(
        content_node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let br = layout_signal(btn_node).unwrap().get();

    let mut tree = crate::ComponentList::new(sa);
    let _ = tree.commands();

    let cx = (br.x + br.width / 2.0) as f64;
    let cy = (br.y + br.height / 2.0) as f64;
    for phase in [true, false] {
        let mut held = OpenBatch::open();
        let ev = if phase {
            Event::PointerPressed {
                x: cx,
                y: cy,
                button: PointerButton::Primary,
                source: PointerSource::Mouse,
                count: None,
            }
        } else {
            Event::PointerReleased {
                x: cx,
                y: cy,
                button: PointerButton::Primary,
                source: PointerSource::Mouse,
                delivery: Delivery::Direct,
            }
        };
        if tree.on_event(&ev) == EventResult::Handled {
            held.close();
            held = OpenBatch::open();
        }
        let _ = tree.commands();
        held.close();
    }
    assert_eq!(
        s.get(),
        1,
        "scroll-content click should increment the signal"
    );
}

// The area must cancel the pending tap once it detects the scroll, or the button fires.
#[test]
fn scroll_gesture_over_button_does_not_click() {
    use crate::container::Container;
    use crate::context::layout_signal;
    use crate::styled_container::StyledContainer;
    use platform_core::PointerButton;
    use reactive_core::signal;

    reset_layout_runtime();
    let s = signal(0i32);
    let s_cb = s;
    let btn = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| s_cb.update(|n| *n += 1));
    let btn_node = btn.layout_node();
    let content = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(1000.0),
        vec![Box::new(btn)],
    )
    .unwrap();
    let content_node = content.layout_node();
    let mut sa = ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(content));
    compute_layout(
        content_node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let br = layout_signal(btn_node).unwrap().get();
    let (cx, cy) = (
        (br.x + br.width / 2.0) as f64,
        (br.y + br.height / 2.0) as f64,
    );

    sa.on_event(&Event::PointerPressed {
        x: cx,
        y: cy,
        button: PointerButton::Primary,
        source: PointerSource::Touch { id: 1 },
        count: None,
    });
    for _ in 0..5 {
        sa.on_event(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -20.0 },
            x: cx,
            y: cy,
            delivery: Delivery::Direct,
        });
        sa.on_event(&Event::PointerMoved {
            x: cx,
            y: cy,
            source: PointerSource::Touch { id: 1 },
        });
    }
    sa.on_event(&Event::PointerReleased {
        x: cx,
        y: cy,
        button: PointerButton::Primary,
        source: PointerSource::Touch { id: 1 },
        delivery: Delivery::Direct,
    });

    assert_eq!(
        s.get(),
        0,
        "a scroll gesture over a button must not click it"
    );
    assert!(
        sa.core.scroll_y.get() > 0.0,
        "the gesture should have scrolled the content"
    );
}

/// How many times a box pressed by a finger in a scroll fires when the finger scrolls the content by `travel` before lifting.
fn taps_after_a_scroll_of(travel: f32) -> i32 {
    use crate::styled_container::StyledContainer;
    use platform_core::PointerButton;

    reset_layout_runtime();
    let taps = reactive_core::signal(0i32);
    let pressable = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(60.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| taps.update(|n| *n += 1));
    let pressable_node = pressable.layout_node();
    let content = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(1000.0),
        vec![Box::new(pressable)],
    )
    .unwrap();
    let content_node = content.layout_node();
    let mut area = ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(content));
    compute_layout(
        content_node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let rect = layout_signal(pressable_node).unwrap().get();
    let (x, y) = (
        f64::from(rect.x + rect.width / 2.0),
        f64::from(rect.y + rect.height / 2.0),
    );
    let finger = PointerSource::Touch { id: 1 };
    area.on_event(&Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: finger.clone(),
        count: None,
    });
    area.on_event(&Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -travel },
        x,
        y,
        delivery: Delivery::Direct,
    });
    area.on_event(&Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: finger,
        delivery: Delivery::Direct,
    });
    taps.get()
}

/// A scroll tells a tap from a scroll by the one slop every press does, on every target: the document captures the pointer past that same distance.
#[test]
fn a_scroll_short_of_the_tap_slop_leaves_the_press_a_tap() {
    assert_eq!(taps_after_a_scroll_of(platform_core::TAP_SLOP - 1.0), 1);
}

#[test]
fn a_scroll_past_the_tap_slop_takes_the_press_from_its_content() {
    assert_eq!(taps_after_a_scroll_of(platform_core::TAP_SLOP + 1.0), 0);
}

#[test]
fn as_layout_item_uses_leaf_rect_as_viewport() {
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(400.0).height(1000.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let content_node = content.layout_node();
    let sa = LayoutScrollArea::new(
        LayoutStyle::new().width(400.0).height(300.0),
        Box::new(content),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(300.0),
        &[sa.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();
    compute_layout(
        content_node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let vp = sa.viewport_rect();
    assert_eq!(vp.width, 400.0);
    assert_eq!(vp.height, 300.0);
}

#[test]
fn as_layout_item_emits_clip_and_vbar_on_overflow() {
    reset_layout_runtime();
    let content = Canvas::new(LayoutStyle::new().width(400.0).height(1000.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let content_node = content.layout_node();
    let sa = LayoutScrollArea::new(
        LayoutStyle::new().width(400.0).height(300.0),
        Box::new(content),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(300.0),
        &[sa.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();
    compute_layout(
        content_node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    sa.core.bars_up();
    let view = sa.view();
    let RenderNode::Element {
        children: drawn, ..
    } = &view
    else {
        panic!("expected the scroll area's element")
    };
    if let RenderNode::Group { children, .. } = &drawn[0] {
        assert_eq!(children.len(), 3);
        assert!(
            matches!(&children[0], RenderNode::Clip { .. }),
            "overflowing content is clipped"
        );
        assert!(
            matches!(
                &children[1],
                RenderNode::Primitive(DrawCommand::Rect { .. })
            ),
            "and gets a vertical bar"
        );
    } else {
        panic!("expected Group");
    }
}

#[test]
fn scroll_lines_updates_offset() {
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&wheel_over(ScrollDelta::Lines { x: 0.0, y: -3.0 }));
    settle();
    assert_eq!(sa.core.scroll_y.get(), 60.0);
}

// A wheel outside this viewport belongs to an ancestor or to an inner scroll that consumed it.
#[test]
fn wheel_outside_viewport_does_not_scroll() {
    let (mut sa, _built) = make_scroll_area(); // viewport 400x300
    let result = sa.on_event(&Event::Scrolled {
        delta: ScrollDelta::Lines { x: 0.0, y: -3.0 },
        x: 500.0,
        y: 500.0,
        delivery: Delivery::Direct,
    });
    assert_eq!(result, EventResult::Ignored);
    assert_eq!(
        sa.core.scroll_y.get(),
        0.0,
        "must not scroll when the wheel turned elsewhere"
    );
}

/// The wheel carries where it happened, so the first one lands correctly even though the pointer has never moved — the case a viewport that tracked moves itself could only guess at.
#[test]
fn wheel_inside_viewport_scrolls_without_a_prior_move() {
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&wheel_over(ScrollDelta::Lines { x: 0.0, y: -3.0 }));
    settle();
    assert!(
        sa.core.scroll_y.get() > 0.0,
        "wheel over the viewport scrolls it"
    );
}

/// What a terminal does: its smallest visible step is a whole cell, so the notch is applied at once.
#[test]
fn a_surface_that_cannot_show_the_gap_takes_the_notch_whole() {
    crate::set_surface_conventions(platform_core::SurfaceConventions {
        smooth_wheel: false,
        ..platform_core::SurfaceConventions::default()
    });
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&wheel_over(ScrollDelta::Lines { x: 0.0, y: -3.0 }));
    assert_eq!(sa.core.scroll_y.get(), 60.0, "no frame clock involved");
}

/// A finger landing on a laptop that has both a wheel and a touch screen takes the offset over.
#[test]
fn a_press_catches_a_notch_still_being_covered() {
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&wheel_over(ScrollDelta::Lines { x: 0.0, y: -3.0 }));
    let start = reactive_core::thread_clock_now();
    tick_at(start);
    tick_at(start + std::time::Duration::from_millis(16));
    let caught = sa.core.scroll_y.get();
    assert!((0.0..60.0).contains(&caught), "partway there: {caught}");
    sa.on_event(&Event::PointerPressed {
        x: 10.0,
        y: 10.0,
        button: platform_core::PointerButton::Primary,
        source: platform_core::PointerSource::Mouse,
        count: None,
    });
    settle();
    assert_eq!(sa.core.scroll_y.get(), caught, "the press is in charge now");
}

#[test]
fn scroll_pixels_updates_offset() {
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&wheel_over(ScrollDelta::Pixels { x: 0.0, y: -80.0 }));
    assert_eq!(sa.core.scroll_y.get(), 80.0);
}

#[test]
fn scroll_clamps_to_max() {
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&wheel_over(ScrollDelta::Pixels { x: 0.0, y: -9999.0 }));
    assert_eq!(sa.core.scroll_y.get(), 700.0);
}

#[test]
fn scroll_clamps_to_zero() {
    let (mut sa, _built) = make_scroll_area();
    sa.on_event(&wheel_over(ScrollDelta::Pixels { x: 0.0, y: 9999.0 }));
    assert_eq!(sa.core.scroll_y.get(), 0.0);
}

#[test]
fn a_press_outside_the_viewport_is_not_this_areas() {
    let (mut sa, _built) = make_scroll_area();
    let result = sa.on_event(&Event::PointerPressed {
        x: 500.0,
        y: 100.0,
        button: platform_core::PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    });
    assert!(
        matches!(result, EventResult::Ignored),
        "a press outside the viewport is not this area's business"
    );
}

/// A drag that starts on the content and leaves the viewport keeps following, the way a container broadcasts moves and releases (pointer capture): the content hears every move and the release wherever they are, in its own coordinates, and outside the viewport as covered, so nothing there reads them as hover.
#[test]
fn moves_and_releases_outside_the_viewport_reach_the_content_as_covered() {
    use std::cell::RefCell;
    use std::rc::Rc;

    type Heard = Rc<RefCell<Vec<(&'static str, f64, bool)>>>;
    struct Listening {
        leaf: LayoutLeaf,
        heard: Heard,
    }
    impl Component for Listening {
        fn view(&self) -> RenderNode {
            RenderNode::Empty
        }
        fn on_event(&mut self, event: &Event) -> EventResult {
            let covered = crate::pointer::pointer_occluded();
            let said = match event {
                Event::PointerPressed { y, .. } => ("press", *y),
                Event::PointerMoved { y, .. } => ("move", *y),
                Event::PointerReleased { y, .. } => ("release", *y),
                _ => return EventResult::Ignored,
            };
            self.heard.borrow_mut().push((said.0, said.1, covered));
            EventResult::Handled
        }
    }
    impl LayoutItem for Listening {
        fn layout_node(&self) -> NodeId {
            self.leaf.node
        }
    }

    reset_layout_runtime();
    let heard: Heard = Rc::default();
    let leaf = LayoutLeaf::register(LayoutStyle::new().width(400.0).height(1000.0)).unwrap();
    let node = leaf.node;
    let content = Listening {
        leaf,
        heard: Rc::clone(&heard),
    };
    let mut sa = ScrollArea::new(|| Rect::new(0.0, 50.0, 400.0, 300.0), Box::new(content));
    compute_layout(
        node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();

    sa.on_event(&Event::PointerPressed {
        x: 100.0,
        y: 100.0,
        button: platform_core::PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    });
    sa.on_event(&Event::PointerMoved {
        x: 100.0,
        y: 600.0,
        source: PointerSource::Mouse,
    });
    sa.on_event(&Event::PointerReleased {
        x: 100.0,
        y: 600.0,
        button: platform_core::PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    });
    assert_eq!(
        *heard.borrow(),
        [
            ("press", 50.0, false),
            ("move", 550.0, true),
            ("release", 550.0, true)
        ]
    );
    assert!(
        !crate::pointer::pointer_occluded(),
        "the cover is lifted once the move is delivered"
    );
}

#[test]
fn view_emits_clip_and_scrollbar_when_content_overflows() {
    let (sa, _built) = make_scroll_area();
    sa.core.bars_up();
    let view = sa.view();
    if let RenderNode::Group { children, .. } = view {
        assert_eq!(children.len(), 3);
        assert!(
            matches!(&children[0], RenderNode::Clip { .. }),
            "overflowing content is clipped"
        );
        assert!(
            matches!(
                &children[1],
                RenderNode::Primitive(DrawCommand::Rect { .. })
            ),
            "and gets a scrollbar"
        );
    } else {
        panic!("expected Group");
    }
}

#[test]
fn view_no_scrollbar_when_content_fits() {
    let (sa, _built) = make_scroll_area_small();
    let view = sa.view();
    if let RenderNode::Group { children, .. } = view {
        assert!(
            matches!(&children[1], RenderNode::Empty),
            "content that fits needs no scrollbar"
        );
    } else {
        panic!("expected Group");
    }
}

#[test]
fn child_receives_offset_pointer_event() {
    use std::cell::Cell;
    use std::rc::Rc;

    let captured_y: Rc<Cell<f64>> = Rc::new(Cell::new(-1.0));
    let captured_y_clone = captured_y.clone();

    struct CapturingItem {
        leaf: LayoutLeaf,
        out: Rc<Cell<f64>>,
    }
    impl Component for CapturingItem {
        fn view(&self) -> RenderNode {
            RenderNode::Empty
        }
        fn on_event(&mut self, event: &Event) -> EventResult {
            if let Event::PointerMoved { y, .. } = event {
                self.out.set(*y);
                EventResult::Handled
            } else {
                EventResult::Ignored
            }
        }
    }
    impl LayoutItem for CapturingItem {
        fn layout_node(&self) -> NodeId {
            self.leaf.node
        }
    }

    reset_layout_runtime();
    let leaf = LayoutLeaf::register(LayoutStyle::new().width(400.0).height(1000.0)).unwrap();
    let node = leaf.node;
    let content = CapturingItem {
        leaf,
        out: captured_y_clone,
    };
    let mut sa = ScrollArea::new(|| Rect::new(100.0, 50.0, 400.0, 300.0), Box::new(content));
    compute_layout(
        node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();

    sa.on_event(&Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -100.0 },
        x: 150.0,
        y: 200.0,
        delivery: Delivery::Direct,
    });

    sa.on_event(&Event::PointerMoved {
        x: 150.0,
        y: 200.0,
        source: PointerSource::Mouse,
    });

    assert!(
        (captured_y.get() - 250.0).abs() < 0.001,
        "the node was laid out at the scrolled offset: {}",
        captured_y.get()
    );
}

pub(crate) fn make_scroll_area_wide() -> (ScrollArea, OwnedBuild) {
    reset_layout_runtime();
    let ((sa, node), built) = OwnedBuild::run(|| {
        let content = Canvas::new(LayoutStyle::new().width(1000.0).height(300.0), |_| {
            RenderNode::Empty
        })
        .unwrap();
        let node = content.layout_node();
        (
            ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(content)),
            node,
        )
    });
    compute_layout(
        node,
        AvailableSpace::Definite(1000.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    (sa, built)
}

#[test]
fn scroll_x_lines_updates_offset() {
    let (mut sa, _built) = make_scroll_area_wide();
    sa.on_event(&wheel_over(ScrollDelta::Lines { x: -3.0, y: 0.0 }));
    settle();
    assert_eq!(sa.core.scroll_x.get(), 60.0);
}

#[test]
fn scroll_x_pixels_updates_offset() {
    let (mut sa, _built) = make_scroll_area_wide();
    sa.on_event(&wheel_over(ScrollDelta::Pixels { x: -80.0, y: 0.0 }));
    assert_eq!(sa.core.scroll_x.get(), 80.0);
}

#[test]
fn scroll_x_clamps_to_max() {
    let (mut sa, _built) = make_scroll_area_wide();
    sa.on_event(&wheel_over(ScrollDelta::Pixels { x: -9999.0, y: 0.0 }));
    assert_eq!(sa.core.scroll_x.get(), 600.0);
}

#[test]
fn scroll_x_clamps_to_zero() {
    let (mut sa, _built) = make_scroll_area_wide();
    sa.on_event(&wheel_over(ScrollDelta::Pixels { x: 9999.0, y: 0.0 }));
    assert_eq!(sa.core.scroll_x.get(), 0.0);
}

#[test]
fn view_emits_hbar_when_content_overflows_x() {
    let (sa, _built) = make_scroll_area_wide();
    sa.core.bars_up();
    let view = sa.view();
    if let RenderNode::Group { children, .. } = view {
        assert_eq!(children.len(), 3);
        assert!(
            matches!(&children[0], RenderNode::Clip { .. }),
            "overflowing content is clipped"
        );
        assert!(
            matches!(&children[1], RenderNode::Empty),
            "nothing overflows vertically, so no vertical bar"
        );
        assert!(
            matches!(
                &children[2],
                RenderNode::Primitive(DrawCommand::Rect { .. })
            ),
            "but the horizontal one is there"
        );
    } else {
        panic!("expected Group");
    }
}

#[test]
fn view_no_hbar_when_content_fits_x() {
    let (sa, _built) = make_scroll_area();
    let view = sa.view();
    if let RenderNode::Group { children, .. } = view {
        assert_eq!(children.len(), 3);
        assert!(
            matches!(&children[2], RenderNode::Empty),
            "content that fits horizontally needs no horizontal bar"
        );
    } else {
        panic!("expected Group");
    }
}

/// A press near the viewport's edge let go just past it, still within the tap slop, lands on the part of the same box the viewport has scrolled out of view: the box showed the press canceled there, as it reads the release as covered, so it fires nothing. Let go inside the viewport, it fires.
#[test]
fn a_release_over_content_scrolled_out_of_view_fires_no_tap() {
    use crate::styled_container::StyledContainer;
    use platform_core::PointerButton;
    use reactive_core::signal;

    reset_layout_runtime();
    let pressed = signal(0i32);
    let tall = StyledContainer::new(
        LayoutStyle::new().width(400.0).height(1000.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |_| pressed.update(|n| *n += 1));
    let node = tall.layout_node();
    let mut sa = ScrollArea::new(|| Rect::new(0.0, 0.0, 400.0, 300.0), Box::new(tall));
    compute_layout(
        node,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let tap = |sa: &mut ScrollArea, release_y: f64| {
        sa.on_event(&Event::PointerPressed {
            x: 100.0,
            y: 296.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        });
        sa.on_event(&Event::PointerReleased {
            x: 100.0,
            y: release_y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        });
    };

    tap(&mut sa, 304.0);
    assert_eq!(pressed.get(), 0, "let go over what is scrolled out of view");
    tap(&mut sa, 298.0);
    assert_eq!(pressed.get(), 1, "let go inside the viewport");
}

#[test]
fn an_area_with_no_room_the_way_the_wheel_turns_hands_it_on() {
    let (mut wide, built) = make_scroll_area_wide();
    let result = wide.on_event(&wheel_over(ScrollDelta::Pixels { x: 0.0, y: -80.0 }));
    assert_eq!(result, EventResult::Ignored, "it only scrolls sideways");
    drop(built);

    let (mut fits, built) = make_scroll_area_small();
    let result = fits.on_event(&wheel_over(ScrollDelta::Pixels { x: 0.0, y: -80.0 }));
    assert_eq!(result, EventResult::Ignored, "nothing overflows it");
    drop(built);

    let (mut tall, _built) = make_scroll_area();
    let result = tall.on_event(&wheel_over(ScrollDelta::Pixels { x: 0.0, y: 80.0 }));
    assert_eq!(result, EventResult::Ignored, "it is at its start already");
}

#[test]
fn an_area_at_its_end_hands_the_wheel_on_and_takes_it_back_turned_the_other_way() {
    let (mut sa, _built) = make_scroll_area();
    let down = wheel_over(ScrollDelta::Pixels { x: 0.0, y: -9999.0 });
    assert_eq!(sa.on_event(&down), EventResult::Handled);
    assert_eq!(sa.on_event(&down), EventResult::Ignored);
    let up = wheel_over(ScrollDelta::Pixels { x: 0.0, y: 80.0 });
    assert_eq!(sa.on_event(&up), EventResult::Handled);
    assert_eq!(sa.core.scroll_y.get(), 620.0);
}

#[test]
fn a_wheel_over_an_inner_area_that_cannot_take_it_scrolls_the_one_around_it() {
    reset_layout_runtime();
    let wide = Canvas::new(LayoutStyle::new().width(1000.0).height(100.0), |_| {
        RenderNode::Empty
    })
    .unwrap();
    let inner = LayoutScrollArea::new(
        LayoutStyle::new().width(400.0).height(100.0).shrink(0.0),
        Box::new(wide),
    )
    .unwrap();
    let inner_x = inner.core.scroll_x;
    let inner_y = inner.core.scroll_y;
    let page = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(1000.0),
        vec![Box::new(inner) as Box<dyn LayoutItem>],
    )
    .unwrap();
    let mut outer = LayoutScrollArea::new(
        LayoutStyle::new().width(400.0).height(300.0),
        Box::new(page),
    )
    .unwrap();
    compute_layout(
        outer.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();

    let over_inner = Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -80.0 },
        x: 200.0,
        y: 50.0,
        delivery: Delivery::Direct,
    };
    assert_eq!(outer.on_event(&over_inner), EventResult::Handled);
    assert_eq!(outer.core.scroll_y.get(), 80.0, "the page scrolled");
    assert_eq!((inner_x.get(), inner_y.get()), (0.0, 0.0));

    let sideways = Event::Scrolled {
        delta: ScrollDelta::Pixels { x: -80.0, y: 0.0 },
        x: 200.0,
        y: 10.0,
        delivery: Delivery::Direct,
    };
    outer.on_event(&sideways);
    assert_eq!(inner_x.get(), 80.0, "the inner area keeps what it can take");
    assert_eq!(outer.core.scroll_y.get(), 80.0);
}

fn scroll_area_laid_out_in_bounded_flex(row: bool, style: LayoutStyle) -> Rect {
    reset_layout_runtime();
    let ((_scroll, scroll_node, surface), _built) = OwnedBuild::run(|| {
        let content = Canvas::new(LayoutStyle::new().width(900.0).height(900.0), |_| {
            RenderNode::Empty
        })
        .unwrap();
        let scroll = LayoutScrollArea::new(style, Box::new(content)).unwrap();
        let scroll_node = scroll.layout_node();
        let parent = if row {
            LayoutStyle::new().flex_row().width(200.0).height(100.0)
        } else {
            LayoutStyle::new().flex_column().width(200.0).height(100.0)
        };
        let surface = new_container(parent, &[scroll_node]).unwrap();
        (scroll, scroll_node, surface)
    });
    compute_layout(
        surface,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    layout_signal(scroll_node).unwrap().get()
}

#[test]
fn a_scroll_area_in_a_bounded_column_shrinks_and_scrolls_without_a_zero_minimum() {
    for style in [
        LayoutStyle::new(),
        LayoutStyle::new().grow(1.0),
        LayoutStyle::new().shrink(1.0),
    ] {
        let rect = scroll_area_laid_out_in_bounded_flex(false, style);
        assert_eq!(rect.height, 100.0);
    }
}

#[test]
fn a_scroll_area_in_a_bounded_row_shrinks_and_scrolls_without_a_zero_minimum() {
    for style in [
        LayoutStyle::new(),
        LayoutStyle::new().grow(1.0),
        LayoutStyle::new().shrink(1.0),
    ] {
        let rect = scroll_area_laid_out_in_bounded_flex(true, style);
        assert_eq!(rect.width, 200.0);
    }
}

/// The border colors a control scroll area draws while the keyboard is on it, once its rule answers `ring`.
fn ring_bands(ring: Option<crate::FocusRing>) -> Vec<renderer_core::Paint> {
    reset_layout_runtime();
    let (tree, _built) = OwnedBuild::run(|| {
        let content = Canvas::new(LayoutStyle::new().width(100.0).height(40.0), |_| {
            RenderNode::Empty
        })
        .unwrap();
        let scroll = LayoutScrollArea::new(
            LayoutStyle::new().width(100.0).height(40.0),
            Box::new(content),
        )
        .unwrap()
        .stop(crate::focus::Role::ListBox)
        .focus_ring(move || ring);
        compute_layout(
            scroll.layout_node(),
            AvailableSpace::Definite(100.0),
            AvailableSpace::Definite(40.0),
        )
        .unwrap();
        crate::focus::request(scroll.focus_id().expect("a control holds focus"));
        crate::ComponentList::new(crate::box_item(scroll))
    });
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { style, .. } => style.border.map(|border| border.paint),
            _ => None,
        })
        .collect()
}

#[test]
fn a_control_scroll_area_wears_the_ring_its_rule_answers_and_none_when_it_answers_none() {
    let ring = crate::focus_ring();
    assert_eq!(
        ring_bands(Some(ring)),
        [ring.band.into(), ring.hairline.into()]
    );
    assert!(ring_bands(None).is_empty());
}

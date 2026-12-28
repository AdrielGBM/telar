use crate::context::reset_layout_runtime;
use layout_core::AvailableSpace;
use platform_core::{Delivery, PointerButton, PointerSource};
use reactive_core::{RwSignal, signal};

use super::*;
use crate::OwnedBuild;
use crate::{Accessible, ComponentList};

/// Lays `root` out as a runner lays out a 400×400 window: the surface sized first, then the page, then every root that stands against the surface.
fn lay_out_window(root: NodeId) {
    crate::set_surface_size(geometry_core::Size::new(400.0, 400.0));
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    crate::relayout_if_dirty();
}

/// The other half of the same barrier, and what §1.1 of the audit actually asked for: while a modal is up, Tab must not walk out to the content behind the scrim. The pointer has been blocked there all along; the keyboard was not, because the tab order is a list and a list has no notion of in front or behind.
#[test]
fn a_modal_that_is_up_holds_tab_inside_itself() {
    use crate::{StyledContainer, focus};

    reset_layout_runtime();
    let behind = focus::next_id();
    focus::register_as(behind, focus::FocusKind::Widget);

    let below = focus::next_id();
    let inside = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {});
    let _overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![Box::new(inside)])).unwrap();
    let above = focus::next_id();

    focus::request(behind);
    focus::focus_next();
    let landed = focus::current().expect("something took focus");
    assert!(
        landed > below && landed < above,
        "Tab left the modal that is up and landed on the content behind it"
    );
}

const GAP: f32 = 4.0;

/// Where a `size` panel is set beside `trigger` on `side` of a left-to-right `viewport`, a gap away.
fn spot(trigger: Rect, size: Size, side: Side, viewport: Rect) -> (f32, f32) {
    let spot = Anchoring::new(trigger, side, viewport, Direction::Ltr)
        .gap(GAP)
        .place(size);
    (spot.x, spot.y)
}

/// A panel is placed from its trigger and then kept on screen. Without the second half, a tooltip on the rightmost button of a toolbar is laid out past the window edge and its text wraps into a column — the shape of the bug, not a cosmetic offset.
#[test]
fn an_anchored_panel_shifts_and_flips_to_stay_on_screen() {
    let viewport = Rect::new(0.0, 0.0, 400.0, 300.0);
    let panel = Size::new(120.0, 60.0);

    let trigger = Rect::new(100.0, 100.0, 40.0, 20.0);
    assert_eq!(
        spot(trigger, panel, Side::Below, viewport),
        (100.0, 120.0 + GAP)
    );

    let right = Rect::new(380.0, 100.0, 20.0, 20.0);
    assert_eq!(
        spot(right, panel, Side::Below, viewport),
        (400.0 - 120.0 - EDGE_MARGIN, 120.0 + GAP)
    );

    let low = Rect::new(100.0, 270.0, 40.0, 20.0);
    let (_, y) = spot(low, panel, Side::Below, viewport);
    assert_eq!(y, 270.0 - 60.0 - GAP, "opens upward instead");

    let tall = Size::new(120.0, 400.0);
    let (_, y) = spot(low, tall, Side::Below, viewport);
    assert_eq!(y, EDGE_MARGIN, "the roomier side, as far up as the margin");
}

fn trigger_at(y: f32) -> Rect {
    Rect::new(10.0, y, 100.0, 36.0)
}

fn window(height: f32) -> Rect {
    Rect::new(0.0, 0.0, 400.0, height)
}

fn below(anchor: Rect, viewport: Rect) -> Anchoring {
    Anchoring::new(anchor, Side::Below, viewport, Direction::Ltr)
}

#[test]
fn a_panel_that_fits_opens_below_at_its_size() {
    let spot = below(trigger_at(0.0), window(400.0)).place(Size::new(180.0, 100.0));
    assert_eq!(spot, Rect::new(10.0, 36.0, 180.0, 100.0));
}

/// A list longer than the window used to open at its full height and run off the bottom; capped to the room, it scrolls inside it instead.
#[test]
fn a_panel_taller_than_the_room_below_is_capped_to_it() {
    let spot = below(trigger_at(0.0), window(200.0)).place(Size::new(180.0, 800.0));
    assert_eq!(spot.y, 36.0);
    assert_eq!(spot.y + spot.height, 200.0 - EDGE_MARGIN);
}

#[test]
fn a_panel_flips_above_when_it_does_not_fit_below_and_there_is_more_room_there() {
    let spot = below(trigger_at(300.0), window(400.0)).place(Size::new(180.0, 250.0));
    assert_eq!(spot.height, 250.0);
    assert_eq!(
        spot.y + spot.height,
        300.0,
        "its bottom edge meets the trigger"
    );
}

#[test]
fn a_flipped_panel_is_capped_to_the_room_above() {
    let spot = below(trigger_at(300.0), window(400.0)).place(Size::new(180.0, 800.0));
    assert_eq!(spot.y, EDGE_MARGIN);
    assert_eq!(spot.y + spot.height, 300.0);
}

#[test]
fn a_panel_too_tall_for_either_side_stays_where_it_was_asked_when_that_side_is_roomier() {
    let spot = below(trigger_at(150.0), window(400.0)).place(Size::new(180.0, 800.0));
    assert_eq!(spot.y, 186.0);
    assert_eq!(spot.y + spot.height, 400.0 - EDGE_MARGIN);
}

/// An anchor reaching under a bar at the area's edge, or standing past it, holds the panel off that edge rather than letting it start under the bar, and the room it has is what is left past the edge.
#[test]
fn an_anchor_at_the_area_s_edge_holds_the_panel_inside_it() {
    let area = Rect::new(0.0, 40.0, 400.0, 360.0);
    let spot = below(trigger_at(0.0), area).place(Size::new(180.0, 100.0));
    assert_eq!(spot.y, 40.0 + EDGE_MARGIN);
    assert_eq!(spot.height, 100.0);

    let spot = below(trigger_at(-50.0), area).place(Size::new(180.0, 800.0));
    assert_eq!(spot.y, 40.0 + EDGE_MARGIN);
    assert_eq!(spot.y + spot.height, 400.0 - EDGE_MARGIN);

    let above = Anchoring::new(trigger_at(420.0), Side::Above, area, Direction::Ltr);
    let spot = above.place(Size::new(180.0, 100.0));
    assert_eq!(spot.y + spot.height, 400.0 - EDGE_MARGIN);
}

/// The cap a panel is laid out under is the roomier side, and whatever it measures under it is placed without a second pass: it either fits where it was asked to open, or it is no taller than the side it flips to.
#[test]
fn the_room_is_the_roomier_side_and_what_fits_it_is_placed_in_full() {
    let anchoring = below(trigger_at(300.0), window(400.0));
    let room = anchoring.room();
    assert_eq!(room.height, 300.0 - EDGE_MARGIN);
    assert_eq!(room.width, 400.0 - EDGE_MARGIN * 2.0);
    for height in [20.0, 60.0, 61.0, 200.0, room.height] {
        let spot = anchoring.place(Size::new(180.0, height));
        assert_eq!(spot.height, height, "a panel of {height} is drawn whole");
    }
}

/// A context menu opens at a point, which is an anchor of no size: below and after it, or above it when the room is there.
#[test]
fn a_point_anchor_opens_below_it_and_flips_above_it() {
    let viewport = window(300.0);
    let point = Rect::new(40.0, 30.0, 0.0, 0.0);
    let spot = below(point, viewport).place(Size::new(120.0, 100.0));
    assert_eq!((spot.x, spot.y), (40.0, 30.0));

    let low = Rect::new(390.0, 280.0, 0.0, 0.0);
    let spot = below(low, viewport).place(Size::new(120.0, 100.0));
    assert_eq!(spot.y + spot.height, 280.0, "above the point");
    assert_eq!(
        spot.x,
        400.0 - 120.0 - EDGE_MARGIN,
        "and back inside the window"
    );
}

/// A submenu opens beside its row and level with it, rather than centered on it.
#[test]
fn a_panel_beside_its_anchor_can_line_up_with_its_start() {
    let row = Rect::new(100.0, 250.0, 120.0, 30.0);
    let spot = Anchoring::new(row, Side::End, window(300.0), Direction::Ltr)
        .align(Align::Start)
        .place(Size::new(120.0, 30.0));
    assert_eq!((spot.x, spot.y), (220.0, 250.0));

    let spot = Anchoring::new(row, Side::End, window(300.0), Direction::Ltr)
        .align(Align::Start)
        .place(Size::new(120.0, 100.0));
    assert_eq!(
        spot.y + spot.height,
        300.0 - EDGE_MARGIN,
        "shifted up to stay on screen"
    );
}

/// A panel lined up with its anchor's end ends where the anchor ends, which is its left edge in a surface written right to left.
#[test]
fn a_panel_under_its_anchor_can_line_up_with_its_end() {
    let button = Rect::new(200.0, 0.0, 40.0, 36.0);
    let ltr = below(button, window(400.0))
        .align(Align::End)
        .place(Size::new(180.0, 100.0));
    assert_eq!(ltr.x + ltr.width, 240.0);
    let rtl = Anchoring::new(button, Side::Below, window(400.0), Direction::Rtl)
        .align(Align::End)
        .place(Size::new(180.0, 100.0));
    assert_eq!(rtl.x, 200.0);
}

/// The gap between a panel and its anchor is kept on whichever side the panel ends up: a gap below a trigger it drops from, a gap above one it flips over, and the room on each side is what is left once the gap is kept.
#[test]
fn the_gap_is_kept_on_the_side_the_panel_opens_on() {
    let gap = 8.0;
    let spot = below(trigger_at(0.0), window(400.0))
        .gap(gap)
        .place(Size::new(180.0, 100.0));
    assert_eq!(spot.y, 36.0 + gap, "a gap under the trigger");

    let flipped = below(trigger_at(300.0), window(400.0)).gap(gap);
    assert_eq!(flipped.room().height, 300.0 - gap - EDGE_MARGIN);
    let spot = flipped.place(Size::new(180.0, 250.0));
    assert_eq!(spot.y + spot.height, 300.0 - gap, "a gap over the trigger");

    let spot = flipped.place(Size::new(180.0, 60.0));
    assert_eq!(
        spot.y + spot.height,
        300.0 - gap,
        "sixty fit below the trigger only without the gap, so it flips"
    );
    let spot = below(trigger_at(300.0), window(400.0)).place(Size::new(180.0, 60.0));
    assert_eq!(spot.y, 336.0, "and with none it stays below");
}

#[test]
fn an_unbounded_viewport_never_constrains() {
    let unbounded = Rect::new(0.0, 0.0, f32::MAX, f32::MAX);
    let spot = below(trigger_at(0.0), unbounded).place(Size::new(180.0, 800.0));
    assert_eq!(spot, Rect::new(10.0, 36.0, 180.0, 800.0));
}

/// Beside the trigger, the panel centers on it and flips across it when its own side runs out — the same two rules the vertical placements follow, on the other axis. A control in a vertical rail has no room below it and all the room in the world beside it, which is why the sideways pair exists at all.
#[test]
fn a_panel_placed_beside_its_trigger_centers_on_it_and_flips_when_it_has_to() {
    let viewport = Rect::new(0.0, 0.0, 400.0, 300.0);
    let panel = Size::new(120.0, 60.0);
    let trigger = Rect::new(200.0, 100.0, 40.0, 20.0);

    let (dx, dy) = spot(trigger, panel, Side::End, viewport);
    assert_eq!(dx, 240.0 + GAP, "starts a gap past where the trigger ends");
    assert_eq!(dy, 100.0 + (20.0 - 60.0) / 2.0, "centered on the trigger");

    let (dx, _) = spot(trigger, panel, Side::Start, viewport);
    assert_eq!(dx, 80.0 - GAP, "ends a gap before the trigger starts");

    let rail = Rect::new(4.0, 100.0, 40.0, 20.0);
    let (dx, _) = spot(rail, panel, Side::Start, viewport);
    assert_eq!(dx, 44.0 + GAP, "flipped to the trailing side");

    // A tooltip beside a 36px button was crisp and the same one under a 28px tab was blurred, from nothing but the half pixel each placement contributed.
    let odd = Rect::new(200.0, 100.0, 40.0, 21.0);
    let (dx, dy) = spot(odd, panel, Side::End, viewport);
    assert_eq!((dx, dy), (dx.round(), dy.round()), "on the pixel grid");
}

/// The start and the end of a line are the left and the right in a left-to-right surface and the other way round in a right-to-left one, and a panel dropping below its trigger lines up with whichever edge the line starts from.
#[test]
fn start_and_end_follow_the_way_the_surface_reads() {
    let trigger = Rect::new(200.0, 100.0, 40.0, 20.0);
    let size = Size::new(120.0, 60.0);
    let placed = |side: Side, direction: Direction| {
        Anchoring::new(trigger, side, window(300.0), direction).place(size)
    };
    let left_of_trigger = |spot: Rect| spot.x + spot.width <= trigger.x;
    let right_of_trigger = |spot: Rect| spot.x >= trigger.x + trigger.width;

    assert!(right_of_trigger(placed(Side::End, Direction::Ltr)));
    assert!(left_of_trigger(placed(Side::End, Direction::Rtl)));
    assert!(left_of_trigger(placed(Side::Start, Direction::Ltr)));
    assert!(right_of_trigger(placed(Side::Start, Direction::Rtl)));

    let below_ltr = placed(Side::Below, Direction::Ltr);
    assert_eq!(below_ltr.x, trigger.x, "its left edge on the trigger's");
    let below_rtl = placed(Side::Below, Direction::Rtl);
    assert_eq!(
        below_rtl.x + below_rtl.width,
        trigger.x + trigger.width,
        "its right edge on the trigger's"
    );
}
use crate::container::Container;
use crate::context::compute_layout;

fn press(x: f64, y: f64) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}
fn release(x: f64, y: f64) -> Event {
    Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

// Mirrors the runner: the overlay registry first, then the tree only if no overlay consumed the event.
fn route(tree: &mut ComponentList, event: &Event) {
    if crate::dispatch_overlays(event) == EventResult::Ignored {
        tree.on_event(event);
    }
}

fn pressable(flag: RwSignal<bool>) -> Container {
    Container::new(LayoutStyle::new().width(400.0).height(400.0), vec![])
        .unwrap()
        .on_press(move |_| flag.set(true))
}

#[test]
fn background_alone_receives_tap() {
    reset_layout_runtime();
    let clicked = signal(false);
    let bg = pressable(clicked);
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        vec![Box::new(bg)],
    )
    .unwrap();
    let root_node = root.layout_node();
    lay_out_window(root_node);
    let mut tree = ComponentList::new(root);
    let _ = tree.commands();

    route(&mut tree, &press(200.0, 200.0));
    route(&mut tree, &release(200.0, 200.0));
    assert!(
        clicked.get(),
        "background on_press must fire without an overlay"
    );
}

#[test]
fn overlay_receives_tap_and_blocks_background() {
    reset_layout_runtime();
    let bg_clicked = signal(false);
    let overlay_clicked = signal(false);

    let bg = pressable(bg_clicked);
    let scrim = Container::new(LayoutStyle::new().width(400.0).height(400.0), vec![])
        .unwrap()
        .on_press({
            let s = overlay_clicked;
            move |_| s.set(true)
        });
    let overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![Box::new(scrim)])).unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        vec![Box::new(bg), Box::new(overlay)],
    )
    .unwrap();
    let root_node = root.layout_node();
    lay_out_window(root_node);
    let mut tree = ComponentList::new(root);
    let _ = tree.commands();

    route(&mut tree, &press(200.0, 200.0));
    route(&mut tree, &release(200.0, 200.0));

    assert!(
        overlay_clicked.get(),
        "the tap must reach the overlay content"
    );
    assert!(
        !bg_clicked.get(),
        "the overlay must block the tap from the content behind it"
    );
}

// The page is laid out first and only then does the modal open, so `content_rect` reaches the surface on a later relayout; the test above covers an overlay built with its page.
#[test]
fn hoisted_overlay_blocks_background() {
    use crate::context::relayout_if_dirty;

    reset_layout_runtime();
    let bg_clicked = signal(false);

    let bg = pressable(bg_clicked);
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        vec![Box::new(bg)],
    )
    .unwrap();
    let root_node = root.layout_node();
    lay_out_window(root_node);
    let mut tree = ComponentList::new(root);
    let _ = tree.commands();

    let overlay_clicked = signal(false);
    let scrim = Container::new(LayoutStyle::new().width(400.0).height(400.0), vec![])
        .unwrap()
        .on_press({
            let s = overlay_clicked;
            move |_| s.set(true)
        });
    let _overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![Box::new(scrim)])).unwrap();
    relayout_if_dirty();

    route(&mut tree, &press(200.0, 200.0));
    route(&mut tree, &release(200.0, 200.0));

    assert!(
        overlay_clicked.get(),
        "the tap must reach the hoisted overlay content"
    );
    assert!(
        !bg_clicked.get(),
        "the hoisted overlay must block the tap from the page behind it"
    );
}

#[test]
fn click_through_overlay_lets_background_tap_through() {
    reset_layout_runtime();
    let bg_clicked = signal(false);
    let panel_clicked = signal(false);

    let bg = pressable(bg_clicked);
    let panel = Container::new(LayoutStyle::new().width(100.0).height(100.0), vec![])
        .unwrap()
        .on_press({
            let s = panel_clicked;
            move |_| s.set(true)
        });
    let overlay = Overlay::click_through(LayoutStyle::new(), || Ok(vec![Box::new(panel)])).unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        vec![Box::new(bg), Box::new(overlay)],
    )
    .unwrap();
    let root_node = root.layout_node();
    lay_out_window(root_node);
    let mut tree = ComponentList::new(root);
    let _ = tree.commands();

    route(&mut tree, &press(200.0, 200.0));
    route(&mut tree, &release(200.0, 200.0));
    assert!(
        bg_clicked.get(),
        "a tap on the transparent area must reach the background"
    );
    assert!(
        !panel_clicked.get(),
        "the panel must not receive a tap outside it"
    );

    bg_clicked.set(false);
    route(&mut tree, &press(50.0, 50.0));
    route(&mut tree, &release(50.0, 50.0));
    assert!(panel_clicked.get(), "a tap on the panel must reach it");
    assert!(
        !bg_clicked.get(),
        "the panel must block the tap from the background"
    );
}

/// Moves the pointer onto the panel `over` makes a layer of, then off it, and checks that each move is the hover of the box it lands on.
fn assert_the_move_off_reaches_the_page(over: impl FnOnce(crate::StyledContainer) -> Overlay) {
    reset_layout_runtime();
    let hovered = |side: f32| {
        let shown = signal(false);
        let made = crate::StyledContainer::new(
            LayoutStyle::new().width(side).height(side),
            |_| renderer_core::RectStyle::default(),
            vec![],
        );
        (made.unwrap().on_hover(move |on| shown.set(on)), shown)
    };
    let ((page, on_page), (panel, on_panel)) = (hovered(400.0), hovered(100.0));
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        vec![Box::new(page), Box::new(over(panel))],
    )
    .unwrap();
    lay_out_window(root.layout_node());
    let mut tree = ComponentList::new(root);
    let _ = tree.commands();
    let mut moved = |x: f64, y: f64| {
        let source = PointerSource::Mouse;
        route(&mut tree, &Event::PointerMoved { x, y, source });
        (on_page.peek(), on_panel.peek())
    };
    assert_eq!(moved(50.0, 50.0), (false, true));
    assert_eq!(moved(200.0, 200.0), (true, false));
}

#[test]
fn the_move_off_a_click_through_layer_reaches_what_it_lands_on() {
    assert_the_move_off_reaches_the_page(|panel| {
        Overlay::click_through(LayoutStyle::new(), || Ok(vec![Box::new(panel)])).unwrap()
    });
}

#[test]
fn the_move_off_a_modeless_layer_reaches_what_it_lands_on() {
    assert_the_move_off_reaches_the_page(|panel| {
        let content = || Ok(vec![Box::new(panel) as Box<dyn LayoutItem>]);
        let close = |_: CloseRequest| {};
        Overlay::disclosed(LayoutStyle::new(), close, PressAway::Holds, content).unwrap()
    });
}

/// `content` set below `trigger`, a gap away.
fn anchored_below(trigger: NodeId, content: crate::StyledContainer) -> crate::StyledContainer {
    content
        .anchored(move || Anchored::new(trigger, Side::Below).gap(GAP))
        .expect("a box laid out can be set beside a target")
}

#[test]
fn anchored_content_tracks_trigger() {
    use crate::StyledContainer;

    reset_layout_runtime();
    let placed = |x: f32, y: f32| {
        LayoutStyle::new()
            .absolute()
            .inset_start(x)
            .inset_top(y)
            .width(80.0)
            .height(30.0)
    };
    let trigger = Container::new(placed(50.0, 20.0), vec![]).unwrap();
    let node = trigger.layout_node();
    let panel = StyledContainer::new(
        LayoutStyle::new().width(120.0).height(60.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap();
    let panel_node = panel.layout_node();
    let overlay = Overlay::click_through(LayoutStyle::new(), || {
        Ok(vec![Box::new(anchored_below(node, panel))])
    })
    .unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        vec![Box::new(trigger), Box::new(overlay)],
    )
    .unwrap();
    lay_out_window(root.layout_node());
    let tree = ComponentList::new(root);
    let drawn = || {
        let _ = tree.commands();
        crate::visible_rect(panel_node).expect("the panel is drawn")
    };

    assert_eq!(drawn(), Rect::new(50.0, 50.0 + GAP, 120.0, 60.0));
    crate::context::set_layout_style(node, placed(200.0, 100.0));
    crate::relayout_if_dirty();
    assert_eq!(drawn(), Rect::new(200.0, 130.0 + GAP, 120.0, 60.0));
}

fn fills_in_order(
    commands: &[renderer_core::DrawCommand],
    color: renderer_core::Color,
) -> Vec<(usize, Rect)> {
    commands
        .iter()
        .enumerate()
        .filter_map(|(at, command)| match command {
            renderer_core::DrawCommand::Rect { rect, style, .. }
                if style.fill == Some(color.into()) =>
            {
                Some((at, *rect))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_modal_open_from_the_start_covers_the_window_above_the_tree() {
    use crate::{StyledContainer, WindowRoot, relayout_if_dirty};
    use renderer_core::{Color, RectStyle, ShapeStyle};

    reset_layout_runtime();
    let swatch = |color: Color, style: LayoutStyle| {
        StyledContainer::new(
            style,
            move |_| RectStyle::default().with_fill(color),
            vec![],
        )
        .unwrap()
    };
    let fill = || {
        LayoutStyle::new()
            .width(layout_core::SizeDimension::Percent(1.0))
            .height(layout_core::SizeDimension::Percent(1.0))
    };
    let scrim = swatch(Color::BLACK, fill());
    let modal = Overlay::new(LayoutStyle::new(), || Ok(vec![Box::new(scrim)])).unwrap();
    let declared_in = Container::new(
        LayoutStyle::new().width(120.0).height(60.0),
        vec![Box::new(modal)],
    )
    .unwrap();
    let page = Container::new(
        LayoutStyle::new().flex_column().grow(1.0),
        vec![
            Box::new(swatch(Color::WHITE, LayoutStyle::new().height(40.0))),
            Box::new(declared_in),
        ],
    )
    .unwrap();
    crate::set_surface_size(geometry_core::Size::new(400.0, 300.0));
    let mut tree = ComponentList::new(WindowRoot::new(Box::new(page)));
    tree.on_event(&Event::WindowResized {
        width: 400,
        height: 300,
    });
    relayout_if_dirty();

    let commands = tree.commands().clone();
    let scrims = fills_in_order(&commands, Color::BLACK);
    assert_eq!(
        scrims.iter().map(|(_, rect)| *rect).collect::<Vec<_>>(),
        [Rect::new(0.0, 0.0, 400.0, 300.0)],
        "the scrim spans the window, not the 120×60 box it was declared in"
    );
    let (page_at, _) = fills_in_order(&commands, Color::WHITE)[0];
    assert!(scrims[0].0 > page_at, "the modal is drawn above the tree");
    assert_eq!(
        crate::dispatch_overlays(&press(350.0, 250.0)),
        EventResult::Handled,
        "and blocks the whole window, far from where it was declared"
    );
}

#[test]
fn dropping_a_hoisted_overlay_leaves_its_content_for_the_placeholder_that_holds_it() {
    use crate::context::{layout_signal, live_node_count, relayout_if_dirty, remove_node};

    reset_layout_runtime();
    crate::set_surface_size(geometry_core::Size::new(400.0, 400.0));
    let baseline = live_node_count();
    let overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![])).unwrap();
    let content = overlay.content_node();
    let placeholder = overlay.layout_node();
    assert_ne!(content, placeholder, "the content is hoisted");
    relayout_if_dirty();

    drop(overlay);
    assert!(
        layout_signal(content).is_some(),
        "the content outlives the widget until its owner is disposed"
    );

    remove_node(placeholder);
    assert!(
        layout_signal(content).is_none(),
        "freed with its placeholder"
    );
    assert_eq!(live_node_count(), baseline);
}

/// An owner disposed without freeing its nodes takes their rect signals with it: an overlay's content still laid out against the surface on the next pass wrote to them, and the pass panicked.
#[test]
fn disposing_its_owner_stops_an_overlays_content_being_laid_out() {
    use crate::context::{relayout_if_dirty, set_surface_size};

    reset_layout_runtime();
    set_surface_size(geometry_core::Size::new(400.0, 400.0));
    let scope = reactive_core::owner_scope();
    let panel = Container::new(LayoutStyle::new().width(50.0).height(20.0), vec![]).unwrap();
    let overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![Box::new(panel)])).unwrap();
    let tree = ComponentList::new(
        Container::new(LayoutStyle::new().flex_column(), vec![Box::new(overlay)]).unwrap(),
    );
    let owner = scope.id();
    drop(scope);
    relayout_if_dirty();

    drop(tree);
    reactive_core::dispose_owner(owner);
    set_surface_size(geometry_core::Size::new(500.0, 500.0));
    relayout_if_dirty();
}

/// Its content is a root of its own, so a box hiding the place it was declared in has to tell it, as it tells a fixed layer: an open overlay is hidden with that box rather than closed, and back when the box is.
#[test]
fn a_box_hiding_where_the_overlay_was_declared_hides_the_overlay() {
    use crate::{Container, StyledContainer};
    use renderer_core::{DrawCommand, ElementId};
    use ui_tree::SegmentRoot;

    reset_layout_runtime();
    let panel = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap();
    let panel_node = panel.layout_node();
    let overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![Box::new(panel)])).unwrap();
    let section =
        Container::new(LayoutStyle::new().flex_column(), vec![Box::new(overlay)]).unwrap();
    let section_node = section.layout_node();
    let root = SegmentRoot::mount(section);
    let drawn = |root: &SegmentRoot| {
        let id = ElementId(panel_node.into());
        root.commands().iter().any(
            |command| matches!(command, DrawCommand::PushElement { element } if element.id == id),
        )
    };
    assert!(drawn(&root));

    crate::context::set_layout_style(section_node, LayoutStyle::new().flex_column().shown(false));
    assert!(!drawn(&root), "hidden with the section it was declared in");

    crate::context::set_layout_style(section_node, LayoutStyle::new().flex_column().shown(true));
    assert!(drawn(&root), "and back when the section is");
}

/// The boxes a modal overlay is made of say so, naming the layer and, once it is given, the control it was opened from: what lets a document make the rest of the page inert. An overlay that takes no pointer says nothing.
#[test]
fn a_modal_overlay_marks_its_boxes_and_names_what_opened_it() {
    use crate::{Container, StyledContainer};
    use renderer_core::{DrawCommand, ElementId, LayerMark, Modal};
    use ui_tree::SegmentRoot;

    reset_layout_runtime();
    let was = ui_tree::set_element_capture(true);
    let boxed = || {
        StyledContainer::new(
            LayoutStyle::new().width(50.0).height(20.0),
            |_r| renderer_core::RectStyle::default(),
            vec![],
        )
        .unwrap()
    };
    let trigger = boxed();
    let trigger_node = trigger.layout_node();
    let (first, second, tip) = (boxed(), boxed(), boxed());
    let (first_node, second_node, tip_node) =
        (first.layout_node(), second.layout_node(), tip.layout_node());
    let menu = Overlay::new(LayoutStyle::new(), || {
        Ok(vec![Box::new(first), Box::new(second)])
    })
    .unwrap()
    .owned_by(trigger_node);
    let tooltip = Overlay::click_through(LayoutStyle::new(), || {
        Ok(vec![Box::new(anchored_below(trigger_node, tip))])
    })
    .unwrap();
    let section = Container::new(
        LayoutStyle::new().flex_column(),
        vec![Box::new(trigger), Box::new(menu), Box::new(tooltip)],
    )
    .unwrap();
    let root = SegmentRoot::mount(section);
    let modal_of = |node: NodeId| {
        let id = ElementId(node.into());
        root.commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::PushElement { element } if element.id == id => {
                    Some(element.semantics.layer)
                }
                _ => None,
            })
            .expect("the box is drawn")
    };
    let layer = Some(LayerMark::Modal(Modal {
        layer: renderer_core::ElementId(first_node.into()),
        opened_from: Some(renderer_core::ElementId(trigger_node.into())),
    }));
    assert_eq!(modal_of(first_node), layer);
    assert_eq!(
        modal_of(second_node),
        layer,
        "one layer, however many boxes"
    );
    assert_eq!(modal_of(trigger_node), None);
    assert_eq!(modal_of(tip_node), None);
    ui_tree::set_element_capture(was);
}

/// Content that answers the pointer withdraws itself from the input registry as the anchored overlay holding it goes, while that overlay is withdrawing from the same registry: a hint that closes when the pointer leaves it.
#[test]
fn an_anchored_overlay_whose_content_answers_the_pointer_can_close() {
    use crate::{Region, StyledContainer, box_item};

    reset_layout_runtime();
    let boxed = || {
        StyledContainer::new(
            LayoutStyle::new().width(50.0).height(20.0),
            |_r| renderer_core::RectStyle::default(),
            vec![],
        )
        .unwrap()
    };
    let trigger = boxed();
    let trigger_node = trigger.layout_node();
    let showing = signal(true);
    let hovered = signal(false);
    let tip = Region::new(
        LayoutStyle::column(),
        move || showing.get(),
        move |showing| -> Result<Box<dyn LayoutItem>, LayoutError> {
            if !showing {
                return Ok(box_item(boxed()));
            }
            let content = anchored_below(
                trigger_node,
                boxed().on_hover(move |over| hovered.set(over)),
            );
            Ok(box_item(Overlay::click_through(
                LayoutStyle::new(),
                || Ok(vec![Box::new(content)]),
            )?))
        },
    )
    .unwrap();
    let section = Container::new(
        LayoutStyle::new().flex_column(),
        vec![Box::new(trigger), Box::new(tip)],
    )
    .unwrap();
    compute_layout(
        section.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let tree = ComponentList::new(section);
    let _ = tree.commands();

    showing.set(false);
    let _ = tree.commands();
}

#[derive(Clone)]
struct Row(&'static str);

impl services_core::Provided for Row {
    type Kind = services_core::AsMembership;
}

#[derive(Clone)]
struct Locale(&'static str);

impl services_core::Provided for Locale {
    type Kind = services_core::AsContext;
}

/// What one box could read while it was built: the group it is a member of, and an ordinary context.
type Seen = (Option<&'static str>, Option<&'static str>);

fn reading(seen: &Rc<RefCell<Vec<Seen>>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    seen.borrow_mut().push((
        crate::use_membership::<Row>().map(|row| row.0),
        crate::use_context::<Locale>().map(|locale| locale.0),
    ));
    Ok(crate::layout_item::box_item(crate::Container::new(
        LayoutStyle::new(),
        vec![],
    )?))
}

#[test]
fn a_membership_reaches_a_member_but_not_the_overlay_it_opens_while_an_ordinary_context_reaches_both()
 {
    reset_layout_runtime();
    let member = Rc::new(RefCell::new(Vec::new()));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let overlays = Rc::new(RefCell::new(Vec::new()));
    let members = {
        let (member, opened, overlays) = (member.clone(), opened.clone(), overlays.clone());
        crate::Children::new(move || {
            let built = reading(&member)?;
            let overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![reading(&opened)?]))?;
            overlays.borrow_mut().push(overlay);
            Ok(vec![built])
        })
    };
    let group = crate::Children::new(move || members.build_with_membership(Row("toolbar")));

    group.build_with(Locale("en")).unwrap();

    assert_eq!(*member.borrow(), vec![(Some("toolbar"), Some("en"))]);
    assert_eq!(
        *opened.borrow(),
        vec![(None, Some("en"))],
        "the overlay's content is no member of the group its opener is in"
    );
}

/// A dismissable overlay takes the keyboard onto the first stop inside it, with no ring where the focus it takes over had none, closes on Escape, and gives the keyboard back as it goes.
#[test]
fn a_dismissable_overlay_takes_the_keyboard_in_and_gives_it_back() {
    use crate::{StyledContainer, focus};
    use std::cell::Cell;
    use std::rc::Rc;

    reset_layout_runtime();
    let behind = focus::next_id();
    focus::register_as(behind, focus::FocusKind::Widget);
    focus::request_from_pointer(behind);
    let asked = Rc::new(Cell::new(0u32));
    let counted = asked.clone();
    let scope = reactive_core::root_scope();
    let owner = scope.id();
    let inside = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {});
    let overlay = Overlay::dismissable(
        LayoutStyle::new(),
        move |_: crate::CloseRequest| counted.set(counted.get() + 1),
        Modality::Modal,
        PressAway::DismissesOnRelease,
        || Ok(vec![Box::new(inside)]),
    )
    .unwrap();
    drop(scope);

    let taken = focus::current().expect("the overlay took the keyboard");
    assert_ne!(taken, behind, "onto the stop inside it");
    assert!(!focus::is_focus_visible(taken), "as a press left it");
    crate::dismiss_top(crate::CloseCause::Escape);
    assert_eq!(asked.get(), 1, "Escape asks it to close");

    drop(overlay);
    reactive_core::dispose_owner(owner);
    assert_eq!(
        focus::current(),
        Some(behind),
        "and it gives the keyboard back"
    );
}

/// A modal overlay with nothing to focus, as one that only tells of a wait, still keeps the keyboard from the control behind it, which has it again once the overlay goes.
#[test]
fn a_modal_overlay_with_no_stop_takes_the_keyboard_from_what_it_covers() {
    use crate::focus;

    reset_layout_runtime();
    let covered = crate::StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {});
    let behind = covered.focus_id().expect("a stop");
    focus::request(behind);
    let (overlay, owned) = crate::OwnedBuild::run(|| {
        Overlay::dismissable(
            LayoutStyle::new(),
            |_: crate::CloseRequest| {},
            Modality::Modal,
            PressAway::DismissesOnRelease,
            || Ok(vec![]),
        )
        .unwrap()
    });
    assert_eq!(focus::current(), None);

    drop(overlay);
    drop(owned);
    reactive_core::batch(|| {});
    assert_eq!(focus::current(), Some(behind));
}

/// A box marked as where the keyboard starts is where a dismissable overlay hands it in, over a stop that reads before it, as a dialog's Close does.
#[test]
fn a_dismissable_overlay_hands_the_keyboard_in_where_a_box_marks_the_start() {
    use crate::{StyledContainer, focus};

    reset_layout_runtime();
    let stop = || {
        StyledContainer::new(
            LayoutStyle::new().width(50.0).height(20.0),
            |_r| renderer_core::RectStyle::default(),
            vec![],
        )
        .unwrap()
        .on_focus(|_| {})
    };
    let close = stop();
    let answer = stop();
    let close_id = close.focus_id();
    let answer_id = answer.focus_id();
    let body = StyledContainer::new(
        LayoutStyle::new(),
        |_r| renderer_core::RectStyle::default(),
        vec![Box::new(answer)],
    )
    .unwrap()
    .autofocus_fallback();
    let _overlay = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modal,
        PressAway::DismissesOnRelease,
        || Ok(vec![Box::new(close), Box::new(body)]),
    )
    .unwrap();

    assert_ne!(
        focus::current(),
        close_id,
        "not on the stop that reads first"
    );
    assert_eq!(
        focus::current(),
        answer_id,
        "but on the first one where it starts"
    );
}

fn plain_stop() -> crate::StyledContainer {
    crate::StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {})
}

fn dialog_around(children: Vec<Box<dyn crate::LayoutItem>>) -> crate::StyledContainer {
    crate::StyledContainer::new(
        LayoutStyle::new(),
        |_r| renderer_core::RectStyle::default(),
        children,
    )
    .unwrap()
    .takes_focus(crate::focus::Role::Dialog)
}

/// A box that takes focus is where a dismissable overlay hands the keyboard in when the box marking the start holds no stop, over a stop that reads before everything else, as a dialog's Close does; it is no stop itself, and Tab from it goes on to the first stop inside it.
#[test]
fn a_dismissable_overlay_hands_the_keyboard_to_the_box_that_takes_it_where_the_marked_start_holds_no_stop()
 {
    use crate::focus;

    reset_layout_runtime();
    let close = plain_stop();
    let close_id = close.focus_id();
    let words = crate::Container::new(LayoutStyle::new(), vec![])
        .unwrap()
        .autofocus_fallback();
    let dialog = dialog_around(vec![Box::new(close), Box::new(words)]);
    let dialog_id = dialog.focus_id();
    let _overlay = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modal,
        PressAway::DismissesOnRelease,
        || Ok(vec![Box::new(dialog)]),
    )
    .unwrap();

    assert_eq!(focus::current(), dialog_id, "the dialog holds the keyboard");
    assert!(
        focus::tab_order()
            .iter()
            .all(|stop| Some(stop.id) != dialog_id),
        "without being a stop"
    );
    focus::focus_next();
    assert_eq!(
        focus::current(),
        close_id,
        "and Tab goes on to the first stop inside it"
    );
}

/// Where the keyboard goes as a dismissable overlay marking no start opens around a dialog holding `stop`, beside the dialog's own id.
fn landing_with_no_marked_start(
    stop: Option<crate::StyledContainer>,
) -> (Option<crate::focus::FocusId>, Option<crate::focus::FocusId>) {
    let held = stop
        .into_iter()
        .map(|stop| Box::new(stop) as Box<dyn crate::LayoutItem>)
        .collect();
    let dialog = dialog_around(held);
    let dialog_id = dialog.focus_id();
    let _overlay = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modal,
        PressAway::DismissesOnRelease,
        || Ok(vec![Box::new(dialog)]),
    )
    .unwrap();
    (crate::focus::current(), dialog_id)
}

#[test]
fn where_nothing_marks_the_start_the_first_stop_wins_over_a_box_that_takes_focus() {
    reset_layout_runtime();
    let stop = plain_stop();
    let stop_id = stop.focus_id();
    let (landed, _) = landing_with_no_marked_start(Some(stop));
    assert_eq!(landed, stop_id);
}

#[test]
fn a_box_that_takes_focus_holds_the_keyboard_where_its_layer_holds_no_stop() {
    reset_layout_runtime();
    let (landed, dialog) = landing_with_no_marked_start(None);
    assert!(landed.is_some());
    assert_eq!(landed, dialog);
}

/// A stop inside a box marked as where the keyboard starts is taken over a box that takes focus around it.
#[test]
fn a_marked_start_wins_over_a_box_that_takes_focus() {
    use crate::focus;

    reset_layout_runtime();
    let answer = plain_stop();
    let answer_id = answer.focus_id();
    let body = crate::StyledContainer::new(
        LayoutStyle::new(),
        |_r| renderer_core::RectStyle::default(),
        vec![Box::new(answer)],
    )
    .unwrap()
    .autofocus_fallback();
    let dialog = dialog_around(vec![Box::new(plain_stop()), Box::new(body)]);
    let _overlay = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modal,
        PressAway::DismissesOnRelease,
        || Ok(vec![Box::new(dialog)]),
    )
    .unwrap();

    assert_eq!(focus::current(), answer_id);
}

/// Shift+Tab from a box that takes focus, with nothing before it in the modal it opened, wraps to the last stop of that modal.
#[test]
fn shift_tab_from_a_box_that_takes_focus_wraps_to_the_last_stop_of_its_modal() {
    use crate::focus;

    reset_layout_runtime();
    let _behind = plain_stop();
    let first = plain_stop();
    let last = plain_stop();
    let last_id = last.focus_id();
    let dialog = dialog_around(vec![Box::new(first), Box::new(last)]).autofocus(|| true);
    let dialog_id = dialog.focus_id();
    let _overlay = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modal,
        PressAway::DismissesOnRelease,
        || Ok(vec![Box::new(dialog)]),
    )
    .unwrap();
    assert_eq!(focus::current(), dialog_id);

    focus::focus_previous();
    assert_eq!(focus::current(), last_id);
}

/// A dismissable overlay up before anyone used the keyboard, as one built open is, takes the keyboard without a ring.
#[test]
fn a_dismissable_overlay_up_before_any_key_shows_no_ring() {
    use crate::{StyledContainer, focus};

    reset_layout_runtime();
    let inside = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {});
    let _overlay = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modal,
        PressAway::DismissesOnRelease,
        || Ok(vec![Box::new(inside)]),
    )
    .unwrap();

    let taken = focus::current().expect("the overlay took the keyboard");
    assert!(!focus::is_focus_visible(taken));
}

/// A press away from what a dismissable overlay holds asks it to close when the press dismisses it; when the press is held the overlay stays, still holding the keyboard, and Escape alone asks it to close.
#[test]
fn a_press_away_closes_a_dismissable_overlay_only_when_it_dismisses_it() {
    use crate::{StyledContainer, WindowRoot, focus, relayout_if_dirty};
    use std::cell::Cell;
    use std::rc::Rc;

    for (press_away, closed_by_the_press) in
        [(PressAway::DismissesOnRelease, 1), (PressAway::Holds, 0)]
    {
        reset_layout_runtime();
        focus::clear();
        let asked = Rc::new(Cell::new(0u32));
        let counted = asked.clone();
        let ((mut tree, inside_id), _built) = OwnedBuild::run(|| {
            let inside = StyledContainer::new(
                LayoutStyle::new().width(50.0).height(20.0),
                |_r| renderer_core::RectStyle::default(),
                vec![],
            )
            .unwrap()
            .on_focus(|_| {});
            let inside_id = inside.focus_id();
            let overlay = Overlay::dismissable(
                LayoutStyle::column()
                    .align(layout_core::AlignItems::CENTER)
                    .justify(layout_core::JustifyContent::CENTER),
                move |_: crate::CloseRequest| counted.set(counted.get() + 1),
                Modality::Modal,
                press_away,
                || Ok(vec![Box::new(inside)]),
            )
            .unwrap();
            let page = Container::new(
                LayoutStyle::new().flex_column().grow(1.0),
                vec![Box::new(overlay)],
            )
            .unwrap();
            crate::set_surface_size(geometry_core::Size::new(400.0, 300.0));
            (
                ComponentList::new(WindowRoot::new(Box::new(page))),
                inside_id,
            )
        });
        tree.on_event(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        relayout_if_dirty();
        assert_eq!(focus::current(), inside_id, "{press_away:?}");

        route(&mut tree, &press(5.0, 5.0));
        route(&mut tree, &release(5.0, 5.0));
        assert_eq!(asked.get(), closed_by_the_press, "{press_away:?}");
        if press_away == PressAway::Holds {
            assert_eq!(focus::current(), inside_id, "the keyboard stays inside");
        }

        crate::dismiss_top(crate::CloseCause::Escape);
        assert_eq!(
            asked.get(),
            closed_by_the_press + 1,
            "Escape asks it to close: {press_away:?}"
        );
    }
}

/// A hint drawn over a control it was not raised for, as a tooltip bubble can be, covers that control rather than names it.
#[test]
fn a_click_through_layer_drawn_over_a_page_control_does_not_lend_it_its_words() {
    use renderer_core::{Color, RectStyle, Role, TextStyle};

    use crate::layout_item::box_item;
    use crate::{Container, StyledContainer, Text, WindowRoot, focus, relayout_if_dirty};

    let words = |caption: &'static str| {
        Text::new(
            move || caption.to_string(),
            LayoutStyle::new().height(20.0),
            || TextStyle::new(12.0, Color::BLACK),
        )
        .unwrap()
    };
    reset_layout_runtime();
    focus::clear();
    let search = StyledContainer::new(
        LayoutStyle::new().width(300.0).pad(5.0),
        |_| RectStyle::default(),
        vec![box_item(words("Search"))],
    )
    .unwrap()
    .stop(Role::Button);
    let bubble = Overlay::click_through(LayoutStyle::new(), || {
        Ok(vec![box_item(words("Saved a minute ago"))])
    })
    .unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(search), box_item(bubble)],
    )
    .unwrap();
    crate::set_surface_size(geometry_core::Size::new(400.0, 300.0));
    let mut tree = ComponentList::new(WindowRoot::new(Box::new(root)));
    tree.on_event(&Event::WindowResized {
        width: 400,
        height: 300,
    });
    relayout_if_dirty();

    let buttons: Vec<String> = crate::accessibility::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::Button)
        .map(|node| node.name)
        .collect();
    assert_eq!(buttons, ["Search"]);
}

/// A panel goes with its anchor as the anchor scrolls out of the area it is in, a step for a step, and stops at the surface's edge rather than leap elsewhere.
#[test]
fn a_panel_never_leaps_as_its_anchor_scrolls_out_of_view() {
    use crate::{LayoutScrollArea, StyledContainer, box_item, relayout_if_dirty};

    reset_layout_runtime();
    let trigger = Container::new(LayoutStyle::new().width(80.0).height(30.0), vec![]).unwrap();
    let node = trigger.layout_node();
    let spacer =
        |height: f32| box_item(Container::new(LayoutStyle::new().height(height), vec![]).unwrap());
    let mut viewport = None;
    let area = LayoutScrollArea::new_with(LayoutStyle::new().width(400.0).height(200.0), |view| {
        viewport = Some(view);
        let column = vec![spacer(150.0), box_item(trigger), spacer(1000.0)];
        Ok(box_item(Container::column(column).unwrap()))
    })
    .unwrap();
    let viewport = viewport.expect("the content was built");
    let panel = StyledContainer::new(
        LayoutStyle::new().width(120.0).height(60.0),
        |_r| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap();
    let panel_node = panel.layout_node();
    let overlay = Overlay::click_through(LayoutStyle::new(), || {
        Ok(vec![Box::new(anchored_below(node, panel))])
    })
    .unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        vec![box_item(area), box_item(overlay)],
    )
    .unwrap();
    lay_out_window(root.layout_node());
    let tree = ComponentList::new(root);
    let top = || {
        for _ in 0..2 {
            relayout_if_dirty();
            let _ = tree.commands();
        }
        crate::visible_rect(panel_node)
            .expect("the panel is drawn")
            .y
    };
    let mut before = top();
    assert_eq!(before, 180.0 + GAP);
    for step in 1..=60 {
        viewport.scroll_to(0.0, step as f32 * 10.0);
        let now = top();
        assert!(
            (0.0..=10.0).contains(&(before - now)),
            "scrolled to {}: {before} to {now}",
            step * 10
        );
        before = now;
    }
    assert!((0.0..30.0).contains(&before), "held at the edge: {before}");
}

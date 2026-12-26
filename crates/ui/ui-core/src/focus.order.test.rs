use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Delivery, Event, Key, ModifiersState, NamedKey};
use renderer_core::RectStyle;

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::LayoutScrollArea;
use crate::styled_container::StyledContainer;

fn control(height: f32) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(80.0).height(height),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
}

fn block(height: f32) -> Box<dyn LayoutItem> {
    box_item(Container::new(LayoutStyle::new().width(80.0).height(height), vec![]).unwrap())
}

fn scroll(height: f32, content: Vec<Box<dyn LayoutItem>>) -> LayoutScrollArea {
    let content = Container::new(LayoutStyle::new().flex_column(), content).unwrap();
    LayoutScrollArea::new(
        LayoutStyle::new().width(200.0).height(height),
        box_item(content),
    )
    .unwrap()
}

fn page(children: Vec<Box<dyn LayoutItem>>) -> Container {
    let page = Container::new(LayoutStyle::new().flex_column(), children).unwrap();
    compute_layout(
        page.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(800.0),
    )
    .unwrap();
    page
}

fn walk(steps: usize) -> Vec<Option<FocusId>> {
    clear();
    (0..steps)
        .map(|_| {
            focus_next();
            current()
        })
        .collect()
}

fn press(key: NamedKey) -> Event {
    Event::KeyPressed {
        key: Key::Named(key),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

/// Tab follows the page, not the order its parts were built in: a list built before the search field drawn above it — as a sidebar built from its body up does — is still reached after the field.
#[test]
fn tab_walks_the_controls_in_document_order_whatever_order_they_were_built_in() {
    reset_layout_runtime();
    clear();
    let list = control(30.0);
    let field = control(30.0);
    let (list_id, field_id) = (list.focus_id(), field.focus_id());
    let _page = page(vec![box_item(field), box_item(list)]);

    assert_eq!(walk(3), vec![field_id, list_id, field_id]);
}

/// A scroll's content has no parent link to the scroll, so it has no place in the page by layout alone: it reads where the scroll that shows it is declared.
#[test]
fn a_control_in_a_scroll_area_is_reached_where_the_scroll_area_stands() {
    reset_layout_runtime();
    clear();
    let inner = control(30.0);
    let inner_id = inner.focus_id();
    let area = scroll(100.0, vec![box_item(inner)]);
    let (before, after) = (control(30.0), control(30.0));
    let (before_id, after_id) = (before.focus_id(), after.focus_id());
    let _page = page(vec![box_item(before), box_item(area), box_item(after)]);

    assert_eq!(walk(3), vec![before_id, inner_id, after_id]);
}

/// A region the keyboard can only scroll — text and nothing to focus — is a stop of its own, or no key could ever move it.
#[test]
fn a_scroll_area_holding_only_text_is_a_stop_and_its_keys_scroll_it() {
    reset_layout_runtime();
    clear();
    let area = scroll(100.0, vec![block(1000.0)]);
    let content = area.content_node();
    let (before, after) = (control(30.0), control(30.0));
    let (before_id, after_id) = (before.focus_id(), after.focus_id());
    let mut tree = ui_tree::ComponentList::new(page(vec![
        box_item(before),
        box_item(area),
        box_item(after),
    ]));

    let stops = walk(3);
    assert_eq!(stops[0], before_id);
    assert_eq!(stops[2], after_id);
    let area_id = stops[1].expect("the scroll area is a stop between them");
    assert!(
        exposed()
            .iter()
            .any(|e| e.id == area_id && e.role == Role::ScrollArea),
        "and a reader is told what holds focus"
    );

    let viewports = crate::scroll_viewports::enclosing_scroll_viewport(content)
        .expect("the content has a viewport");
    let ringed = |tree: &ui_tree::ComponentList| {
        let view = viewports.rect().peek();
        tree.commands().iter().any(|command| {
            matches!(command, renderer_core::DrawCommand::Rect { rect, style } if *rect == view && style.border.is_some())
        })
    };
    assert!(!ringed(&tree));
    request(area_id);
    assert!(
        ringed(&tree),
        "the keyboard reached it, so it shows where the keys go"
    );
    tree.on_event(&press(NamedKey::ArrowDown));
    let line = platform_core::ScrollDelta::Lines { x: 0.0, y: 1.0 }
        .pixels()
        .1;
    assert_eq!(viewports.peek_offset().1, line, "an arrow scrolls a line");
    tree.on_event(&press(NamedKey::End));
    assert_eq!(viewports.peek_offset().1, 900.0, "End goes to the bottom");
    tree.on_event(&press(NamedKey::PageUp));
    assert_eq!(
        viewports.peek_offset().1,
        900.0 - (100.0 - line),
        "a page is the view less a line"
    );
    tree.on_event(&press(NamedKey::Home));
    assert_eq!(viewports.peek_offset().1, 0.0);
    clear();
}

/// A region that holds controls is scrolled by moving through them, so it adds no stop of its own between the field above it and its first control.
#[test]
fn a_scroll_area_holding_controls_adds_no_stop() {
    reset_layout_runtime();
    clear();
    let inner = control(30.0);
    let inner_id = inner.focus_id();
    let area = scroll(100.0, vec![block(1000.0), box_item(inner)]);
    let field = control(30.0);
    let field_id = field.focus_id();
    let _page = page(vec![box_item(field), box_item(area)]);

    assert_eq!(walk(3), vec![field_id, inner_id, field_id]);
    assert!(
        exposed().iter().all(|e| e.role != Role::ScrollArea),
        "nor is it announced as a control"
    );
}

/// What fits has nothing to scroll.
#[test]
fn a_scroll_area_whose_content_fits_is_no_stop() {
    reset_layout_runtime();
    clear();
    let area = scroll(100.0, vec![block(40.0)]);
    let field = control(30.0);
    let field_id = field.focus_id();
    let _page = page(vec![box_item(field), box_item(area)]);

    assert_eq!(walk(2), vec![field_id, field_id]);
}

/// The page's own scroll is the window's: it scrolls with nothing focused, and a stop for it would be a stop for the whole window.
#[test]
fn the_page_scroll_is_no_stop() {
    reset_layout_runtime();
    clear();
    let mut page = crate::ScrollPage::new(block(2000.0)).unwrap();
    page.relayout(400.0, 800.0);

    assert_eq!(walk(1), vec![None]);
}

fn opened_at(commands: &[renderer_core::DrawCommand], node: NodeId) -> usize {
    let id = renderer_core::ElementId(node.into());
    commands
        .iter()
        .position(|command| {
            matches!(command, renderer_core::DrawCommand::PushElement { element } if element.id == id)
        })
        .expect("the box is in the frame")
}

/// A layer fixed over the page is drawn after all of it and read where it was declared: the tab order is the document's, whatever order the frame draws in.
#[test]
fn the_tab_order_is_the_documents_and_not_the_frames() {
    reset_layout_runtime();
    clear();
    crate::context::set_surface_size(geometry_core::Size::new(400.0, 800.0));
    let inside = control(30.0);
    let (inside_id, inside_node) = (inside.focus_id(), inside.layout_node());
    let layer = crate::FixedLayer::new(LayoutStyle::new(), || Ok(vec![box_item(inside)])).unwrap();
    let (before, after) = (control(30.0), control(30.0));
    let (before_id, after_id) = (before.focus_id(), after.focus_id());
    let (before_node, after_node) = (before.layout_node(), after.layout_node());
    let root = ui_tree::SegmentRoot::mount(page(vec![
        box_item(before),
        box_item(layer),
        box_item(after),
    ]));
    crate::context::relayout_if_dirty();

    let commands = root.commands();
    assert!(opened_at(&commands, before_node) < opened_at(&commands, after_node));
    assert!(
        opened_at(&commands, after_node) < opened_at(&commands, inside_node),
        "the layer is drawn over the page"
    );
    let order = tab_order();
    let ids: Vec<Option<FocusId>> = order.iter().map(|stop| Some(stop.id)).collect();
    assert_eq!(ids, vec![before_id, inside_id, after_id]);
    let nodes: Vec<Option<NodeId>> = order.iter().map(|stop| stop.node).collect();
    assert_eq!(
        nodes,
        vec![Some(before_node), Some(inside_node), Some(after_node)]
    );
    assert!(order.iter().all(|stop| stop.role == Role::Button));
    assert_eq!(
        walk(3),
        vec![before_id, inside_id, after_id],
        "and it is the order Tab walks"
    );
}

/// What Tab cannot reach is not in the order: a region kept mounted while it is not showing takes its stops with it.
#[test]
fn the_tab_order_leaves_out_what_tab_cannot_reach() {
    reset_layout_runtime();
    clear();
    let hidden = control(30.0);
    let shown = control(30.0);
    let shown_id = shown.focus_id();
    let region = Container::new(LayoutStyle::new(), vec![box_item(hidden)]).unwrap();
    let scope = register_scope(region.layout_node(), || false, Walked::InPlace);
    let _page = page(vec![box_item(region), box_item(shown)]);

    let ids: Vec<Option<FocusId>> = tab_order().iter().map(|stop| Some(stop.id)).collect();
    assert_eq!(ids, vec![shown_id]);
    unregister_scope(scope);
}

/// A dropdown's trigger sits outside the panel that traps focus, and a reader still has to hear that it is expanded.
#[test]
fn the_control_a_modal_was_opened_from_is_still_exposed_but_is_not_a_tab_stop() {
    reset_layout_runtime();
    clear();
    let trigger = control(30.0);
    let (trigger_id, trigger_node) = (trigger.focus_id(), trigger.layout_node());
    let other = control(30.0);
    let other_id = other.focus_id();
    let inside = control(30.0);
    let inside_id = inside.focus_id();
    let panel = Container::new(LayoutStyle::new(), vec![box_item(inside)]).unwrap();
    let panel_node = panel.layout_node();
    let _page = page(vec![box_item(trigger), box_item(other), box_item(panel)]);
    let scope = register_scope(panel_node, || true, Walked::Trapped);

    let ids = |controls: Vec<Exposed>| controls.into_iter().map(|e| Some(e.id)).collect::<Vec<_>>();
    assert_eq!(ids(exposed()), vec![inside_id], "a modal hides the page");

    set_scope_owner(scope, Some(trigger_node));
    assert_eq!(
        ids(exposed()),
        vec![trigger_id, inside_id],
        "the owner stays, and nothing else outside does"
    );
    assert!(!ids(exposed()).contains(&other_id));
    assert_eq!(walk(2), vec![inside_id, inside_id], "Tab stays inside");
    unregister_scope(scope);
    clear();
}

/// A box entered from the control around it, as a grid's cell holding a field is, keeps its controls out of the tab order while the keyboard is outside it; entering hands the keyboard to its first control, Tab then walks them in place and goes on past the last, and a field handing the keyboard back runs what leaves the box.
#[test]
fn the_controls_of_a_box_entered_from_around_it_are_stops_only_once_the_keyboard_is_inside() {
    reset_layout_runtime();
    clear();
    let (before, first, second, after) =
        (control(30.0), control(30.0), control(30.0), control(30.0));
    let [before_id, first_id, second_id, after_id] =
        [&before, &first, &second, &after].map(|control| control.focus_id().expect("a control"));
    let left = Rc::new(std::cell::Cell::new(0));
    let cell = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_| RectStyle::default(),
        vec![box_item(first), box_item(second)],
    )
    .unwrap()
    .on_leave({
        let left = Rc::clone(&left);
        move || {
            left.set(left.get() + 1);
            request(before_id);
        }
    });
    let cell_node = cell.layout_node();
    let _page = page(vec![box_item(before), box_item(cell), box_item(after)]);

    assert_eq!(
        walk(3),
        vec![Some(before_id), Some(after_id), Some(before_id)],
        "Tab passes the box by"
    );
    assert!(!focusable(first_id).tab_stop);
    assert_eq!(entry_of(cell_node), Some(first_id));

    assert!(enter(cell_node));
    assert_eq!(
        current(),
        Some(first_id),
        "entering reaches its first control"
    );
    assert!(
        focusable(second_id).tab_stop,
        "inside, its controls are stops"
    );
    focus_next();
    assert_eq!(current(), Some(second_id));
    focus_next();
    assert_eq!(current(), Some(after_id), "Tab goes on past the last");

    assert!(enter(cell_node));
    hand_back(first_id);
    assert_eq!(left.get(), 1, "handing the keyboard back leaves the box");
    assert_eq!(current(), Some(before_id));
    clear();
}

use std::rc::Rc;

use telar::testing::route;
use telar::testing::{hold, key_with, moved, named, press, release};
use telar::{ComponentList, Direction, DrawCommand, Event, Rect, focus, relayout_if_dirty};

use telar::{
    Accessible, Axis, Color, Container, Key, LayoutItem, LayoutStyle, NamedKey, RectStyle, Role,
    RwSignal, ShapeStyle, Size, box_item, signal,
};

use crate::layout::resizable::resizable::{ResizableProps, ResizeEdges, resizable};
use crate::layout::resizable::resize_handle::{
    ResizableTokens, ResizeEdge, ResizeGrowth, ResizeHandleProps, SizeEdit, resize_handle,
};

const WIDTH: f32 = 800.0;
const HEIGHT: f32 = 600.0;

fn fresh() {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    focus::clear();
}

fn mount(props: ResizableProps) -> telar::testing::Scoped<ComponentList> {
    fresh();
    telar::testing::scoped(|| tree(resizable(props).unwrap()))
}

fn tree(item: Box<dyn LayoutItem>) -> ComponentList {
    telar::testing::lay_out(item.layout_node(), WIDTH, HEIGHT);
    let tree = ComponentList::new(item);
    let _ = tree.commands();
    tree
}

fn send(tree: &mut ComponentList, event: Event) {
    route(tree, &event);
    relayout_if_dirty();
    let _ = tree.commands();
}

fn bound(size: RwSignal<Size>) -> ResizableProps {
    ResizableProps::props().content_size(size).build()
}

fn splitter(orientation: Axis) -> focus::Exposed {
    focus::exposed()
        .into_iter()
        .find(|e| e.role == Role::Splitter && e.orientation == Some(orientation))
        .unwrap_or_else(|| panic!("a {orientation:?} splitter is exposed"))
}

fn width_handle() -> Rect {
    telar::layout_signal(splitter(Axis::Vertical).node)
        .unwrap()
        .get()
}

fn height_handle() -> Rect {
    telar::layout_signal(splitter(Axis::Horizontal).node)
        .unwrap()
        .get()
}

fn center(rect: Rect) -> (f64, f64) {
    (
        (rect.x + rect.width / 2.0) as f64,
        (rect.y + rect.height / 2.0) as f64,
    )
}

/// The corner the two edges meet at: the end handle's last stretch, past the content's bottom.
fn corner() -> (f64, f64) {
    let end = width_handle();
    center(Rect::new(
        end.x,
        end.y + end.height - end.width,
        end.width,
        end.width,
    ))
}

fn drag(tree: &mut ComponentList, from: (f64, f64), by: (f64, f64)) {
    let to = (from.0 + by.0, from.1 + by.1);
    for event in [
        press(from.0, from.1),
        moved(to.0, to.1),
        release(to.0, to.1),
    ] {
        send(tree, event);
    }
}

fn key(tree: &mut ComponentList, key: NamedKey) {
    send(tree, named(key));
}

#[test]
fn the_content_takes_the_bound_size_and_each_edge_reports_its_side() {
    let size = signal(Size::new(300.0, 200.0));
    let _tree = mount(
        ResizableProps::props()
            .content_size(size)
            .min(Size::new(100.0, 50.0))
            .max(Size::new(500.0, 400.0))
            .build(),
    );
    let width = splitter(Axis::Vertical)
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .unwrap();
    let height = splitter(Axis::Horizontal)
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .unwrap();
    assert_eq!(
        (width.now(), width.min(), width.max()),
        (300.0, 100.0, 500.0)
    );
    assert_eq!(
        (height.now(), height.min(), height.max()),
        (200.0, 50.0, 400.0)
    );
    assert_eq!(width_handle().x, 300.0);
    assert_eq!(height_handle().y, 200.0);
}

#[test]
fn an_unbound_resizable_starts_at_its_default_size() {
    let _tree = mount(ResizableProps::props().build());
    assert_eq!(
        splitter(Axis::Vertical)
            .value
            .as_ref()
            .and_then(telar::Value::reading)
            .unwrap()
            .now(),
        240.0
    );
    assert_eq!(
        splitter(Axis::Horizontal)
            .value
            .as_ref()
            .and_then(telar::Value::reading)
            .unwrap()
            .now(),
        160.0
    );
}

#[test]
fn each_edge_resizes_its_own_side_by_the_distance_dragged() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(bound(size));
    drag(&mut tree, center(width_handle()), (50.0, 40.0));
    assert_eq!(size.get(), Size::new(350.0, 200.0));
    drag(&mut tree, center(height_handle()), (25.0, -30.0));
    assert_eq!(size.get(), Size::new(350.0, 170.0));
}

#[test]
fn the_corner_resizes_both_sides_and_is_not_focusable() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(bound(size));
    drag(&mut tree, corner(), (40.0, 30.0));
    assert_eq!(size.get(), Size::new(340.0, 230.0));
    let focusable = focus::exposed()
        .iter()
        .filter(|e| e.role == Role::Splitter)
        .count();
    assert_eq!(
        focusable, 2,
        "the two edges are the splitters, the corner no third"
    );
}

#[test]
fn a_centered_resizable_grows_by_twice_the_travel() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(
        ResizableProps::props()
            .content_size(size)
            .growth(ResizeGrowth::Centered)
            .build(),
    );
    drag(&mut tree, corner(), (20.0, 10.0));
    assert_eq!(size.get(), Size::new(340.0, 220.0));
}

#[test]
fn a_press_that_never_travels_leaves_the_size_alone() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(bound(size));
    let (x, y) = center(width_handle());
    for event in [press(x, y), moved(x + 1.0, y), release(x + 1.0, y)] {
        send(&mut tree, event);
    }
    assert_eq!(size.get(), Size::new(300.0, 200.0));
}

#[test]
fn a_drag_keeps_to_the_limits_and_the_room() {
    let size = signal(Size::new(300.0, 200.0));
    let room = signal(Size::new(360.0, 1000.0));
    let mut tree = mount(
        ResizableProps::props()
            .content_size(size)
            .min(Size::new(100.0, 80.0))
            .max(Size::new(f32::INFINITY, 260.0))
            .room(room)
            .build(),
    );
    drag(&mut tree, corner(), (500.0, 500.0));
    assert_eq!(size.get(), Size::new(360.0, 260.0));
    drag(&mut tree, corner(), (-900.0, -900.0));
    assert_eq!(size.get(), Size::new(100.0, 80.0));

    room.set(Size::new(50.0, 50.0));
    drag(&mut tree, corner(), (40.0, 40.0));
    assert_eq!(
        size.get(),
        Size::new(100.0, 80.0),
        "a room smaller than the minimum never shrinks the content past it"
    );
}

#[test]
fn escape_during_a_drag_restores_the_size() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(bound(size));
    let (x, y) = corner();
    send(&mut tree, press(x, y));
    send(&mut tree, moved(x + 40.0, y + 20.0));
    assert_eq!(size.get(), Size::new(340.0, 220.0));
    send(&mut tree, named(NamedKey::Escape));
    assert_eq!(size.get(), Size::new(300.0, 200.0));
}

#[test]
fn arrows_step_the_focused_edge_and_shift_steps_further() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(
        ResizableProps::props()
            .content_size(size)
            .step(10.0)
            .build(),
    );
    focus::request(splitter(Axis::Vertical).id);
    key(&mut tree, NamedKey::ArrowRight);
    assert_eq!(size.get(), Size::new(310.0, 200.0));
    key(&mut tree, NamedKey::ArrowDown);
    assert_eq!(
        size.get(),
        Size::new(310.0, 200.0),
        "the width edge leaves the height alone"
    );

    focus::request(splitter(Axis::Horizontal).id);
    key(&mut tree, NamedKey::ArrowUp);
    assert_eq!(size.get(), Size::new(310.0, 190.0));
    send(
        &mut tree,
        key_with(Key::Named(NamedKey::ArrowDown), hold(true, false)),
    );
    assert_eq!(
        size.get(),
        Size::new(310.0, 190.0 + 10.0 * telar::COARSE_STEP)
    );
}

#[test]
fn home_and_end_take_the_focused_edge_to_its_limits() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(
        ResizableProps::props()
            .content_size(size)
            .min(Size::new(120.0, 90.0))
            .max(Size::new(400.0, f32::INFINITY))
            .build(),
    );
    focus::request(splitter(Axis::Vertical).id);
    key(&mut tree, NamedKey::End);
    assert_eq!(size.get(), Size::new(400.0, 200.0));
    key(&mut tree, NamedKey::Home);
    assert_eq!(size.get(), Size::new(120.0, 200.0));

    focus::request(splitter(Axis::Horizontal).id);
    key(&mut tree, NamedKey::End);
    assert_eq!(
        size.get(),
        Size::new(120.0, 200.0),
        "an unbounded side has no end to go to"
    );
    key(&mut tree, NamedKey::Home);
    assert_eq!(size.get(), Size::new(120.0, 90.0));
}

#[test]
fn right_to_left_puts_the_width_edge_on_the_left_and_mirrors_it() {
    telar::set_direction(Direction::Rtl);
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(
        ResizableProps::props()
            .content_size(size)
            .step(10.0)
            .build(),
    );
    assert!(
        width_handle().x + width_handle().width <= height_handle().x,
        "the width edge sits at the inline end, left of the content the height edge spans"
    );
    focus::request(splitter(Axis::Vertical).id);
    key(&mut tree, NamedKey::ArrowLeft);
    assert_eq!(size.get(), Size::new(310.0, 200.0));
    drag(&mut tree, center(width_handle()), (-30.0, 0.0));
    assert_eq!(size.get(), Size::new(340.0, 200.0));
    telar::set_direction(Direction::Ltr);
}

/// Inside a box that reads left to right, a right-to-left surface leaves the width edge on the right, and Right and a drag rightward widen it.
#[test]
fn a_box_reading_left_to_right_keeps_the_width_edge_on_the_right() {
    telar::set_direction(Direction::Rtl);
    let size = signal(Size::new(300.0, 200.0));
    fresh();
    let mut tree = telar::testing::scoped(|| {
        let island = Container::new(
            LayoutStyle::new(),
            vec![
                resizable(
                    ResizableProps::props()
                        .content_size(size)
                        .step(10.0)
                        .build(),
                )
                .unwrap(),
            ],
        )
        .unwrap()
        .dir(Direction::Ltr);
        tree(box_item(island))
    });
    assert!(
        height_handle().x + height_handle().width <= width_handle().x,
        "the width edge sits right of the content the height edge spans"
    );
    focus::request(splitter(Axis::Vertical).id);
    key(&mut tree, NamedKey::ArrowRight);
    assert_eq!(size.get(), Size::new(310.0, 200.0));
    drag(&mut tree, center(width_handle()), (30.0, 0.0));
    assert_eq!(size.get(), Size::new(340.0, 200.0));
    telar::set_direction(Direction::Ltr);
}

#[test]
fn one_edge_draws_one_splitter_and_no_corner() {
    let size = signal(Size::new(300.0, 200.0));
    let bottom = mount(
        ResizableProps::props()
            .content_size(size)
            .edges(ResizeEdges::Bottom)
            .build(),
    );
    let splitters: Vec<_> = focus::exposed()
        .into_iter()
        .filter(|e| e.role == Role::Splitter)
        .collect();
    assert_eq!(splitters.len(), 1);
    assert_eq!(splitters[0].orientation, Some(Axis::Horizontal));
    assert_eq!(height_handle().width, 300.0);
    drop(bottom);

    let _tree = mount(
        ResizableProps::props()
            .content_size(size)
            .edges(ResizeEdges::End)
            .build(),
    );
    assert_eq!(
        splitter(Axis::Vertical)
            .value
            .as_ref()
            .and_then(telar::Value::reading)
            .unwrap()
            .now(),
        300.0
    );
    assert_eq!(width_handle().height, 200.0);
}

#[test]
fn the_edges_are_named_by_their_side_unless_told_otherwise() {
    telar::set_locale(telar::locale_tag!("en"));
    let names = |props: ResizableProps| {
        let tree = mount(props);
        let mut names: Vec<String> = telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::Splitter)
            .map(|node| node.name)
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        names(ResizableProps::props().build()),
        ["Resize height", "Resize width"]
    );
    assert_eq!(
        names(
            ResizableProps::props()
                .width_label("Panel width")
                .height_label("Panel height")
                .build()
        ),
        ["Panel height", "Panel width"]
    );
}

fn lone_handle<T: Clone + PartialEq + 'static>(props: ResizeHandleProps<T>) -> ComponentList {
    fresh();
    let handle = resize_handle(props).unwrap();
    let row = Container::new(LayoutStyle::row().height(80.0), vec![handle]).unwrap();
    tree(box_item(row))
}

#[test]
fn a_lone_handle_writes_sizes_within_its_limits_at_its_scale() {
    let asked: RwSignal<Option<Size>> = signal(None);
    let mut tree = lone_handle(
        ResizeHandleProps::props()
            .content_size(Size::new(100.0, 80.0))
            .edits(SizeEdit::new(asked, |asked: &mut Option<Size>, size| {
                *asked = Some(size)
            }))
            .min(Size::new(60.0, 60.0))
            .max(Size::new(120.0, 120.0))
            .scale(2.0)
            .build(),
    );
    drag(&mut tree, center(width_handle()), (30.0, 0.0));
    assert_eq!(asked.get(), Some(Size::new(115.0, 80.0)));
    drag(&mut tree, center(width_handle()), (300.0, 0.0));
    assert_eq!(asked.get(), Some(Size::new(120.0, 80.0)));
    drag(&mut tree, center(width_handle()), (-300.0, 0.0));
    assert_eq!(asked.get(), Some(Size::new(60.0, 80.0)));
}

/// Moves the handle on the start edge of a content read in `direction` away from it by 30 px, `out` across, then a step with the key `wider`.
fn widens_from_its_start(direction: Direction, out: f64, wider: NamedKey) {
    telar::set_direction(direction);
    let size = signal(Size::new(100.0, 80.0));
    let mut tree = lone_handle(
        ResizeHandleProps::props()
            .edge(ResizeEdge::Start)
            .content_size(size)
            .edits(SizeEdit::new(size, |size: &mut Size, asked| *size = asked))
            .build(),
    );
    drag(&mut tree, center(width_handle()), (out, 0.0));
    assert_eq!(size.peek(), Size::new(130.0, 80.0));
    focus::request(splitter(Axis::Vertical).id);
    key(&mut tree, wider);
    assert_eq!(size.peek(), Size::new(146.0, 80.0));
    telar::set_direction(Direction::Ltr);
}

#[test]
fn a_handle_on_the_start_edge_widens_the_content_away_from_its_end() {
    widens_from_its_start(Direction::Ltr, -30.0, NamedKey::ArrowLeft);
}

#[test]
fn right_to_left_a_handle_on_the_start_edge_widens_the_content_to_the_right() {
    widens_from_its_start(Direction::Rtl, 30.0, NamedKey::ArrowRight);
}

#[derive(Clone, Debug, PartialEq)]
struct Frame {
    size: Size,
    preset: &'static str,
}

/// A drag writes into the whole value the caller keeps, and Escape puts all of it back, what the size went into along with the size.
#[test]
fn a_canceled_drag_on_a_lone_handle_puts_back_the_whole_value_it_wrote_into() {
    let before = Frame {
        size: Size::new(100.0, 80.0),
        preset: "Phone",
    };
    let frame = signal(before.clone());
    let mut tree = lone_handle(
        ResizeHandleProps::props()
            .content_size(Size::new(100.0, 80.0))
            .edits(SizeEdit::new(frame, |frame: &mut Frame, size| {
                frame.size = size;
                frame.preset = "Custom";
            }))
            .build(),
    );
    let (x, y) = center(width_handle());
    send(&mut tree, press(x, y));
    send(&mut tree, moved(x + 40.0, y));
    assert_eq!(
        frame.get(),
        Frame {
            size: Size::new(140.0, 80.0),
            preset: "Custom"
        }
    );
    send(&mut tree, named(NamedKey::Escape));
    assert_eq!(frame.get(), before);
}

struct Foldable {
    size: RwSignal<Size>,
    folded: RwSignal<bool>,
    dragging: RwSignal<bool>,
    tree: ComponentList,
}

/// A handle on content 200 wide, 100 at the least, that folds down to 40.
fn foldable() -> Foldable {
    let (size, folded) = (signal(Size::new(200.0, 80.0)), signal(false));
    let dragging = signal(false);
    let tree = lone_handle(
        ResizeHandleProps::props()
            .content_size(size)
            .edits(SizeEdit::new(size, |size: &mut Size, to| *size = to))
            .min(Size::new(100.0, 0.0))
            .collapsed(folded)
            .collapsed_size(40.0)
            .track_dragging(dragging)
            .build(),
    );
    Foldable {
        size,
        folded,
        dragging,
        tree,
    }
}

impl Foldable {
    fn width(&self) -> f32 {
        self.size.get().width
    }
}

#[test]
fn a_press_or_enter_on_a_handle_folds_its_content_and_unfolds_it_as_wide() {
    let mut content = foldable();
    let (x, y) = center(width_handle());
    for folded in [true, false] {
        send(&mut content.tree, press(x, y));
        send(&mut content.tree, release(x, y));
        assert_eq!((content.folded.get(), content.width()), (folded, 200.0));
    }
    key(&mut content.tree, NamedKey::Enter);
    assert!(content.folded.get());
    key(&mut content.tree, NamedKey::ArrowRight);
    assert_eq!((content.folded.get(), content.width()), (false, 200.0));
}

#[test]
fn a_drag_past_halfway_folds_the_content_and_one_back_unfolds_it() {
    let mut content = foldable();
    let (x, y) = center(width_handle());
    send(&mut content.tree, press(x, y));
    send(&mut content.tree, moved(x - 120.0, y));
    assert!(content.dragging.get());
    assert_eq!((content.folded.get(), content.width()), (false, 100.0));
    send(&mut content.tree, moved(x - 140.0, y));
    assert!(content.folded.get(), "past halfway from 100 to 40");
    send(&mut content.tree, moved(x - 50.0, y));
    assert_eq!((content.folded.get(), content.width()), (false, 150.0));
    send(&mut content.tree, moved(x - 190.0, y));
    send(&mut content.tree, release(x - 190.0, y));
    assert!(!content.dragging.get());
    assert_eq!(
        (content.folded.get(), content.width()),
        (true, 200.0),
        "it opens as wide as it was before the drag"
    );
}

#[test]
fn a_canceled_drag_that_folded_the_content_unfolds_it() {
    let mut content = foldable();
    let (x, y) = center(width_handle());
    send(&mut content.tree, press(x, y));
    send(&mut content.tree, moved(x - 190.0, y));
    assert!(content.folded.get());
    send(&mut content.tree, named(NamedKey::Escape));
    assert_eq!((content.folded.get(), content.width()), (false, 200.0));
}

#[derive(Clone, Default)]
struct Plain {
    resizables: Option<ResizableTokens>,
}

impl telar::ThemeTokens for Plain {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(resizables) = &self.resizables {
            extensions.insert(resizables.clone());
        }
    }
}

fn fills(tree: &ComponentList) -> Vec<(Rect, Color)> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, style } => style.fill.map(|fill| (*rect, fill.solid_color())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_handle_is_a_spacing_step_thick_until_the_tokens_say_otherwise() {
    telar::set_theme(Plain::default());
    let tree = mount(ResizableProps::props().build());
    assert_eq!(
        width_handle().width,
        crate::metrics::spacing(telar::ControlSize::Regular)
    );
    drop(tree);

    telar::set_theme(Plain {
        resizables: Some(ResizableTokens {
            thickness: Some(5.0),
            ..ResizableTokens::default()
        }),
    });
    let _tree = mount(ResizableProps::props().build());
    assert_eq!(width_handle().width, 5.0);
    assert_eq!(height_handle().height, 5.0);
}

#[test]
fn a_handle_lights_once_the_pointer_rests_on_it_and_the_corner_lights_both() {
    let active = Color::rgb(0.8, 0.1, 0.1);
    telar::set_theme(Plain {
        resizables: Some(ResizableTokens {
            active: Some(active),
            ..ResizableTokens::default()
        }),
    });
    let rest = || telar::testing::advance_time(crate::HoverTokens::current().light_delay());
    let mut tree = mount(ResizableProps::props().build());
    let (end, bottom) = (width_handle(), height_handle());
    let lit = |tree: &ComponentList| -> Vec<Rect> {
        fills(tree)
            .into_iter()
            .filter(|(_, fill)| *fill == active)
            .map(|(rect, _)| rect)
            .collect()
    };
    assert!(fills(&tree).is_empty(), "an edge shows nothing at rest");

    send(&mut tree, moved(center(end).0, f64::from(end.y + 10.0)));
    assert!(
        lit(&tree).is_empty(),
        "a pointer crossing the edge lights nothing yet"
    );
    rest();
    send(&mut tree, moved(center(end).0, f64::from(end.y + 11.0)));
    let one = lit(&tree);
    assert_eq!(one.len(), 1, "the edge the pointer rests on lights alone");
    assert!(one[0].height > one[0].width);

    let (x, y) = corner();
    send(&mut tree, moved(x, y));
    let both = lit(&tree);
    assert_eq!(both.len(), 2, "the corner lights both edges");
    let down = both.iter().find(|rule| rule.height > rule.width).unwrap();
    let across = both.iter().find(|rule| rule.width > rule.height).unwrap();
    assert_eq!(
        (down.y + down.height, across.x + across.width),
        (bottom.y, bottom.x + bottom.width),
        "each rule ends where the content does, the corner drawn by neither"
    );

    send(&mut tree, moved(center(bottom).0, center(bottom).1));
    assert!(
        lit(&tree).is_empty(),
        "a new edge waits for the pointer to rest"
    );
    rest();
    send(&mut tree, moved(center(bottom).0 + 1.0, center(bottom).1));
    assert_eq!(lit(&tree).len(), 1);
    telar::set_theme(Plain::default());
}

/// A drag from one edge taken further than the content's other edge resizes that way too, as far as the pointer goes past it, and both edges light while it does.
#[test]
fn a_drag_from_an_edge_past_the_other_edge_resizes_both_ways() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(bound(size));
    let end = width_handle();
    let from = (center(end).0, f64::from(end.y + 50.0));
    send(&mut tree, press(from.0, from.1));
    send(&mut tree, moved(from.0 + 20.0, from.1 + 100.0));
    assert_eq!(
        size.get(),
        Size::new(320.0, 200.0),
        "still above the bottom, the height stays"
    );
    send(
        &mut tree,
        moved(from.0 + 20.0, f64::from(end.y) + 200.0 + 30.0),
    );
    assert_eq!(
        size.get(),
        Size::new(320.0, 230.0),
        "past it, the height follows"
    );
    send(&mut tree, release(from.0 + 20.0, f64::from(end.y) + 230.0));

    let bottom = height_handle();
    let from = center(bottom);
    send(&mut tree, press(from.0, from.1));
    send(
        &mut tree,
        moved(f64::from(bottom.x + bottom.width) + 15.0, from.1 + 10.0),
    );
    assert_eq!(size.get(), Size::new(335.0, 240.0));
    send(
        &mut tree,
        release(f64::from(bottom.x + bottom.width) + 15.0, from.1 + 10.0),
    );
}

#[test]
fn a_style_amendment_reshapes_every_handle() {
    telar::set_theme(Plain::default());
    let tint = Color::rgb(0.9, 0.1, 0.1);
    let tree = mount(
        ResizableProps::props()
            .style(move |s: RectStyle, _: telar::Rect| s.with_fill(tint))
            .build(),
    );
    let painted = fills(&tree);
    assert_eq!(painted.len(), 2);
    assert!(painted.iter().all(|(_, fill)| *fill == tint));
}

/// Rounded content's rules run along the straight of each edge, short of its curves.
#[test]
fn rounded_content_s_rules_stop_at_its_curves() {
    let active = Color::rgb(0.8, 0.1, 0.1);
    telar::set_theme(Plain {
        resizables: Some(ResizableTokens {
            active: Some(active),
            ..ResizableTokens::default()
        }),
    });
    let radius = 12.0;
    let mut tree = mount(
        ResizableProps::props()
            .content_size(signal(Size::new(240.0, 160.0)))
            .radius(radius)
            .build(),
    );
    let (x, y) = corner();
    send(&mut tree, moved(x, y));
    telar::testing::advance_time(crate::HoverTokens::current().light_delay());
    send(&mut tree, moved(x, y - 1.0));
    let rules: Vec<Rect> = fills(&tree)
        .into_iter()
        .filter(|(_, fill)| *fill == active)
        .map(|(rect, _)| rect)
        .collect();
    let down = rules
        .iter()
        .find(|rect| rect.height > rect.width)
        .expect("the end rule");
    let across = rules
        .iter()
        .find(|rect| rect.width > rect.height)
        .expect("the bottom rule");
    assert_eq!((down.y, down.y + down.height), (radius, 160.0 - radius));
    assert_eq!(
        (across.x, across.x + across.width),
        (radius, 240.0 - radius)
    );
    telar::set_theme(Plain::default());
}

/// The corner is caught from either edge within a reach along it, as a window's corner is: a press on the bottom edge near its end, or on the end edge near the bottom, resizes both ways from the start.
#[test]
fn the_corner_is_caught_from_either_edge_within_its_reach() {
    let size = signal(Size::new(300.0, 200.0));
    let mut tree = mount(bound(size));
    let bottom = height_handle();
    let near_end = (
        f64::from(bottom.x + bottom.width - 2.0),
        f64::from(bottom.y + bottom.height / 2.0),
    );
    drag(&mut tree, near_end, (20.0, 10.0));
    assert_eq!(size.get(), Size::new(320.0, 210.0));

    let end = width_handle();
    let near_bottom = (
        f64::from(end.x + end.width / 2.0),
        f64::from(end.y + end.height - 10.0),
    );
    drag(&mut tree, near_bottom, (10.0, 10.0));
    assert_eq!(size.get(), Size::new(330.0, 220.0));

    let middle = center(width_handle());
    drag(&mut tree, middle, (10.0, 10.0));
    assert_eq!(
        size.get(),
        Size::new(340.0, 220.0),
        "away from the corner, one way"
    );
}

/// A drag of the corner, which resizes both ways, is one commit of the caller's transaction, a key step another, and a drag given up none.
#[test]
fn every_resize_is_one_commit_of_the_transaction() {
    let commits: Rc<std::cell::RefCell<Vec<(Size, Size)>>> = Rc::default();
    let sink = Rc::clone(&commits);
    let mut tree = {
        fresh();
        telar::testing::scoped(|| {
            let transaction = telar::Transaction::new(signal(Size::new(300.0, 200.0)))
                .on_commit(move |before, after| sink.borrow_mut().push((*before, *after)));
            let props = ResizableProps::props().transaction(transaction).step(10.0);
            tree(resizable(props.build()).unwrap())
        })
    };
    let (x, y) = corner();
    for event in [
        press(x, y),
        moved(x + 20.0, y + 10.0),
        moved(x + 40.0, y + 20.0),
        release(x + 40.0, y + 20.0),
    ] {
        send(&mut tree, event);
    }
    let dragged = Size::new(340.0, 220.0);
    assert_eq!(*commits.borrow(), [(Size::new(300.0, 200.0), dragged)]);

    focus::request(splitter(Axis::Vertical).id);
    key(&mut tree, NamedKey::ArrowRight);
    let stepped = Size::new(350.0, 220.0);
    assert_eq!(commits.borrow().last(), Some(&(dragged, stepped)));

    let (x, y) = corner();
    for event in [
        press(x, y),
        moved(x + 40.0, y),
        named(NamedKey::Escape),
        release(x + 40.0, y),
    ] {
        send(&mut tree, event);
    }
    assert_eq!(commits.borrow().len(), 2);
}

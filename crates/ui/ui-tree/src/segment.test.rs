use geometry_core::{Insets, Rect, Size};
use reactive_core::{RwSignal, signal};
use renderer_core::{BorderRadius, Color, RectStyle, ShapeStyle};

use super::*;

fn rect(x: f32) -> RenderNode {
    RenderNode::rect(
        Rect::new(x, 0.0, 10.0, 10.0),
        RectStyle::default().with_fill(Color::BLACK),
    )
}

struct Leaf {
    x: RwSignal<f32>,
}
impl Component for Leaf {
    fn view(&self) -> RenderNode {
        RenderNode::group([rect(self.x.get()), rect(self.x.get() + 5.0)])
    }
}

struct Parent {
    children: Vec<Rc<Segment>>,
}
impl Component for Parent {
    fn view(&self) -> RenderNode {
        RenderNode::group(self.children.iter().map(|s| s.boundary()))
    }
}

struct Nested;
impl Component for Nested {
    fn view(&self) -> RenderNode {
        RenderNode::group([
            rect(0.0),
            RenderNode::group([rect(1.0), RenderNode::Empty, RenderNode::group([rect(2.0)])]),
            rect(3.0),
        ])
    }
}

#[test]
fn flatten_nested_groups_and_empties() {
    let root = SegmentRoot::mount(Nested);
    assert_eq!(root.commands().len(), 4);
}

#[test]
fn composes_children_in_order() {
    let a = signal(0.0f32);
    let b = signal(100.0f32);
    let (sa, sb) = (a, b);
    let children = vec![
        Segment::mount(Leaf { x: sa }),
        Segment::mount(Leaf { x: sb }),
    ];
    let root = SegmentRoot::mount(Parent { children });
    assert_eq!(root.commands().len(), 4);
}

fn cmd_x(c: &DrawCommand) -> f32 {
    match c {
        DrawCommand::Rect { rect, .. } => rect.x,
        _ => -1.0,
    }
}

struct WithOverlay;
impl Component for WithOverlay {
    fn view(&self) -> RenderNode {
        RenderNode::group([rect(1.0), RenderNode::overlay([rect(2.0)]), rect(3.0)])
    }
}

#[test]
fn overlay_hoists_to_end() {
    let root = SegmentRoot::mount(WithOverlay);
    let cmds = root.commands();
    let xs: Vec<f32> = cmds.iter().map(cmd_x).collect();
    assert_eq!(xs, vec![1.0, 3.0, 2.0]);
}

struct OverlayParent {
    child: Rc<Segment>,
}
impl Component for OverlayParent {
    fn view(&self) -> RenderNode {
        RenderNode::group([rect(1.0), RenderNode::overlay([self.child.boundary()])])
    }
}

#[test]
fn overlay_hoists_child_segment() {
    let child = Segment::mount(Leaf { x: signal(9.0) }); // emits rect(9), rect(14)
    let root = SegmentRoot::mount(OverlayParent { child });
    let cmds = root.commands();
    let xs: Vec<f32> = cmds.iter().map(cmd_x).collect();
    assert_eq!(xs, vec![1.0, 9.0, 14.0]);
}

#[test]
fn child_change_updates_output_without_parent_rerun() {
    let a = signal(0.0f32);
    let sa = a;
    let children = vec![Segment::mount(Leaf { x: sa })];
    let root = SegmentRoot::mount(Parent { children });
    let g0 = root.generation();
    let first_x = match &root.commands()[0] {
        DrawCommand::Rect { rect, .. } => rect.x,
        _ => unreachable!(),
    };
    assert_eq!(first_x, 0.0);

    a.set(42.0);
    assert_ne!(root.generation(), g0, "child change must bump generation");
    let new_x = match &root.commands()[0] {
        DrawCommand::Rect { rect, .. } => rect.x,
        _ => unreachable!(),
    };
    assert_eq!(new_x, 42.0, "composed output reflects the child update");
}

struct MemoLeaf {
    double: reactive_core::Memo<i32>,
}
impl Component for MemoLeaf {
    fn view(&self) -> RenderNode {
        rect(self.double.get() as f32)
    }
}

#[test]
fn signal_dependent_segment_updates_with_runner_batching() {
    use reactive_core::batch;
    let a = signal(0.0f32);
    let sa = a;
    let root = SegmentRoot::mount(Leaf { x: sa });
    assert_eq!(animated_rect_x(&root), 0.0);
    batch(|| a.set(42.0));
    let mid = batch(|| animated_rect_x(&root));
    assert_eq!(
        mid, 42.0,
        "signal-reading segment must reflect the batched set"
    );
}

// Regression probe for the frozen memo: replicates the runner's exact batching.
#[test]
fn memo_dependent_segment_updates_with_runner_batching() {
    use reactive_core::{batch, memo};
    let count = signal(0i32);
    let count_mv = count;
    let double = memo(move || count_mv.get() * 2);
    let root = SegmentRoot::mount(MemoLeaf { double });
    assert_eq!(animated_rect_x(&root), 0.0);

    batch(|| count.set(3));
    let mid = batch(|| animated_rect_x(&root));
    assert_eq!(
        mid, 6.0,
        "memo-reading segment must reflect the flushed memo"
    );
}

struct ThemedButton {
    theme: RwSignal<f32>,
    sel: RwSignal<i32>,
}
impl Component for ThemedButton {
    fn view(&self) -> RenderNode {
        let c = self.theme.get(); // subscribe to theme
        self.sel.get(); // subscribe to sel
        RenderNode::rect(
            Rect::new(0.0, 0.0, 10.0, 10.0),
            RectStyle::default().with_fill(Color::rgba(c, c, c, 1.0)),
        )
    }
    fn on_event(&mut self, _event: &platform_core::Event) -> crate::component::EventResult {
        self.sel.update(|n| *n += 1); // a handler write, like is_hovered/selected
        crate::component::EventResult::Handled
    }
}

fn first_rect_r(root: &SegmentRoot) -> f32 {
    match &root.commands()[0] {
        DrawCommand::Rect { style, .. } => style.fill.unwrap().solid_color().r,
        _ => unreachable!(),
    }
}

// A segment must keep its reactive subscriptions across event dispatch, and the invariant guaranteeing it is that dispatch is batched: a signal written by a handler then flushes only after the widget's borrow is released. Unbatched, the write flushes mid-borrow, the segment's effect cannot borrow the widget to re-render, and the subscription is dropped.
#[test]
fn dispatch_must_be_batched_or_segment_drops_subscriptions() {
    use reactive_core::{batch, signal};

    {
        let theme = signal(0.2f32);
        let sel = signal(0i32);
        let widget = Rc::new(RefCell::new(ThemedButton { theme, sel }));
        let render = {
            let w = Rc::clone(&widget);
            move || w.try_borrow().ok().map(|c| c.view())
        };
        let root = SegmentRoot::from_segment(Segment::mount_fn_named("Component", render));
        assert!(
            (first_rect_r(&root) - 0.2).abs() < 1e-6,
            "{}",
            first_rect_r(&root)
        );

        widget
            .borrow_mut()
            .on_event(&platform_core::Event::CursorLeft); // UNBATCHED write mid-borrow
        theme.set(0.9);
        assert!(
            (first_rect_r(&root) - 0.2).abs() < 1e-6,
            "unbatched dispatch must drop the theme subscription (frozen at old value)"
        );
    }

    {
        let theme = signal(0.2f32);
        let sel = signal(0i32);
        let widget = Rc::new(RefCell::new(ThemedButton { theme, sel }));
        let render = {
            let w = Rc::clone(&widget);
            move || w.try_borrow().ok().map(|c| c.view())
        };
        let root = SegmentRoot::from_segment(Segment::mount_fn_named("Component", render));
        assert!(
            (first_rect_r(&root) - 0.2).abs() < 1e-6,
            "{}",
            first_rect_r(&root)
        );

        batch(|| {
            widget
                .borrow_mut()
                .on_event(&platform_core::Event::CursorLeft)
        });
        theme.set(0.9);
        assert!(
            (first_rect_r(&root) - 0.9).abs() < 1e-6,
            "batched dispatch must preserve the theme subscription (tracks new value)"
        );
    }
}

struct AnimatedLeaf {
    x: motion_core::Animated<f32>,
}
impl Component for AnimatedLeaf {
    fn view(&self) -> RenderNode {
        rect(self.x.get())
    }
}

fn animated_rect_x(root: &SegmentRoot) -> f32 {
    match &root.commands()[0] {
        DrawCommand::Rect { rect, .. } => rect.x,
        _ => unreachable!(),
    }
}

// A segment reading `Animated::get()` must see the ticker's interpolated value in the same `commands()` call once `tick` has run, mirroring the runner. A fixed base `Instant` advanced by explicit `Duration`s drives the tween deterministically, with no sleeps.
#[test]
fn animated_get_reflects_tick_in_commands_and_settles() {
    use std::time::Duration;
    // The registry is thread-local, so other tests on a reused libtest thread must not leak active animations into this one.
    motion_core::reset();
    motion_core::set_scale(1.0);

    let anim = motion_core::Animated::new(
        0.0f32,
        motion_core::tween(Duration::from_millis(100), motion_core::Easing::Linear),
    );
    let root = SegmentRoot::mount(AnimatedLeaf { x: anim });

    assert_eq!(animated_rect_x(&root), 0.0);
    let g0 = root.generation();

    anim.retarget(10.0);
    assert!(
        motion_core::has_active(),
        "retarget must register an active animation"
    );

    motion_core::tick();
    assert_eq!(
        root.generation(),
        g0,
        "a tick at the moment of the retarget moves nothing, so it must not recompose"
    );
    assert_eq!(animated_rect_x(&root), 0.0);

    // `generation()` only bumps inside the lazy recompose, so read the value first and capture the generation right after: capturing it beforehand would show the stale pre-tick generation and make the assert vacuous.
    reactive_core::advance_clock(Duration::from_millis(50));
    motion_core::tick();
    let mid_x = animated_rect_x(&root);
    let g1 = root.generation();
    assert!(
        (mid_x - 5.0).abs() < 1e-3,
        "expected the midpoint of the tween, got {mid_x}"
    );
    assert_ne!(g1, g0, "an in-flight tick must bump the compose generation");

    reactive_core::advance_clock(Duration::from_millis(50));
    motion_core::tick();
    let end_x = animated_rect_x(&root);
    let g2 = root.generation();
    assert_eq!(end_x, 10.0);
    assert_ne!(g2, g1, "the settling tick must still bump the generation");
    assert!(
        !motion_core::has_active(),
        "a settled tween must deregister"
    );

    reactive_core::advance_clock(Duration::from_millis(100));
    motion_core::tick();
    assert_eq!(animated_rect_x(&root), 10.0);
    assert_eq!(
        root.generation(),
        g2,
        "a tick with no active animations must not bump the generation"
    );
}

struct OverlayBeforeFixed;
impl Component for OverlayBeforeFixed {
    fn view(&self) -> RenderNode {
        RenderNode::group([
            rect(1.0),
            RenderNode::overlay([rect(2.0)]),
            RenderNode::fixed([rect(3.0), RenderNode::overlay([rect(4.0)])]),
            rect(5.0),
        ])
    }
}

/// A dialog declared before a fixed bar still covers it, and a tooltip opened from inside the bar is an overlay like any other.
#[test]
fn fixed_layers_compose_over_the_page_and_under_every_overlay() {
    let root = SegmentRoot::mount(OverlayBeforeFixed);
    let xs: Vec<f32> = root.commands().iter().map(cmd_x).collect();
    assert_eq!(xs, vec![1.0, 5.0, 3.0, 2.0, 4.0]);
}

struct NestedOverlays {
    list: Rc<Segment>,
}
impl Component for NestedOverlays {
    fn view(&self) -> RenderNode {
        RenderNode::group([
            rect(1.0),
            RenderNode::overlay([RenderNode::clip(
                Rect::new(0.0, 0.0, 10.0, 10.0),
                BorderRadius::default(),
                [
                    rect(2.0),
                    RenderNode::overlay([self.list.boundary()]),
                    rect(3.0),
                ],
            )]),
            rect(4.0),
        ])
    }
}

struct ListOpener {
    list: Rc<Segment>,
}
impl Component for ListOpener {
    fn view(&self) -> RenderNode {
        RenderNode::group([rect(5.0), RenderNode::overlay([self.list.boundary()])])
    }
}

/// A list opened from inside a dialog is drawn after the dialog, out of its clip, however many segments deep each was declared.
#[test]
fn an_overlay_opened_from_inside_another_is_drawn_over_it_and_out_of_its_clip() {
    let list = Segment::mount(ListOpener {
        list: Segment::mount(Leaf { x: signal(9.0) }),
    });
    let root = SegmentRoot::mount(NestedOverlays { list });
    let commands = root.commands();
    let xs: Vec<f32> = commands.iter().map(cmd_x).collect();
    assert_eq!(xs, vec![1.0, 4.0, -1.0, 2.0, 3.0, -1.0, 5.0, 9.0, 14.0]);
}

struct FixedParent {
    child: Rc<Segment>,
}
impl Component for FixedParent {
    fn view(&self) -> RenderNode {
        RenderNode::group([RenderNode::fixed([self.child.boundary()]), rect(1.0)])
    }
}

#[test]
fn a_fixed_layer_hoists_its_child_segments() {
    let child = Segment::mount(Leaf { x: signal(9.0) });
    let root = SegmentRoot::mount(FixedParent { child });
    let xs: Vec<f32> = root.commands().iter().map(cmd_x).collect();
    assert_eq!(xs, vec![1.0, 9.0, 14.0]);
}

struct Framed {
    inner: Rc<SegmentRoot>,
}
impl Component for Framed {
    fn view(&self) -> RenderNode {
        RenderNode::group([
            rect(1.0),
            RenderNode::clip(
                Rect::new(0.0, 0.0, 50.0, 50.0),
                renderer_core::BorderRadius::zero(),
                [self.inner.boundary()],
            ),
            RenderNode::overlay([rect(8.0)]),
            rect(2.0),
        ])
    }
}

/// A tree spliced into another is drawn as its own whole frame where it sits: its overlay lands on top of its own page and inside the clip around it, rather than being hoisted to the top of the outer frame.
#[test]
fn a_spliced_root_keeps_its_overlays_inside_its_own_block() {
    let inner = Rc::new(SegmentRoot::mount(WithOverlay));
    let outer = SegmentRoot::mount(Framed {
        inner: Rc::clone(&inner),
    });
    let commands = outer.commands();
    let order: Vec<String> = commands
        .iter()
        .map(|command| match command {
            DrawCommand::PushClip { .. } => "push".to_string(),
            DrawCommand::PopClip => "pop".to_string(),
            other => cmd_x(other).to_string(),
        })
        .collect();
    assert_eq!(order, ["1", "push", "1", "3", "2", "pop", "2", "8"]);
}

/// Two readers share one composition root: the outer tree and the inner tree's own handle. Whichever composes a change first clears the dirty flags, and the other must still see that its copy is stale.
#[test]
fn a_spliced_root_composed_by_its_own_reader_first_still_dirties_the_outer_tree() {
    let x = signal(0.0f32);
    let inner = Rc::new(SegmentRoot::mount(Leaf { x }));
    let outer = SegmentRoot::mount(Framed {
        inner: Rc::clone(&inner),
    });
    let _ = outer.commands();
    assert!(!outer.is_dirty());

    x.set(20.0);
    let inner_generation = inner.generation();
    assert_eq!(cmd_x(&inner.commands()[0]), 20.0);
    assert_ne!(inner.generation(), inner_generation);
    assert!(
        outer.is_dirty(),
        "the inner tree recomposed under the outer one, which still draws the old frame"
    );
    let xs: Vec<f32> = outer.commands().iter().map(cmd_x).collect();
    assert!(
        xs.contains(&20.0),
        "the outer frame picked up the change: {xs:?}"
    );
    assert!(!outer.is_dirty());
    assert!(!inner.is_dirty());
}

struct Boxed {
    node: layout_reactive::NodeId,
}
impl Component for Boxed {
    fn view(&self) -> RenderNode {
        let element = renderer_core::Element::new(
            renderer_core::ElementId(self.node.into()),
            renderer_core::Semantics::group(),
            "",
            Rect::default(),
        );
        RenderNode::element(std::sync::Arc::new(element), [rect(0.0)])
    }
}

fn laid_out_box() -> layout_reactive::NodeId {
    use layout_reactive::{AvailableSpace, LayoutStyle};

    layout_reactive::reset_layout_runtime();
    let child = layout_reactive::new_leaf(LayoutStyle::new().width(10.0).height(10.0))
        .unwrap()
        .0;
    let node = layout_reactive::new_container(
        LayoutStyle::new()
            .flex_row()
            .width(200.0)
            .height(100.0)
            .padding_all(4.0)
            .gap(6.0),
        &[child],
    )
    .unwrap();
    layout_reactive::compute_layout(
        node,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    node
}

#[test]
fn a_walked_node_carries_the_box_model_of_the_box_it_opens() {
    let root = SegmentRoot::mount(Boxed {
        node: laid_out_box(),
    });
    let mut nodes = Vec::new();
    root.walk(&mut nodes);

    assert_eq!(nodes[0].padding, Insets::all(4.0));
    assert_eq!(nodes[0].gap, Size::new(6.0, 6.0));
    assert_eq!(nodes[0].margin, Insets::default());
    assert_eq!(nodes[0].border, Insets::default());
}

#[test]
fn a_node_that_opens_no_box_has_an_empty_box_model() {
    let root = SegmentRoot::mount(Nested);
    let mut nodes = Vec::new();
    root.walk(&mut nodes);

    assert_eq!(nodes[0].padding, Insets::default());
    assert_eq!(nodes[0].gap, Size::ZERO);
}

#[test]
fn a_box_model_is_taken_per_node_in_a_tree() {
    let outer = SegmentRoot::mount(Parent {
        children: vec![Segment::mount(Boxed {
            node: laid_out_box(),
        })],
    });
    let mut nodes = Vec::new();
    outer.walk(&mut nodes);

    assert_eq!(nodes[0].padding, Insets::default());
    assert_eq!(nodes[1].padding, Insets::all(4.0));
}

/// Draws a box numbered as `node` inside the frame of a surface with no world on this thread, as a foreign library's tree is drawn.
struct InWorldless {
    node: layout_reactive::NodeId,
}
impl Component for InWorldless {
    fn view(&self) -> RenderNode {
        RenderNode::group([
            RenderNode::Primitive(DrawCommand::PushSurface {
                surface: renderer_core::SurfaceKey(std::num::NonZeroU64::new(9).unwrap()),
                links: renderer_core::SurfaceLinks::Out,
            }),
            Boxed { node: self.node }.view(),
            RenderNode::Primitive(DrawCommand::PopSurface),
        ])
    }
}

#[test]
fn a_box_drawn_in_a_surface_with_no_world_here_is_not_read_as_this_ones() {
    let root = SegmentRoot::mount(InWorldless {
        node: laid_out_box(),
    });
    let mut nodes = Vec::new();
    root.walk(&mut nodes);

    assert_eq!(
        nodes[0].padding,
        Insets::default(),
        "the box with that id here is not the one drawn"
    );
}

struct Moved {
    child: Rc<Segment>,
}
impl Component for Moved {
    fn view(&self) -> RenderNode {
        RenderNode::translate(100.0, 50.0, [rect(0.0), self.child.boundary()])
    }
}

struct Hoisting {
    child: Rc<Segment>,
}
impl Component for Hoisting {
    fn view(&self) -> RenderNode {
        RenderNode::translate(100.0, 50.0, [RenderNode::overlay([self.child.boundary()])])
    }
}

#[test]
fn a_walked_node_is_where_the_frame_draws_it_after_every_matrix_around_it() {
    let child = Segment::mount(Leaf { x: signal(0.0) });
    let root = SegmentRoot::mount(Moved { child });
    let mut nodes = Vec::new();
    root.walk(&mut nodes);
    assert_eq!(nodes[1].rect, Rect::new(100.0, 50.0, 15.0, 10.0));
    assert_eq!(nodes[0].rect, Rect::new(100.0, 50.0, 15.0, 10.0));
}

#[test]
fn a_hoisted_child_is_walked_free_of_the_matrices_it_was_hoisted_out_of() {
    let child = Segment::mount(Leaf { x: signal(0.0) });
    let root = SegmentRoot::mount(Hoisting { child });
    let commands = root.commands().clone();
    let mut drawn = Vec::new();
    renderer_core::for_each_with_matrix(&commands, |command, matrix| {
        if let DrawCommand::Rect { rect, .. } = command {
            drawn.push(renderer_core::transform_clip_rect(matrix, *rect));
        }
    });
    let mut nodes = Vec::new();
    root.walk(&mut nodes);
    assert_eq!(
        nodes[1].rect,
        drawn[0].union(drawn[1]),
        "as the composed frame draws it"
    );
    assert_eq!(nodes[1].rect, Rect::new(0.0, 0.0, 15.0, 10.0));
}

struct Spliced {
    inner: SegmentRoot,
}
impl Component for Spliced {
    fn view(&self) -> RenderNode {
        RenderNode::translate(
            20.0,
            30.0,
            [
                RenderNode::Primitive(DrawCommand::PushMatrix {
                    transform: geometry_core::Transform::scale_around(2.0, 2.0, 0.0, 0.0),
                }),
                self.inner.boundary(),
                RenderNode::Primitive(DrawCommand::PopMatrix),
            ],
        )
    }
}

#[test]
fn a_spliced_roots_overlays_are_walked_inside_the_place_it_is_spliced() {
    let inner = SegmentRoot::mount(Hoisting {
        child: Segment::mount(Leaf { x: signal(0.0) }),
    });
    let root = SegmentRoot::mount(Spliced { inner });
    let mut nodes = Vec::new();
    root.walk(&mut nodes);
    let leaf = nodes.last().expect("the leaf is walked");
    assert_eq!(
        leaf.rect,
        Rect::new(20.0, 30.0, 30.0, 20.0),
        "the inner root's overlay leaves its own matrices behind, not the place its root is spliced"
    );
}

/// A leaf whose commands change in value, in number and in stratum: how many rects it draws, where, and whether in the page or an overlay.
struct Shifting {
    x: RwSignal<f32>,
    count: RwSignal<usize>,
    hoisted: RwSignal<bool>,
}
impl Component for Shifting {
    fn view(&self) -> RenderNode {
        let x = self.x.get();
        let rects = RenderNode::group((0..self.count.get()).map(|i| rect(x + i as f32)));
        if self.hoisted.get() {
            RenderNode::overlay([rects])
        } else {
            rects
        }
    }
}

/// A row of shifting leaves under a parent that draws between them, nested one segment deep so a change inside it reaches the root through a parent that did not change.
struct Row {
    children: Vec<Rc<Segment>>,
}
impl Component for Row {
    fn view(&self) -> RenderNode {
        RenderNode::group(
            self.children
                .iter()
                .enumerate()
                .flat_map(|(i, child)| [rect(-(i as f32) - 1.0), child.boundary()]),
        )
    }
}

type Knobs = Vec<(RwSignal<f32>, RwSignal<usize>, RwSignal<bool>)>;

fn mount_rows(knobs: &Knobs) -> SegmentRoot {
    let rows = knobs
        .chunks(2)
        .map(|pair| {
            let children = pair
                .iter()
                .map(|&(x, count, hoisted)| Segment::mount(Shifting { x, count, hoisted }))
                .collect();
            Segment::mount(Row { children })
        })
        .collect();
    SegmentRoot::mount(Parent { children: rows })
}

/// A frame brought up to date where it changed is the frame a tree mounted from scratch composes, through every kind of change a segment makes: a value rewritten in place, a segment drawing more or fewer commands, one moving into an overlay and back.
#[test]
fn a_frame_patched_where_it_changed_is_the_frame_composed_from_scratch() {
    let knobs: Knobs = (0..6)
        .map(|i| (signal(i as f32 * 100.0), signal(2), signal(false)))
        .collect();
    let patched = mount_rows(&knobs);
    let _ = patched.commands();

    let steps: Vec<Box<dyn Fn()>> = vec![
        Box::new({
            let knobs = knobs.clone();
            move || knobs[1].0.set(150.0)
        }),
        Box::new({
            let knobs = knobs.clone();
            move || knobs[2].1.set(5)
        }),
        Box::new({
            let knobs = knobs.clone();
            move || knobs[0].1.set(0)
        }),
        Box::new({
            let knobs = knobs.clone();
            move || knobs[3].2.set(true)
        }),
        Box::new({
            let knobs = knobs.clone();
            move || {
                knobs[4].0.set(7.0);
                knobs[5].1.set(3);
            }
        }),
        Box::new({
            let knobs = knobs.clone();
            move || knobs[3].2.set(false)
        }),
    ];
    for step in steps {
        let generation = patched.generation();
        step();
        assert_eq!(*patched.commands(), *mount_rows(&knobs).commands());
        assert_ne!(
            patched.generation(),
            generation,
            "every change is a new frame"
        );
    }
}

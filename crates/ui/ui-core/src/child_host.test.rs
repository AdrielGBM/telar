use super::*;
use crate::container::Container;
use crate::context::{compute_layout, layout_signal, reset_layout_runtime};
use crate::{MarkupFlow, Selectable};
use layout_core::{AvailableSpace, LayoutStyle};
use reactive_core::{reads_state, signal};
use ui_tree::Component;

fn leaf10() -> Box<dyn LayoutItem> {
    Box::new(Container::new(LayoutStyle::new().width(10.0).height(10.0), vec![]).unwrap())
}

// A 10×10 leaf with its layout node, so a test can read the laid-out rect.
fn leaf10_node() -> (NodeId, Box<dyn LayoutItem>) {
    let c = Container::new(LayoutStyle::new().width(10.0).height(10.0), vec![]).unwrap();
    (c.layout_node(), Box::new(c))
}

fn group_len(node: &RenderNode) -> usize {
    match node {
        RenderNode::Element { children, .. } => group_len(&children[0]),
        RenderNode::Group { children, .. } => children.len(),
        _ => panic!("expected Group"),
    }
}

#[test]
fn fragment_children_flatten_and_reconcile() {
    reset_layout_runtime();
    let items = signal(vec![1u32, 2, 3]);
    let src = items;
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![
            ChildSlot::stat(leaf10()),
            fragment(
                move || src.get(),
                |n: &u32| *n,
                |_n| Ok(vec![leaf10()]),
                0.0,
            ),
            ChildSlot::stat(leaf10()),
        ],
    )
    .unwrap();

    assert_eq!(group_len(&container.view()), 5, "2 static + 3 dynamic");

    items.set(vec![9]);
    assert_eq!(group_len(&container.view()), 3, "2 static + 1 dynamic");

    items.set(vec![9, 8, 7, 6]);
    assert_eq!(group_len(&container.view()), 6, "2 static + 4 dynamic");
}

/// A fragment whose host node is gone must go quiet, not take the process down.
///
/// The real shape of this is a reactive branch holding a reactive list — `if $has_active { for p in $params }` — where one write changes both: the branch tears its content down (freeing the very node the fragment reconciles into, since a fragment host *is* its container's node) and the list's own effect still has a run scheduled. The effect outlives the node because a `Segment` holds the widget so a re-render mid-dispatch can still flatten it, so this is not a lifetime that can simply be tightened. Clearing the selection in a properties panel did exactly this.
#[test]
fn a_fragment_whose_node_is_gone_reconciles_into_nothing() {
    reset_layout_runtime();
    let items = signal(vec![1u32, 2, 3]);
    let src = items;
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![fragment(
            move || src.get(),
            |n: &u32| *n,
            |_n| Ok(vec![leaf10()]),
            0.0,
        )],
    )
    .unwrap();
    assert_eq!(group_len(&container.view()), 3);

    // What the branch teardown does to it, without the branch.
    crate::context::remove_node(container.layout_node());
    items.set(vec![9]);
    items.set(Vec::new());
}

// The fragment's items lay out as real siblings of the statics, in the host's row direction and between them, rather than stacked in a private column.
#[test]
fn fragment_items_flow_in_host_direction_between_statics() {
    reset_layout_runtime();
    let (s0, static0) = leaf10_node();
    let (s1, static1) = leaf10_node();
    let built: Rc<RefCell<Vec<NodeId>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = built.clone();
    let items = signal(vec![1u32, 2, 3]);
    let src = items;

    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![
            ChildSlot::stat(static0),
            fragment(
                move || src.get(),
                |n: &u32| *n,
                move |_n| {
                    let (node, item) = leaf10_node();
                    sink.borrow_mut().push(node);
                    Ok(vec![item])
                },
                0.0,
            ),
            ChildSlot::stat(static1),
        ],
    )
    .unwrap();

    compute_layout(
        container.layout_node(),
        AvailableSpace::Definite(500.0),
        AvailableSpace::Definite(50.0),
    )
    .unwrap();

    let frag = built.borrow().clone();
    assert_eq!(frag.len(), 3);
    let x = |node: NodeId| layout_signal(node).unwrap().get().x;
    // static0 → frag[0..3] → static1, strictly left-to-right: horizontal and interleaved.
    let xs = [x(s0), x(frag[0]), x(frag[1]), x(frag[2]), x(s1)];
    for pair in xs.windows(2) {
        assert!(
            pair[1] > pair[0],
            "children must advance along the row (got x sequence {xs:?})"
        );
    }
    let y = |node: NodeId| layout_signal(node).unwrap().get().y;
    assert!(
        (y(frag[0]) - y(s0)).abs() < 0.01 && (y(s1) - y(frag[2])).abs() < 0.01,
        "the fragment's items must sit between the statics that bracket them"
    );
}

// Chips built when a socket answers, well after the bar first laid out, must still fire their handler. A `from_slots` row is the component root, hosting a `fragment_gap` whose body is a bare `StyledContainer`.
#[test]
fn pressing_a_fragment_chip_added_after_layout_fires_its_handler() {
    use crate::context::{new_container, relayout_if_dirty};
    use crate::styled_container::StyledContainer;
    use layout_core::{AlignItems, JustifyContent};
    use platform_core::{Delivery, Event, PointerButton, PointerSource};
    use renderer_core::RectStyle;

    reset_layout_runtime();
    let fired = Rc::new(std::cell::Cell::new(0i32));
    let ids = signal(Vec::<i32>::new()); // empty at first, like the snapshot before the socket answers
    let src = ids;
    let sink = fired.clone();

    let mut row = Container::from_slots(
        LayoutStyle::new().flex_row().align(AlignItems::CENTER),
        vec![fragment(
            move || src.get(),
            |id: &i32| *id as u64,
            move |id| {
                let sink = sink.clone();
                let chip = StyledContainer::new(
                    LayoutStyle::new()
                        .flex_column()
                        .width(24.0)
                        .height(24.0)
                        .align(AlignItems::CENTER)
                        .justify(JustifyContent::CENTER),
                    move |_| RectStyle::default(),
                    vec![],
                )?
                .on_press(move |_| sink.set(id.peek()));
                Ok(vec![Box::new(chip) as Box<dyn LayoutItem>])
            },
            8.0,
        )],
    )
    .unwrap();

    let root = new_container(
        LayoutStyle::new().flex_row().width(200.0).height(24.0),
        &[row.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(24.0),
    )
    .unwrap();

    ids.set(vec![7, 8, 9]);
    relayout_if_dirty();

    let press = |x: f64, y: f64| Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    };
    let release = |x: f64, y: f64| Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    };
    row.on_event(&press(12.0, 12.0));
    row.on_event(&release(12.0, 12.0));

    assert_eq!(
        fired.get(),
        7,
        "clicking the first workspace-style chip should fire its on_press"
    );
}

// Regression: a `from_slots` stretch row of bare `StyledContainer` chips in a stretch zone must stretch each chip to the full zone height, with no injected flex-column trapping them at content height.
#[test]
fn stretch_row_of_fragment_chips_fills_the_zone_height() {
    use crate::context::{new_container, relayout_if_dirty};
    use crate::styled_container::StyledContainer;
    use layout_core::AlignItems;
    use renderer_core::RectStyle;

    reset_layout_runtime();
    let built: Rc<RefCell<Vec<NodeId>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = built.clone();
    let ids = signal(Vec::<i32>::new());
    let src = ids;

    let row = Container::from_slots(
        LayoutStyle::new().flex_row().align(AlignItems::STRETCH),
        vec![fragment(
            move || src.get(),
            |id: &i32| *id as u64,
            move |_id| {
                let sink = sink.clone();
                let chip = StyledContainer::new(
                    LayoutStyle::new().flex_column().pad_x(10.0),
                    move |_| RectStyle::default(),
                    vec![Box::new(Container::new(
                        LayoutStyle::new().width(10.0).height(13.0),
                        vec![],
                    )?)],
                )?;
                let node = chip.layout_node();
                sink.borrow_mut().push(node);
                Ok(vec![Box::new(chip) as Box<dyn LayoutItem>])
            },
            8.0,
        )],
    )
    .unwrap();

    let root = new_container(
        LayoutStyle::new()
            .flex_row()
            .align(AlignItems::STRETCH)
            .width(200.0)
            .height(34.0),
        &[row.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(34.0),
    )
    .unwrap();

    ids.set(vec![1, 2, 3]);
    relayout_if_dirty();

    let chips = built.borrow().clone();
    assert_eq!(chips.len(), 3, "three chips built");
    for node in chips {
        let h = layout_signal(node).unwrap().get().height;
        assert!(
            (h - 34.0).abs() < 0.01,
            "each chip must stretch to the 34px zone height, got {h} (content height ~13 means a \
             collapsing wrapper crept back in)"
        );
    }
}

// Transparent and spaced: 10px leaves plus an 8px per-item leading margin give x 0, 18, 36.
#[test]
fn fragment_gap_spaces_items_along_the_row() {
    reset_layout_runtime();
    let built: Rc<RefCell<Vec<NodeId>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = built.clone();
    let items = signal(vec![1u32, 2, 3]);
    let src = items;
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![fragment(
            move || src.get(),
            |n: &u32| *n,
            move |_n| {
                let (node, item) = leaf10_node();
                sink.borrow_mut().push(node);
                Ok(vec![item])
            },
            8.0,
        )],
    )
    .unwrap();
    compute_layout(
        container.layout_node(),
        AvailableSpace::Definite(500.0),
        AvailableSpace::Definite(50.0),
    )
    .unwrap();

    let frag = built.borrow().clone();
    assert_eq!(frag.len(), 3);
    let x = |node: NodeId| layout_signal(node).unwrap().get().x;
    assert!(x(frag[0]).abs() < 0.01, "first item flush: {}", x(frag[0]));
    assert!(
        (x(frag[1]) - 18.0).abs() < 0.01,
        "10px item + 8px gap → 18: {}",
        x(frag[1])
    );
    assert!(
        (x(frag[2]) - 36.0).abs() < 0.01,
        "two 10px items + two 8px gaps → 36: {}",
        x(frag[2])
    );
}

// Re-applied per reconcile, not baked at build: a keyed item moving to the front must lose its leading margin, and the former first must gain one.
#[test]
fn fragment_gap_reorder_moves_gap_off_the_new_first_item() {
    reset_layout_runtime();
    let built: Rc<RefCell<Vec<NodeId>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = built.clone();
    let items = signal(vec![1u32, 2, 3]);
    let src = items;
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![fragment(
            move || src.get(),
            |n: &u32| *n,
            move |_n| {
                let (node, item) = leaf10_node();
                sink.borrow_mut().push(node);
                Ok(vec![item])
            },
            8.0,
        )],
    )
    .unwrap();
    let root = container.layout_node();
    let space = || {
        (
            AvailableSpace::Definite(500.0),
            AvailableSpace::Definite(50.0),
        )
    };
    compute_layout(root, space().0, space().1).unwrap();

    let (n1, n3) = {
        let b = built.borrow();
        (b[0], b[2])
    };
    let x = |node: NodeId| layout_signal(node).unwrap().get().x;
    assert!(x(n1).abs() < 0.01, "key1 first, flush: {}", x(n1));
    assert!((x(n3) - 36.0).abs() < 0.01, "key3 last, at 36: {}", x(n3));

    items.set(vec![3, 1, 2]);
    compute_layout(root, space().0, space().1).unwrap();
    assert!(
        x(n3).abs() < 0.01,
        "reordered-to-front item drops its gap margin: {}",
        x(n3)
    );
    assert!(
        (x(n1) - 18.0).abs() < 0.01,
        "former-first item now second, at 18: {}",
        x(n1)
    );
}

#[test]
fn a_disposed_fragment_row_frees_every_node_beneath_it() {
    reset_layout_runtime();
    let items = signal(Vec::<u32>::new());
    let src = items;
    let nested = || -> Result<Box<dyn LayoutItem>, LayoutError> {
        Ok(Box::new(Container::new(
            LayoutStyle::new().flex_row(),
            vec![leaf10(), leaf10()],
        )?))
    };
    let _row = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![fragment(
            move || src.get(),
            |n: &u32| *n,
            move |_| Ok(vec![nested()?]),
            0.0,
        )],
    )
    .unwrap();
    let baseline = crate::context::live_node_count();

    items.set(vec![1, 2, 3, 4]);
    assert_eq!(crate::context::live_node_count(), baseline + 4 * 3);
    items.set(vec![5]);
    assert_eq!(crate::context::live_node_count(), baseline + 3);
    items.set(Vec::new());
    assert_eq!(crate::context::live_node_count(), baseline);
}

fn laid_out_width(node: NodeId) -> f32 {
    compute_layout(node, AvailableSpace::MaxContent, AvailableSpace::MaxContent).unwrap();
    layout_signal(node).unwrap().get().width
}

#[test]
fn an_effect_woken_by_a_fragment_build_may_change_the_same_fragment() {
    reset_layout_runtime();
    let items = signal(vec![1u32, 2]);
    let built = signal(0u32);
    reactive_core::effect(move || {
        if built.get() == 2 {
            items.update(|v| {
                if !v.contains(&3) {
                    v.push(3);
                }
            });
        }
    });
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![
            ChildSlot::stat(leaf10()),
            fragment(
                move || items.get(),
                |n: &u32| *n,
                move |n| {
                    built.set(n.peek());
                    Ok(vec![leaf10()])
                },
                0.0,
            ),
        ],
    )
    .unwrap();

    assert_eq!(group_len(&container.view()), 4, "1 static + 3 dynamic");
    assert_eq!(laid_out_width(container.layout_node()), 40.0);
}

#[test]
fn a_fragment_build_that_panics_outside_a_boundary_leaves_the_host_whole() {
    reset_layout_runtime();
    let items = signal(vec![1u32, 2]);
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![
            ChildSlot::stat(leaf10()),
            fragment(
                move || items.get(),
                |n: &u32| *n,
                |n| {
                    assert_ne!(n.peek(), 99, "row build failed");
                    Ok(vec![leaf10()])
                },
                0.0,
            ),
        ],
    )
    .unwrap();

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        items.set(vec![1, 2, 99]);
    }));
    assert!(outcome.is_err(), "no boundary caught the panic");
    assert_eq!(group_len(&container.view()), 3, "the committed items stand");
    assert_eq!(
        laid_out_width(container.layout_node()),
        30.0,
        "and so does the layout"
    );

    items.set(vec![2, 3, 4]);
    assert_eq!(group_len(&container.view()), 4);
    assert_eq!(laid_out_width(container.layout_node()), 40.0);
}

#[test]
fn fragment_items_that_fail_to_build_leave_nothing_behind() {
    use crate::test_support::{Failure, live, stateful_leaf};

    reset_layout_runtime();
    let items = signal(vec![1u32]);
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![fragment(
            move || items.get(),
            |n: &u32| *n,
            |n| {
                let failure = match n.peek() {
                    100.. => Failure::Panic,
                    50.. => Failure::Err,
                    _ => Failure::None,
                };
                Ok(vec![stateful_leaf(failure)?])
            },
            0.0,
        )],
    )
    .unwrap();
    let baseline = live();

    for attempt in 0..6 {
        let failing = if attempt % 2 == 0 { 100 } else { 50 } + attempt;
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            items.set(vec![1, 2, failing]);
        }));
        assert!(outcome.is_err(), "no boundary caught attempt {attempt}");
        assert_eq!(live(), baseline, "attempt {attempt} left something behind");
    }

    items.set(vec![1, 2]);
    assert_eq!(group_len(&container.view()), 2);
}

/// A key the fragment's source repeats names one item per occurrence, every one of them tracked, so reconciling duplicates leaves nothing behind and dropping one frees it.
#[test]
fn fragment_duplicate_keys_keep_one_item_each_and_leak_nothing() {
    use crate::test_support::{Failure, live, stateful_leaf};

    reset_layout_runtime();
    let items = signal(vec![1u32, 1, 2]);
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![fragment(
            move || items.get(),
            |n: &u32| *n,
            |_| Ok(vec![stateful_leaf(Failure::None)?]),
            0.0,
        )],
    )
    .unwrap();
    assert_eq!(group_len(&container.view()), 3);
    let baseline = live();

    for _ in 0..3 {
        items.set(vec![1, 2, 1]);
        items.set(vec![1, 1, 2]);
    }
    assert_eq!(live(), baseline, "nothing accumulated");

    items.set(vec![2]);
    items.set(vec![1, 1, 2]);
    assert_eq!(live(), baseline, "both duplicates went and came back whole");
    assert_eq!(group_len(&container.view()), 3);
}

#[test]
fn a_keyed_fragment_item_keeps_its_widget_and_follows_what_it_now_carries() {
    use std::cell::RefCell;

    reset_layout_runtime();
    let rows = signal(vec![(1u32, "before")]);
    let seen = Rc::new(RefCell::new(Vec::<&'static str>::new()));
    let builds = Rc::new(RefCell::new(0usize));
    let (sink, counter) = (Rc::clone(&seen), Rc::clone(&builds));
    let source = rows;
    let _container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![fragment(
            move || source.get(),
            |row: &(u32, &'static str)| row.0,
            move |held: ReadSignal<(u32, &'static str)>| {
                *counter.borrow_mut() += 1;
                let sink = Rc::clone(&sink);
                effect(move || sink.borrow_mut().push(held.get().1));
                Ok(vec![leaf10()])
            },
            0.0,
        )],
    )
    .unwrap();

    rows.set(vec![(1, "after")]);

    assert_eq!(*builds.borrow(), 1, "the item was built once, not rebuilt");
    assert_eq!(
        *seen.borrow(),
        vec!["before", "after"],
        "while still seeing what it now says"
    );
}

#[test]
fn a_keyless_fragment_shows_its_items_through_a_reorder_and_an_edit_in_place() {
    reset_layout_runtime();
    let items = signal(vec!["alpha", "beta", "gamma"]);
    let source = items;
    let container = Container::from_slots(
        LayoutStyle::new().flex_column(),
        vec![fragment_positional(
            move || source.get(),
            |held: ReadSignal<&'static str>| {
                Ok(vec![Box::new(crate::Text::new(
                    move || held.get().to_string(),
                    LayoutStyle::new(),
                    || renderer_core::TextStyle::new(12.0, renderer_core::Color::BLACK),
                )?) as Box<dyn LayoutItem>])
            },
            0.0,
        )],
    )
    .unwrap();
    compute_layout(
        container.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let root = ui_tree::SegmentRoot::mount(container);
    let shown = || {
        crate::context::relayout_if_dirty();
        let mut shown = Vec::new();
        renderer_core::for_each_with_matrix(&root.commands(), |command, _| {
            if let renderer_core::DrawCommand::Text { text, .. } = command {
                shown.push(text.to_string());
            }
        });
        shown
    };
    assert_eq!(shown(), ["alpha", "beta", "gamma"]);

    items.set(vec!["gamma", "alpha", "beta"]);
    assert_eq!(shown(), ["gamma", "alpha", "beta"], "reordered");

    items.set(vec!["gamma", "delta", "epsilon"]);
    assert_eq!(shown(), ["gamma", "delta", "epsilon"], "edited in place");
}

/// A branch of several children lays them out as the host's own: a `for` reading state spaces its rows by the host's gap, as the same loop built once does.
#[test]
fn a_branch_of_several_children_lays_them_out_as_the_hosts_own() {
    reset_layout_runtime();
    let shown = signal(2usize);
    let built: std::rc::Rc<std::cell::RefCell<Vec<NodeId>>> = std::rc::Rc::default();
    let nodes = std::rc::Rc::clone(&built);
    let container = Container::from_slots(
        LayoutStyle::new().flex_row().gap(5.0),
        vec![fragment_branches(
            Outgoing::PlayingTheirExits,
            move || (shown.get(), shown.get()),
            move |count| {
                let count = count.peek();
                nodes.borrow_mut().clear();
                (0..count)
                    .map(|_| {
                        let (node, item) = leaf10_node();
                        nodes.borrow_mut().push(node);
                        Ok(ChildSlot::stat(item))
                    })
                    .collect()
            },
        )],
    )
    .unwrap();
    assert_eq!(
        group_len(&container.view()),
        2,
        "both children are the host's"
    );
    compute_layout(
        container.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let xs: Vec<f32> = built
        .borrow()
        .iter()
        .map(|&node| layout_signal(node).unwrap().get().x)
        .collect();
    assert_eq!(xs, vec![0.0, 15.0], "spaced by the host's gap");

    shown.set(3);
    assert_eq!(
        group_len(&container.view()),
        3,
        "a new branch replaces the old"
    );
}

#[test]
fn a_branch_cell_is_the_widget_itself_when_the_branch_built_one() {
    reset_layout_runtime();
    let (node, item) = leaf10_node();
    let cell = branch_cell(LayoutStyle::new(), vec![item]).unwrap();
    assert_eq!(cell.layout_node(), node);
    let pair = branch_cell(LayoutStyle::new(), vec![leaf10(), leaf10()]).unwrap();
    assert_ne!(pair.layout_node(), node, "and a box around them otherwise");
}

#[test]
fn a_branch_whose_box_declares_an_exit_keeps_its_place_until_the_exit_has_played() {
    use crate::layout_item::box_item;
    use crate::test_support::tick_at;
    use crate::{StyledContainer, Transition};
    use motion_core::{Easing, tween};
    use std::cell::Cell;
    use std::time::Duration;

    reset_layout_runtime();
    motion_core::reset();
    let shown = signal(true);
    let builds = Rc::new(Cell::new(0));
    let fade = Transition::fade(tween(Duration::from_millis(200), Easing::Linear));
    let counted = Rc::clone(&builds);
    let container = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![
            ChildSlot::stat(leaf10()),
            fragment_branches(
                Outgoing::PlayingTheirExits,
                move || (shown.get(), shown.get()),
                move |shown| {
                    let shown = shown.peek();
                    if !shown {
                        return Ok(Vec::new());
                    }
                    counted.set(counted.get() + 1);
                    let fading = StyledContainer::new(
                        LayoutStyle::new().width(10.0).height(10.0),
                        |_| renderer_core::RectStyle::default(),
                        vec![],
                    )?
                    .presence(fade);
                    Ok(vec![ChildSlot::stat(box_item(fading))])
                },
            ),
        ],
    )
    .unwrap();
    assert_eq!(group_len(&container.view()), 2);

    shown.set(false);
    let start = reactive_core::thread_clock_now();
    tick_at(start);
    tick_at(start + Duration::from_millis(100));
    assert_eq!(group_len(&container.view()), 2, "still there halfway out");

    shown.set(true);
    assert_eq!(group_len(&container.view()), 2, "turned back");
    assert_eq!(builds.get(), 1, "as the same box, never built again");

    shown.set(false);
    tick_at(start + Duration::from_millis(200));
    tick_at(start + Duration::from_millis(500));
    assert_eq!(
        group_len(&container.view()),
        1,
        "gone once its exit has played"
    );
}

#[test]
fn a_swapped_branch_goes_at_once_whatever_exit_its_box_declares() {
    use crate::layout_item::box_item;
    use crate::{StyledContainer, Transition};
    use motion_core::{Easing, tween};
    use std::time::Duration;

    reset_layout_runtime();
    motion_core::reset();
    let form = signal(0u8);
    let fade = Transition::fade(tween(Duration::from_millis(200), Easing::Linear));
    let slots = swapped_branches(
        move || (form.get(), ()),
        move |_| {
            let fading = StyledContainer::new(
                LayoutStyle::new().width(10.0).height(10.0),
                |_| renderer_core::RectStyle::default(),
                vec![],
            )?
            .presence(fade);
            Ok(vec![ChildSlot::stat(box_item(fading))])
        },
    )
    .unwrap();
    let container = Container::from_slots(LayoutStyle::new().flex_row(), slots).unwrap();
    assert_eq!(group_len(&container.view()), 1);

    form.set(1);
    assert_eq!(group_len(&container.view()), 1, "the first is gone already");
}

#[test]
fn a_branch_on_its_way_out_keeps_what_it_last_held() {
    use crate::layout_item::box_item;
    use crate::test_support::tick_at;
    use crate::{StyledContainer, Transition};
    use motion_core::{Easing, tween};
    use std::time::Duration;

    reset_layout_runtime();
    motion_core::reset();
    let taken = signal((0u8, "first"));
    let shown = Rc::new(RefCell::new(Vec::new()));
    let fade = Transition::fade(tween(Duration::from_millis(200), Easing::Linear));
    let handed = Rc::clone(&shown);
    let _host = Container::from_slots(
        LayoutStyle::new().flex_row(),
        vec![fragment_branches(
            Outgoing::PlayingTheirExits,
            move || taken.get(),
            move |held| {
                handed.borrow_mut().push(held);
                let fading = StyledContainer::new(
                    LayoutStyle::new().width(10.0).height(10.0),
                    |_| renderer_core::RectStyle::default(),
                    vec![],
                )?
                .presence(fade);
                Ok(vec![ChildSlot::stat(box_item(fading))])
            },
        )],
    )
    .unwrap();
    taken.set((0, "edited"));
    let leaving = shown.borrow()[0];
    assert_eq!(leaving.peek(), "edited");

    taken.set((1, "second"));
    let start = reactive_core::thread_clock_now();
    tick_at(start);
    tick_at(start + Duration::from_millis(100));
    assert_eq!(leaving.peek(), "edited", "halfway out");

    tick_at(start + Duration::from_millis(500));
    assert!(!leaving.is_alive(), "and let go of once it has gone");
    assert_eq!(shown.borrow()[1].peek(), "second");
}

/// How many times a region is built, `build` reading a signal of its own on the way, once that signal has changed twice.
fn builds_after_what_they_read_changed(
    region: impl FnOnce(Rc<dyn Fn() -> Box<dyn LayoutItem>>) -> ChildSlot,
) -> u32 {
    reset_layout_runtime();
    let read = signal(0u32);
    let builds = Rc::new(Cell::new(0));
    let counted = Rc::clone(&builds);
    let slot = region(Rc::new(move || {
        read.get();
        counted.set(counted.get() + 1);
        leaf10()
    }));
    let _host = Container::from_slots(LayoutStyle::new().flex_row(), vec![slot]).unwrap();
    read.set(1);
    read.set(2);
    builds.get()
}

fn a_new_branch_every_run() -> impl Fn() -> u32 {
    let runs = Cell::new(0);
    move || {
        runs.set(runs.get() + 1);
        runs.get()
    }
}

/// As a view writes an `if let`, where every run of the source names a branch of its own.
#[test]
fn a_branch_is_not_built_again_by_what_it_read_while_it_was_built() {
    let builds = builds_after_what_they_read_changed(|build| {
        let run = a_new_branch_every_run();
        fragment_branches(
            Outgoing::PlayingTheirExits,
            move || (run(), ()),
            move |_| Ok(vec![ChildSlot::stat(build())]),
        )
    });
    assert_eq!(builds, 1);
}

#[test]
fn a_fragment_item_is_not_built_again_by_what_it_read_while_it_was_built() {
    let builds = builds_after_what_they_read_changed(|build| {
        let build = move |_| Ok(vec![build()]);
        let run = a_new_branch_every_run();
        fragment(move || vec![run()], |run: &u32| *run, build, 0.0)
    });
    assert_eq!(builds, 1);
}

#[test]
fn an_edited_item_wakes_only_its_own_row_of_a_fragment() {
    reset_layout_runtime();
    for by_key in [true, false] {
        let items = signal((0..100u32).map(|at| (at, 0u32)).collect::<Vec<_>>());
        let runs: Rc<Cell<usize>> = Rc::default();
        let counted = Rc::clone(&runs);
        let row = move |held: ReadSignal<(u32, u32)>| {
            let counted = Rc::clone(&counted);
            effect(move || {
                held.get();
                counted.set(counted.get() + 1);
            });
            Ok(vec![leaf10()])
        };
        let source = move || items.get();
        let rows = match by_key {
            true => fragment(source, |row: &(u32, u32)| row.0, row, 0.0),
            false => fragment_positional(source, row, 0.0),
        };
        let _container = Container::from_slots(LayoutStyle::new().flex_column(), vec![rows]);
        assert_eq!(runs.take(), 100);

        items.update(|rows| rows[40].1 = 7);

        assert_eq!(runs.take(), 1, "by key: {by_key}");
    }
}

/// What follows state by itself is nobody else's to follow: a value holding one never changes with what it reads.
#[test]
fn building_what_follows_state_by_itself_is_not_reading_state() {
    type Builds = (&'static str, fn(RwSignal<bool>));
    let parts: [Builds; 4] = [
        ("a branch", |on| {
            let _ = branches(move || (on.get(), ()), |_| Ok(vec![])).unwrap();
        }),
        ("a run of text", |on| {
            let _ = crate::text_runs(|runs| runs.branch(move || (on.get(), ()), |_, _| Ok(())));
        }),
        ("a selectable box", |on| {
            let _ = Container::new(LayoutStyle::new(), vec![])
                .unwrap()
                .selectable(move || on.get());
        }),
        ("a picture sized by its artwork", |on| {
            let artwork = move || {
                on.get();
                crate::ImageSource::Failed
            };
            let _ = crate::Image::new(
                LayoutStyle::new().width(10.0),
                artwork,
                String::new,
                Default::default,
            )
            .unwrap();
        }),
    ];
    for (part, build) in parts {
        reset_layout_runtime();
        let on = signal(true);
        let ((_, read), _built) = crate::OwnedBuild::run(|| reads_state(|| build(on)));
        assert!(!read, "{part}");
    }
}

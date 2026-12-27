use std::collections::HashMap;
use std::time::Duration;

use layout_core::{AlignItems, AvailableSpace, SizeDimension};
use motion_core::{Easing, tween};
use ui_tree::Component;

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, layout_signal, relayout_if_dirty, reset_layout_runtime};
use crate::test_support::{Failure, live, stateful_leaf, tick_at};
use crate::{StyledContainer, Transition};

const WIDTH: f32 = 300.0;
const HEIGHT: f32 = 200.0;
const EXIT: Duration = Duration::from_millis(200);

/// The boxes a view builds, each known by a name, so a test reads where it stands beside the others.
#[derive(Clone, Default)]
struct Boxes(Rc<RefCell<HashMap<String, NodeId>>>);

impl Boxes {
    /// A box called `name`, with what counts as `name` from now on where one was before.
    fn sized(&self, name: impl ToString, style: LayoutStyle) -> ChildSlot {
        self.standing(name, style, |plain| plain)
    }

    fn standing(
        &self,
        name: impl ToString,
        style: LayoutStyle,
        dressed: impl FnOnce(StyledContainer) -> StyledContainer,
    ) -> ChildSlot {
        let made =
            StyledContainer::new(style, |_| renderer_core::RectStyle::default(), vec![]).unwrap();
        let made = dressed(made);
        self.0
            .borrow_mut()
            .insert(name.to_string(), made.layout_node());
        ChildSlot::stat(box_item(made))
    }

    fn leaf(&self, name: impl ToString) -> ChildSlot {
        self.sized(name, LayoutStyle::new().width(10.0).height(10.0))
    }

    /// A box that fades away as it leaves.
    fn fading(&self, name: impl ToString) -> ChildSlot {
        self.standing(name, LayoutStyle::new().width(10.0).height(10.0), |plain| {
            plain.presence(Transition::fade(tween(EXIT, Easing::Linear)))
        })
    }

    fn node(&self, name: &str) -> NodeId {
        self.0.borrow()[name]
    }

    fn rect(&self, name: &str) -> geometry_core::Rect {
        layout_signal(self.node(name)).unwrap().get()
    }
}

/// A container laid out `WIDTH` by `HEIGHT`, laid out again by [`Page::names`] as it changes.
struct Page {
    container: Container,
    boxes: Boxes,
}

impl Page {
    fn new(style: LayoutStyle, boxes: &Boxes, slots: Vec<ChildSlot>) -> Self {
        let style = style.width(WIDTH).height(HEIGHT);
        let page = Self {
            container: Container::from_slots(style, slots).unwrap(),
            boxes: boxes.clone(),
        };
        compute_layout(
            page.container.layout_node(),
            AvailableSpace::Definite(WIDTH),
            AvailableSpace::Definite(HEIGHT),
        )
        .unwrap();
        page
    }

    /// The names of the boxes the container itself holds, in order.
    fn names(&self) -> Vec<String> {
        relayout_if_dirty();
        let named = self.boxes.0.borrow();
        layout_reactive::children(self.container.layout_node())
            .iter()
            .map(|node| {
                named
                    .iter()
                    .find(|(_, held)| *held == node)
                    .map_or_else(|| "?".to_string(), |(name, _)| name.clone())
            })
            .collect()
    }

    fn drawn(&self) -> usize {
        match self.container.view() {
            RenderNode::Element { children, .. } => match &children[0] {
                RenderNode::Group { children, .. } => children.len(),
                _ => panic!("a container draws a group"),
            },
            RenderNode::Group { children, .. } => children.len(),
            _ => panic!("a container draws a group"),
        }
    }
}

fn when(
    shown: impl Fn() -> bool + 'static,
    build: impl Fn() -> Vec<ChildSlot> + 'static,
) -> ChildSlot {
    either(shown, build, Vec::new)
}

fn either(
    shown: impl Fn() -> bool + 'static,
    then: impl Fn() -> Vec<ChildSlot> + 'static,
    otherwise: impl Fn() -> Vec<ChildSlot> + 'static,
) -> ChildSlot {
    let mut slots = branches(
        move || {
            let shown = shown();
            (shown, shown)
        },
        move |shown| {
            Ok(match shown.peek() {
                true => then(),
                false => otherwise(),
            })
        },
    )
    .unwrap();
    slots.pop().expect("a condition reading state is a region")
}

/// `slots` as a view writes them in `depth` conditions, one in the other.
fn within(depth: usize, slots: Rc<dyn Fn() -> Vec<ChildSlot>>) -> Vec<ChildSlot> {
    match depth {
        0 => slots(),
        _ => {
            let on = signal(true);
            vec![when(
                move || on.get(),
                move || within(depth - 1, Rc::clone(&slots)),
            )]
        }
    }
}

fn play(from: web_time::Instant, until: Duration) {
    let mut at = Duration::ZERO;
    while at <= until {
        tick_at(from + at);
        at += Duration::from_millis(20);
    }
}

/// Everything a container says about its children reaches a box whatever conditions it is written in: how it grows, the percentages it takes, the gap before it, and how it is aligned.
#[test]
fn a_box_is_laid_out_the_same_at_any_depth() {
    reset_layout_runtime();
    let laid_out = |style: &dyn Fn() -> LayoutStyle, depth: usize| {
        let boxes = Boxes::default();
        let mut slots = vec![boxes.leaf("before")];
        slots.extend(within(depth, {
            let boxes = boxes.clone();
            Rc::new(move || {
                vec![
                    boxes.sized("grows", LayoutStyle::new().grow(1.0)),
                    boxes.sized(
                        "half",
                        LayoutStyle::new()
                            .width(SizeDimension::Percent(0.5))
                            .height(20.0),
                    ),
                ]
            })
        }));
        slots.push(boxes.leaf("after"));
        let _page = Page::new(style(), &boxes, slots);
        ["before", "grows", "half", "after"].map(|name| boxes.rect(name))
    };
    let styles: [&dyn Fn() -> LayoutStyle; 3] = [
        &|| LayoutStyle::new().flex_row().gap(6.0),
        &|| LayoutStyle::new().flex_column().gap(6.0),
        &|| LayoutStyle::new().flex_column().align(AlignItems::CENTER),
    ];
    for style in styles {
        let written_plain = laid_out(style, 0);
        for depth in 1..=3 {
            assert_eq!(laid_out(style, depth), written_plain, "{depth} deep");
        }
    }
}

#[test]
fn an_inner_region_that_changes_alone_keeps_its_place_and_rebuilds_nothing_around_it() {
    reset_layout_runtime();
    let boxes = Boxes::default();
    let (outer, inner) = (signal(true), signal(false));
    let builds = Rc::new(Cell::new(0));
    let slots = vec![
        boxes.leaf("first"),
        when(move || outer.get(), {
            let (boxes, builds) = (boxes.clone(), Rc::clone(&builds));
            move || {
                builds.set(builds.get() + 1);
                let within = boxes.clone();
                vec![
                    boxes.leaf("above"),
                    when(
                        move || inner.get(),
                        move || vec![within.leaf("inner"), within.leaf("beside")],
                    ),
                    boxes.leaf("below"),
                ]
            }
        }),
        boxes.leaf("last"),
    ];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    assert_eq!(page.names(), ["first", "above", "below", "last"]);
    let above = boxes.node("above");

    inner.set(true);
    assert_eq!(
        page.names(),
        ["first", "above", "inner", "beside", "below", "last"]
    );
    assert_eq!(page.drawn(), 6, "and all of them are drawn");
    inner.set(false);
    assert_eq!(page.names(), ["first", "above", "below", "last"]);
    assert_eq!(boxes.node("above"), above, "the same box");
    assert_eq!(builds.get(), 1, "the branch around it was built once");

    outer.set(false);
    assert_eq!(page.names(), ["first", "last"]);
}

/// A row holds whatever its loop's body writes, several boxes or a condition of its own, and carries them along as it moves.
#[test]
fn a_row_carries_the_boxes_of_its_own_conditions_as_the_rows_move() {
    reset_layout_runtime();
    let boxes = Boxes::default();
    let rows = signal(vec![1u32, 2, 3]);
    let open = signal(2u32);
    let region = fragment(
        move || rows.get(),
        |row: &u32| *row,
        {
            let boxes = boxes.clone();
            move |row| {
                let row = row.peek();
                let within = boxes.clone();
                Ok(vec![
                    boxes.leaf(format!("row {row}")),
                    when(
                        move || open.get() == row,
                        move || vec![within.leaf(format!("detail {row}"))],
                    ),
                ])
            }
        },
        0.0,
    );
    let page = Page::new(LayoutStyle::column(), &boxes, vec![region]);
    assert_eq!(page.names(), ["row 1", "row 2", "detail 2", "row 3"]);
    let kept = ["row 1", "row 2", "detail 2", "row 3"].map(|name| boxes.node(name));

    rows.set(vec![3, 2, 1]);
    assert_eq!(page.names(), ["row 3", "row 2", "detail 2", "row 1"]);
    assert_eq!(
        ["row 1", "row 2", "detail 2", "row 3"].map(|name| boxes.node(name)),
        kept,
        "none was built again"
    );

    open.set(1);
    assert_eq!(page.names(), ["row 3", "row 2", "row 1", "detail 1"]);
}

/// The room `gap:` leaves stands between rows, whatever each of them holds: once before a row of several boxes, none around one that holds nothing, and the outer loop's where a loop's rows are loops.
#[test]
fn the_gap_of_a_loop_stands_between_what_its_rows_hold() {
    reset_layout_runtime();
    let boxes = Boxes::default();
    let shown = signal(vec!["a", "b", "c"]);
    let region = fragment(
        || vec!["a", "b", "c"],
        |row: &&str| *row,
        {
            let boxes = boxes.clone();
            move |row| {
                let row = row.peek();
                let boxes = boxes.clone();
                Ok(vec![when(
                    move || shown.with(|shown| shown.contains(&row)),
                    move || {
                        let cells = boxes.clone();
                        vec![fragment(
                            || vec![1, 2],
                            |cell: &i32| *cell,
                            move |cell| Ok(vec![cells.leaf(format!("{row}{}", cell.peek()))]),
                            2.0,
                        )]
                    },
                )])
            }
        },
        8.0,
    );
    let page = Page::new(LayoutStyle::column(), &boxes, vec![region]);
    let gaps = || {
        let names = page.names();
        let rects: Vec<_> = names.iter().map(|name| boxes.rect(name)).collect();
        let mut gaps = vec![rects[0].y];
        gaps.extend(
            rects
                .windows(2)
                .map(|pair| pair[1].y - pair[0].y - pair[0].height),
        );
        gaps
    };
    assert_eq!(gaps(), [0.0, 2.0, 8.0, 2.0, 8.0, 2.0]);

    shown.set(vec!["b", "c"]);
    assert_eq!(gaps(), [0.0, 2.0, 8.0, 2.0], "the first shown has none");
    shown.set(vec!["a", "c"]);
    assert_eq!(gaps(), [0.0, 2.0, 8.0, 2.0], "nor does one not there");
}

#[test]
fn an_inner_region_plays_its_exit_where_it_stood() {
    reset_layout_runtime();
    motion_core::reset();
    let boxes = Boxes::default();
    let (outer, inner) = (signal(true), signal(true));
    let slots = vec![when(move || outer.get(), {
        let boxes = boxes.clone();
        move || {
            let within = boxes.clone();
            vec![
                boxes.leaf("above"),
                when(move || inner.get(), move || vec![within.fading("fades")]),
                boxes.leaf("below"),
            ]
        }
    })];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    let start = reactive_core::thread_clock_now();

    inner.set(false);
    play(start, EXIT / 2);
    assert_eq!(page.names(), ["above", "fades", "below"]);
    play(start + EXIT / 2, EXIT);
    assert_eq!(page.names(), ["above", "below"]);
}

/// What an outer region takes out waits for every exit declared in it, however deep, and holds back whatever else it built until then.
#[test]
fn an_outer_region_waits_for_the_exits_of_the_regions_in_it() {
    reset_layout_runtime();
    motion_core::reset();
    let boxes = Boxes::default();
    let outer = signal(true);
    let nested = boxes.clone();
    let slots = vec![
        when(
            move || outer.get(),
            move || {
                let deep = nested.clone();
                let mut slots = vec![nested.leaf("plain")];
                slots.extend(within(2, Rc::new(move || vec![deep.fading("fades")])));
                slots
            },
        ),
        boxes.leaf("after"),
    ];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    let baseline = live();
    let start = reactive_core::thread_clock_now();

    outer.set(false);
    play(start, EXIT / 2);
    assert_eq!(page.names(), ["plain", "fades", "after"]);

    outer.set(true);
    assert_eq!(page.names(), ["plain", "fades", "after"], "turned back");
    play(start + EXIT / 2, EXIT * 2);
    assert_eq!(page.names(), ["plain", "fades", "after"], "for good");

    outer.set(false);
    play(start + EXIT * 3, EXIT * 2);
    assert_eq!(page.names(), ["after"]);
    outer.set(true);
    assert_eq!(live(), baseline, "each exit freed what it took out");
}

/// A box an inner region was already taking out goes on leaving when the region around it leaves and comes back.
#[test]
fn a_box_leaving_for_its_own_reason_does_not_come_back_with_the_region_around_it() {
    reset_layout_runtime();
    motion_core::reset();
    let boxes = Boxes::default();
    let (outer, inner) = (signal(true), signal(true));
    let nested = boxes.clone();
    let slots = vec![when(
        move || outer.get(),
        move || {
            let within = nested.clone();
            vec![
                nested.fading("stays"),
                when(move || inner.get(), move || vec![within.fading("goes")]),
            ]
        },
    )];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    let start = reactive_core::thread_clock_now();

    inner.set(false);
    outer.set(false);
    play(start, EXIT / 4);
    outer.set(true);
    assert_eq!(page.names(), ["stays", "goes"]);
    play(start + EXIT / 4, EXIT * 2);
    assert_eq!(page.names(), ["stays"]);
}

#[test]
fn a_swapped_branch_takes_the_regions_in_it_out_at_once() {
    reset_layout_runtime();
    motion_core::reset();
    let boxes = Boxes::default();
    let (form, inner) = (signal(0u8), signal(true));
    let nested = boxes.clone();
    let slots = swapped_branches(
        move || (form.get(), form.get()),
        move |form| {
            let (form, within) = (form.peek(), nested.clone());
            Ok(vec![when(
                move || inner.get(),
                move || vec![within.fading(format!("form {form}"))],
            )])
        },
    )
    .unwrap();
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    assert_eq!(page.names(), ["form 0"]);

    form.set(1);
    assert_eq!(page.names(), ["form 1"]);
    play(reactive_core::thread_clock_now(), EXIT * 2);
    inner.set(false);
    assert_eq!(page.names(), ["form 1"], "its own condition plays the exit");
}

/// What a region shows after its container was plays its entrance, however deep, and what a page opens with does not.
#[test]
fn what_an_inner_region_builds_later_plays_its_entrance() {
    reset_layout_runtime();
    motion_core::reset();
    let entered = |opens_with: bool| {
        let boxes = Boxes::default();
        let shown = signal(opens_with);
        let arrived = Rc::new(Cell::new(false));
        let told = Rc::clone(&arrived);
        let nested = boxes.clone();
        let _page = Page::new(
            LayoutStyle::column(),
            &boxes,
            vec![when(
                move || shown.get(),
                move || {
                    let (deep, told) = (nested.clone(), Rc::clone(&told));
                    within(
                        2,
                        Rc::new(move || {
                            let told = Rc::clone(&told);
                            vec![deep.standing(
                                "enters",
                                LayoutStyle::new().width(10.0).height(10.0),
                                move |plain| {
                                    plain
                                        .presence(Transition::fade(tween(EXIT, Easing::Linear)))
                                        .on_arrived(move || told.set(true))
                                },
                            )]
                        }),
                    )
                },
            )],
        );
        let start = reactive_core::thread_clock_now();
        shown.set(true);
        play(start, EXIT / 2);
        let halfway = arrived.get();
        play(start + EXIT / 2, EXIT);
        (halfway, arrived.get())
    };
    assert_eq!(entered(false), (false, true), "shown later");
    assert_eq!(entered(true), (true, true), "there from the start");
}

#[test]
fn a_control_keeps_the_keyboard_while_the_regions_beside_it_change() {
    reset_layout_runtime();
    crate::focus::clear();
    let boxes = Boxes::default();
    let (outer, inner, rows) = (signal(true), signal(false), signal(vec![1u32, 2]));
    let nested = boxes.clone();
    let slots = vec![when(
        move || outer.get(),
        move || {
            let (within, listed) = (nested.clone(), nested.clone());
            vec![
                when(move || inner.get(), move || vec![within.leaf("inner")]),
                fragment(
                    move || rows.get(),
                    |row: &u32| *row,
                    move |row| {
                        Ok(vec![listed.standing(
                            row.peek(),
                            LayoutStyle::new().width(10.0).height(10.0),
                            |plain| plain.stop(platform_core::Role::Button).on_press(|_| {}),
                        )])
                    },
                    0.0,
                ),
            ]
        },
    )];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    crate::focus::focus_next();
    let focused = crate::focus::current();
    assert!(focused.is_some());

    inner.set(true);
    rows.set(vec![2, 1]);
    assert_eq!(page.names(), ["inner", "2", "1"]);
    assert_eq!(crate::focus::current(), focused);

    outer.set(false);
    assert_eq!(crate::focus::current(), None, "gone with its control");
}

#[test]
fn a_nested_region_leaves_nothing_behind() {
    reset_layout_runtime();
    let boxes = Boxes::default();
    let (outer, inner, rows) = (signal(false), signal(true), signal(vec![1u32]));
    let leaf = || ChildSlot::stat(stateful_leaf(Failure::None).unwrap());
    let slots = vec![when(
        move || outer.get(),
        move || {
            vec![
                leaf(),
                when(
                    move || inner.get(),
                    move || {
                        vec![
                            leaf(),
                            fragment(
                                move || rows.get(),
                                |row: &u32| *row,
                                move |_| Ok(vec![leaf(), leaf()]),
                                4.0,
                            ),
                        ]
                    },
                ),
            ]
        },
    )];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    let baseline = live();
    for _ in 0..3 {
        outer.set(true);
        assert_eq!(page.drawn(), 4);
        rows.set(vec![1, 2, 3]);
        assert_eq!(page.drawn(), 8);
        inner.set(false);
        assert_eq!(page.drawn(), 1);
        inner.set(true);
        rows.set(vec![1]);
        outer.set(false);
        assert_eq!(page.drawn(), 0);
        assert_eq!(live(), baseline);
    }
}

#[test]
fn a_nested_build_that_fails_leaves_nothing_behind() {
    reset_layout_runtime();
    let boxes = Boxes::default();
    let rows = signal(Vec::<Failure>::new());
    let slots = vec![fragment(
        move || rows.get(),
        |row: &Failure| *row as u32,
        |row| {
            let failure = row.peek();
            Ok(vec![
                ChildSlot::stat(stateful_leaf(Failure::None)?),
                within(
                    2,
                    Rc::new(move || vec![ChildSlot::stat(stateful_leaf(failure).unwrap())]),
                )
                .pop()
                .unwrap(),
            ])
        },
        0.0,
    )];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    let baseline = live();
    for failure in [Failure::Panic, Failure::Err] {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            rows.set(vec![Failure::None, failure]);
        }));
        assert!(outcome.is_err(), "no boundary caught it");
        assert_eq!(page.drawn(), 0, "what stood before stands");
        assert_eq!(live(), baseline);
    }
}

/// One write that takes a branch out and changes what a region in it reads leaves the region with nowhere to stand, whichever hears of it first.
#[test]
fn a_change_that_takes_a_branch_out_may_change_the_regions_in_it_too() {
    reset_layout_runtime();
    let boxes = Boxes::default();
    let chosen = signal(Some(3u32));
    let nested = boxes.clone();
    let slots = vec![
        when(
            move || chosen.get().is_some(),
            move || {
                let within = nested.clone();
                vec![fragment(
                    move || (0..chosen.get().unwrap_or(7)).collect(),
                    |row: &u32| *row,
                    move |row| Ok(vec![within.leaf(row.peek())]),
                    0.0,
                )]
            },
        ),
        boxes.leaf("after"),
    ];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    assert_eq!(page.names(), ["0", "1", "2", "after"]);
    let with_rows = live();
    chosen.set(None);
    assert_eq!(page.names(), ["after"]);
    chosen.set(Some(3));
    assert_eq!(live(), with_rows);
}

/// A region deep in a container of a fixed size has that container laid out again and nothing outside it.
#[test]
fn a_nested_change_lays_out_nothing_past_its_container() {
    reset_layout_runtime();
    let boxes = Boxes::default();
    let inner = signal(false);
    let nested = boxes.clone();
    let host = Container::from_slots(
        LayoutStyle::column().width(100.0).height(100.0),
        within(
            2,
            Rc::new(move || {
                let deep = nested.clone();
                vec![when(move || inner.get(), move || vec![deep.leaf("inner")])]
            }),
        ),
    )
    .unwrap();
    let page = Page::new(
        LayoutStyle::column(),
        &boxes,
        vec![
            boxes.leaf("before"),
            ChildSlot::stat(box_item(host)),
            boxes.leaf("after"),
        ],
    );
    let after = boxes.rect("after");
    let passes = layout_reactive::layout_passes();

    inner.set(true);
    let _ = page.names();
    assert_eq!(layout_reactive::layout_passes(), passes + 1);
    assert_eq!(boxes.rect("after"), after);
    assert_eq!(boxes.rect("inner").width, 10.0);
}

/// One change that has a region build something and then takes out the container it stands in leaves nothing of what it built.
#[test]
fn what_a_region_builds_as_its_container_goes_is_freed_with_the_container() {
    reset_layout_runtime();
    let boxes = Boxes::default();
    let (outer, inner) = (signal(false), signal(false));
    let nested = boxes.clone();
    let slots = vec![when(
        move || outer.get(),
        move || {
            let within = nested.clone();
            let held = vec![when(
                move || inner.get(),
                move || vec![within.leaf("inner")],
            )];
            let held = Container::from_slots(LayoutStyle::column(), held).unwrap();
            vec![ChildSlot::stat(box_item(held))]
        },
    )];
    let page = Page::new(LayoutStyle::column(), &boxes, slots);
    let nodes = layout_reactive::live_node_count();
    outer.set(true);
    reactive_core::batch(|| {
        inner.set(true);
        outer.set(false);
    });
    assert_eq!(page.drawn(), 0);
    assert_eq!(layout_reactive::live_node_count(), nodes);
}

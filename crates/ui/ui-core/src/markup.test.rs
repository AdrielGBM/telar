use std::cell::RefCell;

use layout_core::{LayoutError, LayoutStyle};
use reactive_core::{ReadSignal, signal};

use super::*;
use crate::context::{NodeId, reset_layout_runtime};
use crate::reactive_list::ReactiveList;

thread_local! {
    static NAMES: RefCell<Vec<(NodeId, &'static str)>> = const { RefCell::new(Vec::new()) };
}

/// A box that the outline names `name`.
fn named(name: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let item = Container::new(LayoutStyle::new(), Vec::new())?;
    NAMES.with(|names| names.borrow_mut().push((item.layout_node(), name)));
    Ok(Box::new(item))
}

fn reset() {
    reset_layout_runtime();
    NAMES.with(|names| names.borrow_mut().clear());
}

/// How `node` nests what it holds: a named box by its name, any other box as the outlines of what it holds in brackets.
fn outline(node: NodeId) -> String {
    let name = NAMES.with(|names| {
        names
            .borrow()
            .iter()
            .find(|(named, _)| *named == node)
            .map(|(_, name)| *name)
    });
    match name {
        Some(name) => name.to_string(),
        None => {
            let held: Vec<String> = layout_reactive::children(node)
                .into_iter()
                .map(outline)
                .collect();
            format!("[{}]", held.join(" "))
        }
    }
}

/// The outline of what `children` builds, placed in a box of its own.
fn placed(children: &Children) -> (Container, String) {
    let host = Container::new(LayoutStyle::new(), children.build().unwrap()).unwrap();
    let shape = outline(host.layout_node());
    (host, shape)
}

fn called(sink: &mut ChildrenSink, name: &'static str) -> Result<(), LayoutError> {
    MarkupCall::call(sink, name, named)
}

#[test]
fn calls_build_the_items_a_recipe_would_build() {
    reset();
    let described: Children = markup(|sink| {
        called(sink, "a")?;
        MarkupNode::node(sink, named("b")?);
        MarkupNode::nodes(sink, vec![named("c")?, named("d")?]);
        Ok(())
    });
    let today = Children::new(|| {
        let mut children = vec![box_item(named("a")?), box_item(named("b")?)];
        children.extend(vec![named("c")?, named("d")?]);
        Ok(children)
    });

    let (_described, shape) = placed(&described);
    let (_today, expected) = placed(&today);
    assert_eq!(shape, "[a b c d]");
    assert_eq!(shape, expected);
}

/// A recipe runs again at every build, as a dropdown remaking its rows on each open needs.
#[test]
fn a_described_recipe_builds_afresh_each_time() {
    reset();
    let described: Children = markup(|sink| called(sink, "a"));
    assert_eq!(described.build().unwrap().len(), 1);
    assert_eq!(described.build().unwrap().len(), 1);
}

fn letter(at: u8) -> &'static str {
    ["a", "b", "c", "d"][at as usize]
}

#[test]
fn a_keyed_loop_builds_and_follows_the_rows_a_reactive_list_would() {
    reset();
    let items = signal(vec![0u8, 1]);
    let described: Children = markup(move |sink| {
        MarkupEach::each(
            sink,
            move || items.get(),
            |at: &u8| *at,
            |sink, at| {
                called(sink, letter(at))?;
                if at == 1 {
                    called(sink, "d")?;
                }
                Ok(())
            },
            0.0,
        )
    });
    let today = Children::new(move || {
        let list = ReactiveList::new(
            move || items.get(),
            |at: &u8| *at,
            |at| match at {
                1 => Ok(box_item(Container::new(
                    LayoutStyle::new().flex_column(),
                    vec![box_item(named(letter(at))?), box_item(named("d")?)],
                )?)),
                _ => Ok(box_item(named(letter(at))?)),
            },
            0.0,
        )?;
        Ok(vec![box_item(list)])
    });

    let (described_host, shape) = placed(&described);
    let (today_host, expected) = placed(&today);
    assert_eq!(shape, "[[a [b d]]]");
    assert_eq!(shape, expected);

    items.set(vec![2, 1]);
    assert_eq!(outline(described_host.layout_node()), "[[c [b d]]]");
    assert_eq!(
        outline(described_host.layout_node()),
        outline(today_host.layout_node())
    );
}

#[test]
fn a_keyless_loop_follows_its_items_as_a_positional_list_would() {
    reset();
    let items = signal(vec![0u8, 1]);
    let row = |at: ReadSignal<u8>| named(letter(at.get()));
    let described: Children = markup(move |sink| {
        MarkupPositional::each_positional(
            sink,
            move || items.get(),
            move |sink, at| {
                MarkupNode::node(sink, row(at)?);
                Ok(())
            },
            0.0,
        )
    });
    let today = Children::new(move || {
        let list = ReactiveList::positional(move || items.get(), row, 0.0)?;
        Ok(vec![box_item(list)])
    });

    let (described_host, shape) = placed(&described);
    let (today_host, expected) = placed(&today);
    assert_eq!(shape, "[[a b]]");
    assert_eq!(shape, expected);

    items.set(vec![0, 1, 2]);
    assert_eq!(
        outline(described_host.layout_node()),
        outline(today_host.layout_node())
    );
}

#[test]
fn a_branch_reading_state_among_placed_items_rebuilds_in_one_region_holding_what_it_built() {
    reset();
    let shown = signal(true);
    let described: Children = markup(move |sink| {
        called(sink, "a")?;
        MarkupFlow::branch(
            sink,
            move || shown.get(),
            move |sink| match shown.get() {
                true => {
                    called(sink, "b")?;
                    called(sink, "c")
                }
                false => called(sink, "d"),
            },
        )
    });
    let (described_host, shape) = placed(&described);
    assert_eq!(shape, "[a [b c]]");

    shown.set(false);
    assert_eq!(outline(described_host.layout_node()), "[a [d]]");
}

#[test]
fn a_branch_reading_no_state_is_built_in_place() {
    reset();
    let described: Children = markup(|sink| {
        MarkupFlow::branch(
            sink,
            || true,
            |sink| {
                called(sink, "a")?;
                called(sink, "b")
            },
        )
    });
    let (_described, shape) = placed(&described);
    assert_eq!(shape, "[a b]");
}

/// Inside a loop's row a branch reconciles into the row's own box, as it does inside a `col`, rather than boxing itself.
#[test]
fn a_branch_inside_a_row_is_spliced_into_the_row() {
    reset();
    let shown = signal(true);
    let described: Children = markup(move |sink| {
        MarkupEach::each(
            sink,
            || vec![0u8],
            |at: &u8| *at,
            move |sink, at| {
                called(sink, letter(at))?;
                MarkupFlow::branch(
                    sink,
                    move || shown.get(),
                    move |sink| match shown.get() {
                        true => called(sink, "b"),
                        false => Ok(()),
                    },
                )
            },
            0.0,
        )
    });
    let today = Children::new(move || {
        let list = ReactiveList::new(
            || vec![0u8],
            |at: &u8| *at,
            move |at| {
                let region = fragment_branches(
                    move || vec![shown.get()],
                    |truth: &bool| *truth,
                    move |_| match shown.get() {
                        true => Ok(vec![ChildSlot::stat(box_item(named("b")?))]),
                        false => Ok(Vec::new()),
                    },
                    0.0,
                );
                let slots = vec![ChildSlot::stat(box_item(named(letter(at))?)), region];
                Ok(box_item(Container::from_slots(
                    LayoutStyle::new().flex_column(),
                    slots,
                )?))
            },
            0.0,
        )?;
        Ok(vec![box_item(list)])
    });

    let (described_host, shape) = placed(&described);
    let (today_host, expected) = placed(&today);
    assert_eq!(shape, "[[[a b]]]");
    assert_eq!(shape, expected);

    shown.set(false);
    assert_eq!(outline(described_host.layout_node()), "[[[a]]]");
    assert_eq!(
        outline(described_host.layout_node()),
        outline(today_host.layout_node())
    );
}

#[test]
fn a_match_over_a_reading_among_placed_items_rebuilds_its_arm_in_one_region_holding_it() {
    reset();
    let mode = signal(0u8);
    let described: Children = markup(move |sink| {
        MarkupFlow::choose(
            sink,
            move || mode.get(),
            |at: &u8| *at,
            |sink, at| match at {
                0 => called(sink, "a"),
                _ => {
                    called(sink, "b")?;
                    called(sink, "c")
                }
            },
        )
    });
    let (described_host, shape) = placed(&described);
    assert_eq!(shape, "[[a]]");

    mode.set(1);
    assert_eq!(outline(described_host.layout_node()), "[[b c]]");
}

#[test]
fn a_call_with_keys_of_its_own_holds_the_item_its_keys_made() {
    reset();
    let described: Children = markup(|sink| {
        MarkupCallKeys::call_with_keys(sink, "a", named, |_| named("keyed"))?;
        called(sink, "b")
    });
    let (_described, shape) = placed(&described);
    assert_eq!(shape, "[keyed b]");
}

#[test]
fn a_loop_without_a_key_builds_its_rows_in_place_as_a_branch_does() {
    reset();
    let described: Children = markup(|sink| {
        MarkupFlow::repeat(
            sink,
            || (),
            |sink| {
                for name in ["a", "b"] {
                    called(sink, name)?;
                }
                Ok(())
            },
        )
    });
    let (_described, shape) = placed(&described);
    assert_eq!(shape, "[a b]");
}

/// The rows a `virtual` loop shows in a scroll 100px tall, windowed as `window` says over that scroll's viewport, written before a call named `after`.
fn windowed_rows(window: fn(ScrollViewport) -> RowWindow, keyed: bool) -> String {
    reset();
    let mut content = None;
    let (scroll, _built) = crate::OwnedBuild::run(|| {
        crate::scroll_area::LayoutScrollArea::new_with(
            LayoutStyle::new().width(100.0).height(100.0),
            |viewport| {
                let window = window(viewport);
                let described: Children = markup(move |sink| {
                    let source = || vec!["x", "y"];
                    match keyed {
                        true => MarkupVirtual::windowed(
                            sink,
                            window.clone(),
                            source,
                            |name| *name,
                            called,
                        )?,
                        false => MarkupVirtualPositional::windowed_positional(
                            sink,
                            window.clone(),
                            source,
                            |sink, name: ReadSignal<&'static str>| called(sink, name.peek()),
                        )?,
                    }
                    called(sink, "after")
                });
                let host = Container::new(LayoutStyle::new().flex_column(), described.build()?)?;
                content = Some(host.layout_node());
                Ok(box_item(host))
            },
        )
        .unwrap()
    });
    crate::context::compute_layout(
        scroll.layout_node(),
        layout_core::AvailableSpace::Definite(100.0),
        layout_core::AvailableSpace::Definite(100.0),
    )
    .unwrap();
    for _ in 0..8 {
        crate::context::relayout_if_dirty();
    }
    outline(content.expect("the scroll built its content"))
}

#[test]
fn a_virtual_loop_is_windowed_by_the_sink_where_it_stands() {
    let fixed = |viewport| RowWindow::Fixed {
        viewport,
        row_height: 20.0,
    };
    let measured = |viewport| RowWindow::Measured {
        rows: crate::virtual_list::VirtualRows::new(viewport, 20.0),
        overscan: 0.0,
    };
    for (window, keyed) in [
        (fixed as fn(_) -> _, true),
        (fixed, false),
        (measured, true),
        (measured, false),
    ] {
        let shape = windowed_rows(window, keyed);
        let (row, after) = (shape.find('y'), shape.find("after"));
        assert!(
            row.is_some() && row < after,
            "keyed {keyed}: the rows come where the loop stands, before what follows it: {shape}"
        );
    }
}

fn square(sink: &mut ChildrenSink) -> Result<(), LayoutError> {
    MarkupNode::node(
        sink,
        Container::new(LayoutStyle::new().width(10.0).height(10.0), Vec::new())?,
    );
    Ok(())
}

/// Lays `described` out in a row as a component places it, and asserts the region it holds puts what it built side by side: on one line, the second after the first.
fn assert_laid_out_by_the_row_holding_it(described: Children) {
    let host = Container::new(LayoutStyle::new().flex_row(), described.build().unwrap()).unwrap();
    crate::compute_layout(
        host.layout_node(),
        layout_core::AvailableSpace::Definite(100.0),
        layout_core::AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let region = layout_reactive::children(host.layout_node())[0];
    let built: Vec<_> = layout_reactive::children(region)
        .into_iter()
        .map(|item| crate::layout_signal(item).unwrap().get())
        .collect();
    assert_eq!(built.len(), 2);
    assert_eq!(built[0].y, built[1].y, "what it built stands on one line");
    assert!(
        built[1].x >= built[0].x + built[0].width,
        "the second stands after the first"
    );
}

/// A component lays out what a loop in its content builds as if the loop's rows were written there: side by side in a row, not stacked in a column of the loop's own.
#[test]
fn a_loop_among_the_items_a_component_places_is_laid_out_by_the_box_holding_them() {
    reset();
    let items = signal(vec![0u8, 1]);
    assert_laid_out_by_the_row_holding_it(markup(move |sink| {
        MarkupEach::each(
            sink,
            move || items.get(),
            |at: &u8| *at,
            |sink, _| square(sink),
            0.0,
        )
    }));
}

/// A reading `if` among a component's content is laid out as what it builds would be written there, as a loop is.
#[test]
fn a_reading_branch_among_the_items_a_component_places_is_laid_out_by_the_box_holding_them() {
    reset();
    let shown = signal(true);
    assert_laid_out_by_the_row_holding_it(markup(move |sink| {
        MarkupFlow::branch(
            sink,
            move || shown.get(),
            |sink| {
                square(sink)?;
                square(sink)
            },
        )
    }));
}

/// A reading `match` among a component's content is laid out as its arm would be written there, as a loop is.
#[test]
fn a_reading_match_among_the_items_a_component_places_is_laid_out_by_the_box_holding_them() {
    reset();
    let mode = signal(0u8);
    assert_laid_out_by_the_row_holding_it(markup(move |sink| {
        MarkupFlow::choose(
            sink,
            move || mode.get(),
            |at: &u8| *at,
            |sink, _| {
                square(sink)?;
                square(sink)
            },
        )
    }));
}

/// What placing the one item `described` builds with `place` answers, as a call placing a component that passes `described` on as its root does.
fn placing(
    described: &Children,
    place: impl Fn(LayoutStyle) -> LayoutStyle + 'static,
) -> Result<(), LayoutError> {
    let mut built = described.build().unwrap();
    assert_eq!(built.len(), 1, "the region is the one item built");
    let root = built.pop().unwrap();
    crate::place_item(root.layout_node(), place)
}

/// Sizing or growing a region among the items a component places would say nothing, as it takes no part in layout: the build fails naming the region, and only whether it is shown is taken.
fn assert_placing_refused_naming(described: Children, name: &str) {
    let refused = placing(&described, |style| style.flex_grow(1.0))
        .expect_err("a placement the region would ignore is refused");
    assert!(
        refused.to_string().contains(name),
        "the error names {name}: {refused}"
    );
    placing(&described, |style| style.shown(false)).expect("whether it is shown is taken");
}

#[test]
fn placing_a_loop_among_the_items_a_component_places_is_refused_naming_it() {
    reset();
    let items = signal(vec![0u8, 1]);
    assert_placing_refused_naming(
        markup(move |sink| {
            MarkupEach::each(
                sink,
                move || items.get(),
                |at: &u8| *at,
                |sink, _| square(sink),
                0.0,
            )
        }),
        "a loop",
    );
}

#[test]
fn placing_a_reading_branch_among_the_items_a_component_places_is_refused_naming_it() {
    reset();
    let shown = signal(true);
    assert_placing_refused_naming(
        markup(move |sink| MarkupFlow::branch(sink, move || shown.get(), square)),
        "a reading `if` or `match`",
    );
}

#[test]
fn placing_a_reading_match_among_the_items_a_component_places_is_refused_naming_it() {
    reset();
    let mode = signal(0u8);
    assert_placing_refused_naming(
        markup(move |sink| {
            MarkupFlow::choose(
                sink,
                move || mode.get(),
                |at: &u8| *at,
                |sink, _| square(sink),
            )
        }),
        "a reading `match`",
    );
}

/// A branch that reads nothing builds what it holds where it stands, so the item a caller places is that item, laid out as any other.
#[test]
fn placing_what_a_branch_reading_nothing_builds_is_taken() {
    reset();
    let described: Children = markup(|sink| MarkupFlow::branch(sink, || true, square));
    placing(&described, |style| style.flex_grow(1.0)).expect("a box laid out takes a placement");
}

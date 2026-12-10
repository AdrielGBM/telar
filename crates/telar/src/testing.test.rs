use std::cell::Cell;
use std::rc::Rc;

use layout_core::LayoutStyle;
use renderer_core::{RectStyle, ShapeStyle};
use ui_core::{FixedLayer, StyledContainer, box_item};

use super::*;

fn plain(style: LayoutStyle, children: Vec<Box<dyn ui_core::LayoutItem>>) -> StyledContainer {
    StyledContainer::new(style, |_| RectStyle::default(), children).expect("a box builds")
}

/// A page box the whole surface tall, with a bar fixed over its top 40 pixels.
fn page_under_a_bar(hovered: &Rc<Cell<bool>>) -> Scoped<ComponentList> {
    ui_core::reset_layout_runtime();
    let hovered = Rc::clone(hovered);
    let tree = mount(
        move || {
            let page = plain(LayoutStyle::new().width(200.0).height(200.0), vec![])
                .on_hover(move |now| hovered.set(now));
            let bar = plain(LayoutStyle::new().width(200.0).height(40.0), vec![]);
            let layer =
                FixedLayer::new(LayoutStyle::new().flex_column(), || Ok(vec![box_item(bar)]))
                    .expect("a layer builds");
            plain(
                LayoutStyle::new().flex_column().width(200.0).height(200.0),
                vec![box_item(page), box_item(layer)],
            )
        },
        200,
        200,
    );
    crate::relayout_if_dirty();
    tree
}

#[test]
fn a_page_box_hears_the_pointer_leave_it_for_a_bar_fixed_over_it() {
    let hovered = Rc::new(Cell::new(false));
    let mut tree = page_under_a_bar(&hovered);

    route(&mut tree, &moved(100.0, 120.0));
    assert!(
        hovered.get(),
        "precondition: the page box is under the pointer"
    );

    route(&mut tree, &moved(100.0, 20.0));
    assert!(
        !hovered.get(),
        "the bar took the move, and the page box under it heard the pointer go"
    );

    route(&mut tree, &moved(100.0, 120.0));
    assert!(hovered.get(), "and hears it come back");
}

#[test]
fn dropping_what_scoped_built_stops_the_effects_it_started() {
    let source = crate::signal(0u32);
    let runs = Rc::new(Cell::new(0u32));
    let built = scoped(|| {
        let runs = Rc::clone(&runs);
        crate::effect(move || {
            source.get();
            runs.set(runs.get() + 1);
        })
    });
    source.set(1);
    assert_eq!(runs.get(), 2, "precondition: the effect follows its source");

    drop(built);
    source.set(2);
    assert_eq!(runs.get(), 2);
}

#[test]
fn a_scoped_box_laid_out_again_after_its_build_leaves_no_node_behind_once_dropped() {
    ui_core::reset_layout_runtime();
    let built = scoped(|| plain(LayoutStyle::new().width(40.0).height(20.0), vec![]));
    let node = built.layout_node();
    lay_out(node, 200.0, 100.0);
    let wide = lay_out_row(node, 300.0, 100.0);
    assert_eq!((wide.width, wide.height), (40.0, 20.0));

    drop(built);
    assert_eq!(live_node_count(), 0);
    ui_core::reset_layout_runtime();
}

fn inked(style: LayoutStyle) -> StyledContainer {
    StyledContainer::new(
        style,
        |_| RectStyle::default().with_fill(crate::Color::BLACK),
        vec![],
    )
    .expect("a box builds")
}

#[test]
fn a_box_is_drawn_as_opaque_as_every_layer_around_it_and_its_own() {
    ui_core::reset_layout_runtime();
    let (inner, faded, beside) = (
        inked(LayoutStyle::new().width(10.0).height(10.0)),
        inked(LayoutStyle::new().width(10.0).height(10.0)).with_opacity(|| 0.5),
        inked(LayoutStyle::new().width(10.0).height(10.0)),
    );
    let (inner_node, faded_node, beside_node) = (
        inner.layout_node(),
        faded.layout_node(),
        beside.layout_node(),
    );
    let tree = mount(
        move || {
            let around =
                plain(LayoutStyle::new().flex_column(), vec![box_item(inner)]).with_opacity(|| 0.5);
            plain(
                LayoutStyle::new().flex_column().width(100.0).height(100.0),
                vec![box_item(around), box_item(faded), box_item(beside)],
            )
        },
        100,
        100,
    );
    crate::relayout_if_dirty();
    let commands = tree.commands();

    assert_eq!(drawn_opacity(&commands, inner_node), Some(0.5));
    assert_eq!(drawn_opacity(&commands, faded_node), Some(0.5));
    assert_eq!(drawn_opacity(&commands, beside_node), Some(1.0));
}

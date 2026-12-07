use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Delivery, Event, Key, ModifiersState, NamedKey};
use reactive_core::signal;
use renderer_core::RectStyle;
use ui_tree::ComponentList;

use super::*;
use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{absolute_rect, compute_layout, reset_layout_runtime, set_direction};
use crate::focus::{self, FocusId, Role};
use crate::layout_item::{LayoutItem, box_item};
use crate::roving::{RovingAxis, RovingGroup};
use crate::styled_container::StyledContainer;

/// A row of three radios walked by the arrows, and the box it is laid out in.
struct Radios {
    row: Container,
    items: Vec<FocusId>,
}

fn radios() -> Radios {
    let host = signal(None);
    let group: RovingGroup = RovingGroup::new(RovingAxis::Horizontal, move || host.get());
    let chosen = signal(Some(0usize));
    let items: Vec<StyledContainer> = (0..3)
        .map(|at| {
            let held = signal(None);
            let member = group.claim(
                held,
                move || chosen.get() == Some(at),
                move || chosen.set(Some(at)),
                (),
            );
            let item = StyledContainer::new(
                LayoutStyle::new().width(40.0).height(30.0),
                |_| RectStyle::default(),
                vec![],
            )
            .unwrap()
            .stop(Role::Radio)
            .roving(&group, member);
            held.set(item.focus_id());
            item
        })
        .collect();
    let ids = items.iter().filter_map(StyledContainer::focus_id).collect();
    let row = Container::new(
        LayoutStyle::row(),
        items.into_iter().map(box_item).collect(),
    )
    .unwrap();
    host.set(Some(row.layout_node()));
    Radios { row, items: ids }
}

/// A right-to-left surface holding a row of radios beside a box that reads left to right around a row of its own.
struct Page {
    tree: ComponentList,
    outside: Vec<FocusId>,
    inside: Vec<FocusId>,
    island: NodeId,
}

impl Page {
    fn new() -> Self {
        reset_layout_runtime();
        focus::clear();
        set_direction(Direction::Rtl);
        let outside = radios();
        let inside = radios();
        let island = Container::new(LayoutStyle::new().flex_column(), vec![box_item(inside.row)])
            .unwrap()
            .dir(Direction::Ltr);
        let island_node = island.layout_node();
        let page = Container::new(
            LayoutStyle::new().flex_column().width(400.0),
            vec![box_item(outside.row), box_item(island)],
        )
        .unwrap();
        compute_layout(
            page.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        Self {
            tree: ComponentList::new(page),
            outside: outside.items,
            inside: inside.items,
            island: island_node,
        }
    }

    fn x_of(&self, id: FocusId) -> f32 {
        absolute_rect(focus::node_of(id).unwrap()).unwrap().x
    }

    /// Where Right takes focus from the item `from`.
    fn right_from(&mut self, from: FocusId) -> Option<FocusId> {
        focus::request(from);
        self.tree.on_event(&Event::KeyPressed {
            key: Key::Named(NamedKey::ArrowRight),
            modifiers: ModifiersState::default(),
            unmodified: None,
            delivery: Delivery::Direct,
        });
        focus::current()
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        set_direction(Direction::Ltr);
        focus::clear();
    }
}

/// Inside a box that reads left to right, a row runs from the left while the row beside it keeps the surface's right to left.
#[test]
fn a_row_inside_a_left_to_right_box_runs_from_the_left_in_a_right_to_left_surface() {
    let page = Page::new();
    let inside: Vec<f32> = page.inside.iter().map(|&id| page.x_of(id)).collect();
    let outside: Vec<f32> = page.outside.iter().map(|&id| page.x_of(id)).collect();
    assert!(inside.is_sorted(), "{inside:?}");
    assert!(outside.iter().rev().is_sorted(), "{outside:?}");
}

/// Right walks toward the next item inside the left-to-right box and toward the previous one in the right-to-left row beside it, each the item laid out on its right.
#[test]
fn right_walks_each_row_the_way_it_reads() {
    let mut page = Page::new();
    let (inside, outside) = (page.inside.clone(), page.outside.clone());
    assert_eq!(page.right_from(inside[0]), Some(inside[1]));
    assert_eq!(page.right_from(outside[1]), Some(outside[0]));
}

/// A reader is told the box reads left to right, and the row beside it is left to the surface's direction.
#[test]
fn a_reader_is_told_which_way_each_row_reads() {
    let page = Page::new();
    let heard = crate::accessibility::snapshot(&page.tree.commands());
    let direction_of = |id: FocusId| {
        heard
            .iter()
            .find(|node| node.id == Some(platform_core::AccessId::own(id)))
            .map(|node| node.direction)
            .expect("the radio is heard")
    };
    assert_eq!(direction_of(page.inside[0]), Some(Direction::Ltr));
    assert_eq!(direction_of(page.outside[0]), None);
    assert_eq!(direction_at(page.island), Direction::Ltr);
    assert_eq!(
        direction_at(focus::node_of(page.outside[0]).unwrap()),
        Direction::Rtl
    );
}

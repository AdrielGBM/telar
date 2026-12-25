use layout_core::AvailableSpace;
use platform_core::AccessNode;
use ui_tree::ComponentList;

use super::*;
use crate::accessibility::snapshot;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::focus;
use crate::layout_item::box_item;
use crate::scroll_area::LayoutScrollArea;

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;

/// Sixty rows, the first thirty in the group "Fruit" and the rest in "Tools", the row of each index named after it.
fn grouped(at: &usize) -> Option<RowGroup> {
    match *at < 30 {
        true => Some(RowGroup::new("fruit", "Fruit")),
        false => Some(RowGroup::new("tools", "Tools")),
    }
}

struct Mounted {
    tree: ComponentList,
    viewport: ScrollViewport,
    kept: RwSignal<Vec<usize>>,
    rows: Option<VirtualRows>,
}

impl Mounted {
    fn fixed(group: fn(&usize) -> Option<RowGroup>) -> Self {
        Self::mount(group, false)
    }

    fn measured(group: fn(&usize) -> Option<RowGroup>) -> Self {
        Self::mount(group, true)
    }

    fn mount(group: fn(&usize) -> Option<RowGroup>, measured: bool) -> Self {
        reset_layout_runtime();
        focus::clear();
        set_surface_size(geometry_core::Size::new(VIEW, VIEW));
        let kept = signal(Vec::new());
        let mut handed = None;
        let scroll =
            LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW).height(VIEW), |viewport| {
                let source = || (0..60).collect::<Vec<usize>>();
                let row = |_, at: ReadSignal<usize>| {
                    let at = at.peek();
                    let row = StyledContainer::new(
                        LayoutStyle::new().height(ROW).shrink(0.0),
                        |_: Rect| RectStyle::default(),
                        Vec::new(),
                    )?
                    .presented(Role::Option, || {})
                    .a11y_label(move || format!("Row {at}"));
                    Ok(box_item(row))
                };
                let list = match measured {
                    false => {
                        handed = Some((viewport.clone(), None));
                        VirtualList::grouped(
                            LayoutStyle::column(),
                            viewport,
                            ROW,
                            0,
                            source,
                            |at: &usize| *at,
                            group,
                            RunMotion::Instant,
                            row,
                        )?
                    }
                    true => {
                        let rows = VirtualRows::new(viewport.clone(), ROW);
                        handed = Some((viewport, Some(rows.clone())));
                        VirtualList::measured_grouped(
                            LayoutStyle::column(),
                            rows,
                            0.0,
                            source,
                            |at: &usize| *at,
                            group,
                            RunMotion::Instant,
                            row,
                        )?
                    }
                };
                Ok(box_item(list.keep_built(move || kept.get())))
            })
            .unwrap()
            .stop(Role::ListBox)
            .a11y_label(|| "Things");
        compute_layout(
            scroll.layout_node(),
            AvailableSpace::Definite(VIEW),
            AvailableSpace::Definite(VIEW),
        )
        .unwrap();
        let (viewport, rows) = handed.expect("the scroll built its content");
        let mounted = Self {
            tree: ComponentList::new(scroll),
            viewport,
            kept,
            rows,
        };
        mounted.settle();
        mounted
    }

    fn settle(&self) {
        for _ in 0..16 {
            relayout_if_dirty();
        }
    }

    fn scroll_to(&self, row: usize) {
        self.viewport.scroll_to(0.0, row as f32 * ROW);
        self.settle();
    }

    fn read(&self) -> Vec<AccessNode> {
        snapshot(&self.tree.commands())
    }

    /// Each group a reader hears, by its name, with the rows it holds by theirs, in reading order.
    fn groups(&self) -> Vec<(String, Vec<String>)> {
        let nodes = self.read();
        nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.role == Role::NamedGroup)
            .map(|(at, group)| {
                let held = nodes
                    .iter()
                    .filter(|node| node.parent == Some(at) && node.role == Role::Option)
                    .map(|node| node.name.clone())
                    .collect();
                (group.name.clone(), held)
            })
            .collect()
    }

    /// The rows a reader hears outside every group.
    fn ungrouped(&self) -> Vec<String> {
        let nodes = self.read();
        nodes
            .iter()
            .filter(|node| node.role == Role::Option)
            .filter(|node| {
                node.parent
                    .is_none_or(|parent| nodes[parent].role != Role::NamedGroup)
            })
            .map(|node| node.name.clone())
            .collect()
    }
}

fn named(rows: impl IntoIterator<Item = usize>) -> Vec<String> {
    rows.into_iter().map(|at| format!("Row {at}")).collect()
}

/// A reader hears each group by its name around the rows of it that are built, a group scrolled partly out of view included, and a group none of whose rows is built is not heard at all.
#[test]
fn a_reader_hears_each_group_around_its_built_rows() {
    let list = Mounted::fixed(grouped);
    assert_eq!(list.groups(), [("Fruit".to_string(), named(0..11))]);

    list.scroll_to(25);
    assert_eq!(
        list.groups(),
        [
            ("Fruit".to_string(), named(25..30)),
            ("Tools".to_string(), named(30..36)),
        ],
        "a group scrolled partly out of view still holds the rows of it on screen"
    );

    list.scroll_to(40);
    assert_eq!(list.groups(), [("Tools".to_string(), named(40..51))]);
    assert!(list.ungrouped().is_empty());
}

/// A row kept built far from the view, as the one a cursor rests on, is heard inside its own group, and inside the one box of that group when the view shows other rows of it.
#[test]
fn a_row_kept_built_far_away_is_heard_inside_its_group() {
    let list = Mounted::fixed(grouped);
    list.kept.set(vec![2]);
    list.scroll_to(40);
    assert_eq!(
        list.groups(),
        [
            ("Fruit".to_string(), named([2])),
            ("Tools".to_string(), named(40..51)),
        ]
    );

    list.kept.set(vec![31]);
    list.scroll_to(45);
    list.settle();
    assert_eq!(
        list.groups(),
        [("Tools".to_string(), named([31].into_iter().chain(45..56)))],
        "the rows of one group between it and the view are no reason to hear the group twice"
    );
}

/// Rows in no group are heard where they stand, between the groups around them.
#[test]
fn rows_in_no_group_are_heard_outside_every_group() {
    let list = Mounted::fixed(|at| (*at >= 5).then(|| RowGroup::new("rest", "Rest")));
    assert_eq!(list.ungrouped(), named(0..5));
    assert_eq!(list.groups(), [("Rest".to_string(), named(5..11))]);
}

/// A measured list holds its groups the same way, and a row in a group stands where the list says it does, so the boxes around the rows move none of them.
#[test]
fn a_measured_list_holds_its_groups_without_moving_its_rows() {
    let list = Mounted::measured(grouped);
    list.scroll_to(25);
    assert_eq!(
        list.groups(),
        [
            ("Fruit".to_string(), named(25..30)),
            ("Tools".to_string(), named(30..36)),
        ]
    );
    let rows = list.rows.as_ref().expect("a measured list has rows");
    let read = list.read();
    let place = |at: usize| {
        read.iter()
            .find(|node| node.name == format!("Row {at}"))
            .map(|node| node.rect.y)
            .unwrap_or_else(|| panic!("row {at} is read"))
    };
    for at in [25, 29, 30, 33] {
        assert_eq!(
            place(at),
            rows.offset_of(at) - list.viewport.peek_offset().1,
            "row {at} stands where the list says"
        );
    }
}

use std::cell::Cell;
use std::rc::Rc;

use layout_core::{AvailableSpace, LayoutError, LayoutStyle};
use reactive_core::{ReadSignal, RwSignal, signal};
use renderer_core::{Color, TextStyle};

use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::LayoutScrollArea;
use crate::{
    Container, OwnedBuild, ReactiveList, RowGroup, RunMotion, ScrollViewport, Text, TextRun,
    VirtualList, VirtualRows, fragment, fragment_positional, lease_rows,
};

const COUNT: usize = 400;
/// Every row the view shows, copied a few times over on its way to being built.
const FEW: usize = COUNT / 10;
const VIEW: f32 = 100.0;
const ROW: f32 = 50.0;

/// An item that counts the times it is cloned, along with every other of its list.
struct Counted {
    id: usize,
    clones: Rc<Cell<usize>>,
}

impl Clone for Counted {
    fn clone(&self) -> Self {
        self.clones.set(self.clones.get() + 1);
        Self {
            id: self.id,
            clones: Rc::clone(&self.clones),
        }
    }
}

impl PartialEq for Counted {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

type Shared = RwSignal<Rc<Vec<Counted>>>;
type Built = Result<Box<dyn LayoutItem>, LayoutError>;

fn row(_: ReadSignal<Counted>) -> Built {
    let style = LayoutStyle::new().height(ROW).shrink(0.0);
    Ok(box_item(Container::new(style, vec![])?))
}

fn key(item: &Counted) -> usize {
    item.id
}

fn column() -> LayoutStyle {
    LayoutStyle::column()
}

/// How many items `build`'s list over a shared list of [`COUNT`] copies, first as it is built and then as another shared list with one item more takes its place.
fn copied(build: impl FnOnce(Shared, ScrollViewport) -> Built) -> (usize, usize) {
    reset_layout_runtime();
    set_surface_size(geometry_core::Size::new(VIEW, VIEW));
    let clones: Rc<Cell<usize>> = Rc::default();
    let listed = |count: usize| {
        let items = (0..count).map(|id| Counted {
            id,
            clones: Rc::clone(&clones),
        });
        Rc::new(items.collect::<Vec<_>>())
    };
    let items = signal(listed(COUNT));
    let (_scroll, _built) = OwnedBuild::run(|| {
        let scroll =
            LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW).height(VIEW), |viewport| {
                build(items, viewport)
            })
            .unwrap();
        let view = AvailableSpace::Definite(VIEW);
        compute_layout(scroll.layout_node(), view, view).unwrap();
        relayout_if_dirty();
        scroll
    });
    let first = clones.replace(0);
    items.set(listed(COUNT + 1));
    relayout_if_dirty();
    (first, clones.get())
}

#[test]
fn a_list_that_builds_every_row_copies_a_shared_item_once_for_its_row() {
    type Build = fn(Shared, ScrollViewport) -> Built;
    let every: [(&str, Build); 6] = [
        ("a list", |items, _| {
            Ok(box_item(ReactiveList::new(column(), items, key, row)?))
        }),
        ("a list by place", |items, _| {
            Ok(box_item(ReactiveList::positional(column(), items, row)?))
        }),
        ("a fragment", |items, _| {
            let rows = fragment(items, key, |item| Ok(vec![row(item)?]), 0.0);
            Ok(box_item(Container::from_slots(column(), vec![rows])?))
        }),
        ("a fragment by place", |items, _| {
            let rows = fragment_positional(items, |item| Ok(vec![row(item)?]), 0.0);
            Ok(box_item(Container::from_slots(column(), vec![rows])?))
        }),
        ("the runs of a paragraph", |items, _| {
            let runs = TextRun::each(items, key, |item| {
                Ok(vec![TextRun::new(move || {
                    item.with(|item| item.id.to_string())
                })])
            });
            Ok(box_item(Text::runs(
                vec![runs],
                LayoutStyle::new(),
                |_| TextStyle::new(12.0, Color::BLACK),
            )?))
        }),
        ("what is leased for each item", |items, _| {
            let leases = lease_rows(items, key, |item| item);
            let shown = move || LayoutStyle::new().height(leases.with(Vec::len) as f32);
            Ok(box_item(Container::new(shown(), vec![])?.styled_by(shown)))
        }),
    ];
    for (held, build) in every {
        assert_eq!(copied(build), (COUNT, 1), "{held}");
    }
}

#[test]
fn a_windowed_list_copies_only_the_shared_items_it_shows() {
    type Build = fn(Shared, ScrollViewport) -> Built;
    let windowed: [(&str, Build); 2] = [
        ("a list", |items, viewport| {
            let rows = VirtualRows::fixed(viewport, ROW);
            let list = VirtualList::new(column(), rows, 0.0, items, key, |_, item| row(item))?;
            Ok(box_item(list))
        }),
        (
            "a list in groups over rows of the caller's",
            |items, viewport| {
                let rows = VirtualRows::measured(viewport, ROW);
                let list = VirtualList::grouped(
                    column(),
                    rows.clone(),
                    0.0,
                    items,
                    key,
                    |item: &Counted| Some(RowGroup::new(item.id / 10, "Ten")),
                    RunMotion::Instant,
                    |_, item| row(item),
                )?;
                rows.keep_built(Vec::new);
                Ok(box_item(list))
            },
        ),
    ];
    for (held, build) in windowed {
        let (first, then) = copied(build);
        assert!(first > 0 && first <= FEW, "{held}: {first} items copied");
        assert!(then <= FEW, "{held}: {then} items copied");
    }
}

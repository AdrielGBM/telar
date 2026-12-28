use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::{AvailableSpace, LayoutStyle, NodeId};
use platform_core::{Delivery, Event, ScrollDelta};
use reactive_core::{RwSignal, effect, on_cleanup, signal};

use crate::OwnedBuild;
use crate::container::Container;
use crate::context::{
    compute_layout, layout_signal, relayout_if_dirty, reset_layout_runtime, set_surface_size,
};
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::{LayoutScrollArea, ScrollViewport};
use crate::virtual_list::{RowAlign, Sought, VirtualList, VirtualRows};
use ui_tree::Component;

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;
const COUNT: u32 = 10_000;

type Make = fn(ScrollViewport, f32) -> VirtualRows<u32>;

const KINDS: [(&str, Make, bool); 3] = [
    ("fixed", VirtualRows::fixed, false),
    ("measured", VirtualRows::measured, false),
    (
        "measured, far from the estimate",
        VirtualRows::measured,
        true,
    ),
];

const ALIGNS: [RowAlign; 4] = [
    RowAlign::Nearest,
    RowAlign::Start,
    RowAlign::Center,
    RowAlign::End,
];

/// Row 77 is taller than the view.
fn height_of(id: u32, uneven: bool) -> f32 {
    match (uneven, id) {
        (false, _) => ROW,
        (true, 77) => 450.0,
        (true, _) => 30.0 + (id * 7 % 5) as f32 * 15.0,
    }
}

/// How the list under test is held in its surface.
#[derive(Clone, Copy, Default)]
struct Setting {
    header: f32,
    /// A page around the list's scroll, which has a height of its own or stands as tall as its rows.
    page: Option<Inner>,
}

#[derive(Clone, Copy, PartialEq)]
enum Inner {
    OwnHeight,
    AsTallAsItsRows,
}

struct Mounted {
    root: LayoutScrollArea,
    page: Option<ScrollViewport>,
    viewport: ScrollViewport,
    rows: VirtualRows<u32>,
    ids: RwSignal<Vec<u32>>,
    built: Rc<RefCell<BTreeMap<u32, NodeId>>>,
    _owned: OwnedBuild,
}

struct Handed {
    viewport: ScrollViewport,
    rows: VirtualRows<u32>,
}

fn list_in(
    viewport: ScrollViewport,
    (make, uneven): (Make, bool),
    header: f32,
    ids: RwSignal<Vec<u32>>,
    built: Rc<RefCell<BTreeMap<u32, NodeId>>>,
) -> (Handed, Box<dyn LayoutItem>) {
    let rows = make(viewport.clone(), ROW).under_header(header);
    let list = VirtualList::new(
        LayoutStyle::column(),
        rows.clone(),
        ROW,
        move || ids.get(),
        |id| *id,
        move |_, id| {
            let id = id.peek();
            let style = LayoutStyle::new().height(height_of(id, uneven)).shrink(0.0);
            let row = Container::new(style, vec![])?;
            built.borrow_mut().insert(id, row.layout_node());
            let gone = Rc::clone(&built);
            on_cleanup(move || {
                gone.borrow_mut().remove(&id);
            });
            Ok(box_item(row))
        },
    )
    .unwrap();
    let heading = LayoutStyle::new().height(header).shrink(0.0);
    let heading = Container::new(heading.sticky().inset_top(0.0), vec![]).unwrap();
    let content = Container::new(
        LayoutStyle::column(),
        vec![box_item(heading), box_item(list)],
    );
    (Handed { viewport, rows }, box_item(content.unwrap()))
}

impl Mounted {
    fn new(kind: (Make, bool), setting: Setting) -> Self {
        let mounted = Self::unplaced(kind, setting);
        mounted.place();
        mounted
    }

    fn unplaced(kind: (Make, bool), setting: Setting) -> Self {
        reset_layout_runtime();
        set_surface_size(geometry_core::Size::new(VIEW, VIEW));
        let ids = signal((0..COUNT).collect::<Vec<_>>());
        let built: Rc<RefCell<BTreeMap<u32, NodeId>>> = Rc::default();
        let mut handed = None;
        let mut page = None;
        let (root, owned) = OwnedBuild::run(|| {
            let mut own = |style: LayoutStyle| {
                LayoutScrollArea::new_with(style, |viewport| {
                    let (own, content) =
                        list_in(viewport, kind, setting.header, ids, Rc::clone(&built));
                    handed = Some(own);
                    Ok(content)
                })
                .unwrap()
            };
            let view = LayoutStyle::new().width(VIEW).height(VIEW);
            let Some(inner) = setting.page else {
                return own(view);
            };
            LayoutScrollArea::new_with(view, |viewport| {
                page = Some(viewport);
                let scroll = own(match inner {
                    Inner::OwnHeight => LayoutStyle::new().height(150.0).shrink(0.0),
                    Inner::AsTallAsItsRows => LayoutStyle::new(),
                });
                let block = || Container::new(LayoutStyle::new().height(500.0).shrink(0.0), vec![]);
                let content = vec![box_item(block()?), box_item(scroll), box_item(block()?)];
                Ok(box_item(Container::new(LayoutStyle::column(), content)?))
            })
            .unwrap()
        });
        let Handed { viewport, rows } = handed.expect("the scroll built its content");
        Self {
            root,
            page,
            viewport,
            rows,
            ids,
            built,
            _owned: owned,
        }
    }

    fn place(&self) {
        compute_layout(
            self.root.layout_node(),
            AvailableSpace::Definite(VIEW),
            AvailableSpace::Definite(VIEW),
        )
        .unwrap();
        self.settle();
    }

    fn settle(&self) {
        for _ in 0..16 {
            relayout_if_dirty();
        }
    }

    /// Where row `id` is drawn on the surface, top and bottom edge.
    fn on_surface(&self, id: u32) -> (f32, f32) {
        let node = *self
            .built
            .borrow()
            .get(&id)
            .unwrap_or_else(|| panic!("row {id} is built"));
        let mut rect: Rect = layout_signal(node).unwrap().peek();
        rect.y -= self.viewport.peek_offset().1;
        if let Some(page) = &self.page {
            let area = layout_signal(self.viewport.area()).unwrap().peek();
            rect.y += area.y - page.peek_offset().1;
        }
        (rect.y, rect.y + rect.height)
    }

    fn turn_wheel(&mut self, by: f32) {
        self.root.on_event(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: by },
            x: 10.0,
            y: 10.0,
            delivery: Delivery::Direct,
        });
    }
}

/// Where a row `height` tall stands in a view free from `top` down to its bottom edge, once brought there as `align` says from a view further up.
fn standing(align: RowAlign, height: f32, top: f32) -> (f32, f32) {
    let start = match align {
        _ if height > VIEW - top => top,
        RowAlign::Start => top,
        RowAlign::Center => top + (VIEW - top - height) / 2.0,
        RowAlign::Nearest | RowAlign::End => VIEW - height,
    };
    (start, start + height)
}

#[track_caller]
fn assert_near(found: (f32, f32), expected: (f32, f32), what: &str) {
    let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
    assert!(
        near(found.0, expected.0) && near(found.1, expected.1),
        "{what}: at {found:?}, not {expected:?}"
    );
}

#[test]
fn a_row_far_down_stands_where_it_was_asked_for() {
    for (kind, make, uneven) in KINDS {
        for header in [0.0, 30.0] {
            for align in ALIGNS {
                for id in [40, 77, 5_000] {
                    let setting = Setting {
                        header,
                        ..Setting::default()
                    };
                    let list = Mounted::new((make, uneven), setting);
                    assert!(list.rows.go_to(&id, align, 0.0));
                    list.settle();
                    let expected = standing(align, height_of(id, uneven), header);
                    let what = format!("{kind}, row {id} {align:?} under a {header}px header");
                    assert_near(list.on_surface(id), expected, &what);
                }
            }
        }
    }
}

#[test]
fn the_first_and_the_last_row_stand_as_near_as_the_content_goes() {
    for (kind, make, uneven) in KINDS {
        for align in ALIGNS {
            let list = Mounted::new((make, uneven), Setting::default());
            list.rows.go_to(&(COUNT - 1), align, 12.0);
            list.settle();
            assert_near(
                list.on_surface(COUNT - 1),
                (VIEW - height_of(COUNT - 1, uneven), VIEW),
                &format!("{kind}, the last row {align:?}"),
            );

            list.rows.go_to(&0, align, 12.0);
            list.settle();
            assert_eq!(
                list.viewport.peek_offset().1,
                0.0,
                "{kind}, the first row {align:?}"
            );
        }
    }
}

#[test]
fn a_margin_is_left_at_the_edge_the_row_is_brought_to() {
    for (kind, make, uneven) in KINDS {
        let list = Mounted::new((make, uneven), Setting::default());
        for (align, id) in [
            (RowAlign::Start, 500),
            (RowAlign::End, 500),
            (RowAlign::Nearest, 900),
        ] {
            list.rows.go_to(&id, align, 10.0);
            list.settle();
            let (top, bottom) = list.on_surface(id);
            match align {
                RowAlign::Start => assert_near((top, 0.0), (10.0, 0.0), kind),
                _ => assert_near((bottom, 0.0), (VIEW - 10.0, 0.0), kind),
            }
        }
        list.rows.go_to(&300, RowAlign::Nearest, 10.0);
        list.settle();
        let (top, _) = list.on_surface(300);
        assert_near((top, 0.0), (10.0, 0.0), &format!("{kind}: from below"));
    }
}

#[test]
fn a_row_in_view_asked_for_nearest_leaves_the_view_where_it_is() {
    for (kind, make, uneven) in KINDS {
        let list = Mounted::new((make, uneven), Setting::default());
        list.rows.go_to(&500, RowAlign::Center, 0.0);
        list.settle();
        let before = list.viewport.peek_offset();
        assert!(list.rows.go_to_index(500, RowAlign::Nearest, 0.0));
        list.settle();
        assert_eq!(list.viewport.peek_offset(), before, "{kind}");
    }
}

#[test]
fn a_row_the_list_does_not_have_is_refused_and_moves_nothing() {
    for (kind, make, uneven) in KINDS {
        let list = Mounted::new((make, uneven), Setting::default());
        assert!(!list.rows.go_to(&COUNT, RowAlign::Start, 0.0), "{kind}");
        assert!(!list.rows.go_to_index(COUNT as usize, RowAlign::Start, 0.0));
        list.ids.update(|ids| ids.push(COUNT));
        list.settle();
        assert_eq!(list.viewport.peek_offset().1, 0.0, "{kind}: not even later");
    }
}

#[test]
fn a_row_put_in_the_list_by_the_same_handler_is_gone_to() {
    for (kind, make, uneven) in KINDS {
        let list = Mounted::new((make, uneven), Setting::default());
        reactive_core::batch(|| {
            list.ids.update(|ids| ids.insert(6_000, COUNT + 1));
            list.rows.go_to(&(COUNT + 1), RowAlign::Start, 0.0);
        });
        list.settle();
        assert_near(
            (list.on_surface(COUNT + 1).0, 0.0),
            (0.0, 0.0),
            &format!("{kind}, by its key"),
        );

        reactive_core::batch(|| {
            list.ids.update(|ids| ids.insert(0, COUNT + 2));
            list.rows.go_to_index(0, RowAlign::Start, 0.0);
        });
        list.settle();
        assert_eq!(list.on_surface(COUNT + 2).0, 0.0, "{kind}, by its place");
    }
}

#[test]
fn a_row_asked_for_before_the_list_is_laid_out_is_where_it_opens() {
    for (kind, make, uneven) in KINDS {
        let list = Mounted::unplaced((make, uneven), Setting::default());
        assert!(list.rows.go_to(&5_000, RowAlign::Center, 0.0), "{kind}");
        list.place();
        let expected = standing(RowAlign::Center, height_of(5_000, uneven), 0.0);
        assert_near(list.on_surface(5_000), expected, kind);
    }
}

#[test]
fn a_reader_who_scrolls_while_the_heights_land_is_not_pulled_back() {
    let mut list = Mounted::new((VirtualRows::measured, true), Setting::default());
    list.rows.go_to(&5_000, RowAlign::Start, 0.0);
    list.turn_wheel(90.0);
    list.settle();
    let top = list.on_surface(5_000).0;
    assert!(top > 40.0, "row 5000 at {top}");
}

/// A document rounds the offset it is asked for, and says where it went a frame later.
#[test]
fn a_surface_that_rounds_the_offset_it_was_asked_for_has_not_moved_the_view() {
    let _document = crate::on_a_document();
    let mut list = Mounted::new((VirtualRows::measured, true), Setting::default());
    list.rows.go_to(&5_000, RowAlign::Start, 0.4);
    let asked = list.viewport.peek_offset().1;
    assert_ne!(asked, asked.round());
    let box_id = renderer_core::ElementId(list.root.layout_node().into());
    list.root.on_event(&Event::BoxScrolled {
        box_id,
        x: 0.0,
        y: asked.round(),
    });
    list.settle();
    assert_near((list.on_surface(5_000).0, 0.0), (0.0, 0.0), "rounded");
}

#[test]
fn a_view_the_app_moves_while_the_heights_land_stays_where_the_app_put_it() {
    let list = Mounted::new((VirtualRows::measured, true), Setting::default());
    list.rows.go_to(&5_000, RowAlign::Start, 0.0);
    list.viewport.scroll_to_top();
    list.settle();
    assert_eq!(list.viewport.peek_offset().1, 0.0);
}

#[test]
fn the_last_row_asked_for_is_the_one_gone_to() {
    for (kind, make, uneven) in KINDS {
        let list = Mounted::new((make, uneven), Setting::default());
        list.rows.go_to(&5_000, RowAlign::Start, 0.0);
        list.rows.go_to(&300, RowAlign::Start, 0.0);
        list.settle();
        assert_near((list.on_surface(300).0, 0.0), (0.0, 0.0), kind);
    }
}

#[test]
fn rows_put_before_while_the_heights_land_leave_the_row_where_it_was_asked_for() {
    for (kind, make, uneven) in KINDS {
        for align in ALIGNS {
            let list = Mounted::new((make, uneven), Setting::default());
            list.rows.go_to(&5_000, align, 0.0);
            list.ids
                .update(|ids| drop(ids.splice(0..0, COUNT..COUNT + 300)));
            list.settle();
            let expected = standing(align, height_of(5_000, uneven), 0.0);
            assert_near(
                list.on_surface(5_000),
                expected,
                &format!("{kind} {align:?}"),
            );
        }
    }
}

#[test]
fn a_row_taken_out_while_the_heights_land_is_let_go_of() {
    let list = Mounted::new((VirtualRows::measured, true), Setting::default());
    list.rows.go_to(&5_000, RowAlign::Start, 0.0);
    list.ids.update(|ids| ids.retain(|id| *id != 5_000));
    list.settle();
    let before = list.viewport.peek_offset();
    list.ids.update(|ids| ids.push(5_000));
    list.settle();
    assert_eq!(list.viewport.peek_offset(), before);
}

#[test]
fn a_scroll_inside_a_page_is_brought_into_the_page_s_view_with_its_row() {
    for (kind, make, uneven) in KINDS {
        for align in ALIGNS {
            let setting = Setting {
                page: Some(Inner::OwnHeight),
                ..Setting::default()
            };
            let list = Mounted::new((make, uneven), setting);
            list.rows.go_to(&5_000, align, 0.0);
            list.settle();
            let (top, bottom) = list.on_surface(5_000);
            assert!(
                top >= -1.0 && bottom <= VIEW + 1.0,
                "{kind} {align:?}: at {top}..{bottom}"
            );
            let page = list.page.as_ref().unwrap();
            let expected = match align {
                RowAlign::Start => 500.0,
                RowAlign::Center => 475.0,
                RowAlign::Nearest | RowAlign::End => 450.0,
            };
            assert_eq!(page.peek_offset().1, expected, "{kind} {align:?}");
        }
    }
}

#[test]
fn a_list_as_tall_as_its_rows_shows_its_row_in_the_page_that_scrolls_it() {
    for (kind, make, uneven) in KINDS {
        for align in ALIGNS {
            let setting = Setting {
                page: Some(Inner::AsTallAsItsRows),
                ..Setting::default()
            };
            let list = Mounted::new((make, uneven), setting);
            list.rows.go_to(&5_000, align, 0.0);
            list.settle();
            let expected = standing(align, height_of(5_000, uneven), 0.0);
            let what = format!("{kind} {align:?}");
            assert_near(list.on_surface(5_000), expected, &what);
        }
    }
}

/// Rows 9,000 and on are in a drawer the list leaves out while it is shut, and row 9,990 arrives there only once it is loaded.
struct Drawer {
    list: Mounted,
    open: RwSignal<bool>,
    loading: RwSignal<bool>,
}

const ARRIVING: u32 = 9_990;

impl Drawer {
    fn new() -> Self {
        let list = Mounted::new((VirtualRows::measured, true), Setting::default());
        let shown = |upto: u32| (0..upto).collect::<Vec<_>>();
        list.ids.set(shown(9_000));
        list.settle();
        let (open, loading) = (signal(false), signal(false));
        let ids = list.ids;
        effect(move || {
            ids.set(match (open.get(), loading.get()) {
                (false, _) => shown(9_000),
                (true, true) => shown(ARRIVING),
                (true, false) => shown(COUNT),
            });
        });
        Self {
            list,
            open,
            loading,
        }
    }

    fn seek(&self, row: u32) {
        let (open, loading) = (self.open, self.loading);
        let seek = move || match (row, open.get(), loading.get()) {
            (COUNT.., _, _) => Sought::Gone,
            (ARRIVING.., _, true) => Sought::Coming,
            (9_000.., false, _) => Sought::Shut(Rc::new(move || open.set(true))),
            _ => Sought::Row(row),
        };
        self.list.rows.go_to_sought(seek, RowAlign::Start, 0.0);
        self.list.settle();
    }
}

#[test]
fn a_row_held_in_something_shut_is_gone_to_once_that_opens_for_it() {
    let drawer = Drawer::new();
    drawer.seek(9_500);
    assert!(drawer.open.get());
    assert_near(
        drawer.list.on_surface(9_500),
        (0.0, height_of(9_500, true)),
        "opened",
    );
}

#[test]
fn a_row_still_loading_is_waited_for_and_one_never_coming_is_not() {
    let drawer = Drawer::new();
    drawer.loading.set(true);
    drawer.open.set(true);
    drawer.seek(9_995);
    assert!(drawer.list.rows.is_going());
    drawer.loading.set(false);
    drawer.list.settle();
    assert_near(
        drawer.list.on_surface(9_995),
        (0.0, height_of(9_995, true)),
        "arrived",
    );
    drawer.seek(COUNT);
    assert!(!drawer.list.rows.is_going());
}

#[test]
fn a_reader_who_scrolls_while_a_row_is_waited_for_stays_where_they_went() {
    let mut drawer = Drawer::new();
    drawer.loading.set(true);
    drawer.open.set(true);
    drawer.seek(9_995);
    drawer.list.turn_wheel(-300.0);
    let there = drawer.list.viewport.peek_offset().1;
    assert_ne!(there, 0.0);
    drawer.loading.set(false);
    drawer.list.settle();
    assert_eq!(drawer.list.viewport.peek_offset().1, there);
}

#[test]
fn something_shut_again_while_its_row_is_gone_to_is_left_shut() {
    let drawer = Drawer::new();
    drawer.loading.set(true);
    let (open, loading) = (drawer.open, drawer.loading);
    let seek = move || match (open.get(), loading.get()) {
        (false, _) => Sought::Shut(Rc::new(move || open.set(true)) as Rc<dyn Fn()>),
        (true, true) => Sought::Coming,
        (true, false) => Sought::Row(ARRIVING),
    };
    drawer.list.rows.go_to_sought(seek, RowAlign::Start, 0.0);
    assert!(drawer.open.get());
    drawer.open.set(false);
    drawer.list.settle();
    assert!(!drawer.open.get());
    assert!(!drawer.list.rows.is_going());
}

#[test]
fn a_list_closed_as_its_first_heights_land_leaves_nothing_running() {
    let list = Mounted::unplaced((VirtualRows::measured, true), Setting::default());
    let Mounted {
        root,
        rows,
        _owned: open,
        ..
    } = list;
    let revision = rows.rows.revision;
    let before = revision.peek();
    let open = RefCell::new(Some(open));
    effect(move || {
        if revision.is_alive() && revision.get() != before {
            open.take();
        }
    });
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(VIEW),
        AvailableSpace::Definite(VIEW),
    )
    .unwrap();
    assert!(!revision.is_alive(), "it closed as a height landed");
}

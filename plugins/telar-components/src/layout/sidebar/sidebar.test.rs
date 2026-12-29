use telar::preview::{Play, PreviewContext, PreviewEntry, by_role};
use telar::testing::{Scoped, drawn_text, mount, named, route, settle_motion};
use telar::{
    Children, ComponentList, Container, LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle,
    NamedKey, Role, Stored, box_item, relayout_if_dirty,
};

use crate::drawer_swipe_test::{Hand, Pace, at, hold, let_go, title, wheel};
use crate::layout::sidebar::context::SidebarContext;
use crate::layout::sidebar::sidebar::{SidebarProps, sidebar};
use crate::layout::sidebar::sidebar_item::{SidebarItemProps, sidebar_item};
use crate::test_support::{fresh_layout_runtime, tall_body, text_body};

const OPEN: Stored<bool> = Stored::new("sidebar_test.files.open", 1);
const WIDTH: Stored<f32> = Stored::new("sidebar_test.files.width", 1);

fn bound_to_what_is_kept(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    sidebar(
        SidebarProps::props()
            .label("Files")
            .open(OPEN.signal(true))
            .panel_width(WIDTH.signal(224.0))
            .children(Children::one(|| {
                sidebar_item(SidebarItemProps::props().label("Drafts").build())
            }))
            .build(),
    )
}

fn run_of_the_application() -> Play {
    telar::testing::install_test_face();
    let entry =
        PreviewEntry::new("kept", "sidebar", "Kept", bound_to_what_is_kept).viewport(760.0, 420.0);
    Play::mount(&entry).unwrap_or_else(|error| panic!("the sidebar mounts: {error}"))
}

#[test]
fn a_sidebar_bound_to_what_is_kept_comes_back_as_wide_and_as_folded_as_it_was_left() {
    let rail = by_role(Role::Splitter);
    let panel = by_role(Role::Navigation).named("Files");

    let mut first = run_of_the_application();
    first.drag(rail.clone(), 24.0, 0.0).unwrap();
    first.expect_value(rail.clone(), 248.0).unwrap();
    drop(first);

    let mut second = run_of_the_application();
    second.expect_value(rail.clone(), 248.0).unwrap();
    second.click(rail).unwrap();
    second.expect_absent(panel.clone()).unwrap();
    drop(second);

    let mut third = run_of_the_application();
    third.expect_absent(panel).unwrap();
}

/// A sidebar called "Filters" open as a drawer on a narrow surface, longer than it, over a page that scrolls too.
fn opened_over_a_long_page(filters: SidebarContext) -> Scoped<ComponentList> {
    fresh_layout_runtime();
    telar::testing::reset_keyboard();
    telar::focus::clear();
    let page = Children::one(|| {
        let tall = Container::new(
            LayoutStyle::new().flex_column().height(1200.0),
            text_body("Top of the page").build()?,
        )?;
        let scroll =
            LayoutScrollArea::new(LayoutStyle::new().grow(1.0).min_height(0.0), box_item(tall))?;
        Ok(box_item(scroll))
    });
    let tree = mount(
        || {
            sidebar(
                SidebarProps::props()
                    .label("Filters")
                    .context(filters)
                    .page(page)
                    .children(tall_body(60))
                    .build(),
            )
            .unwrap()
        },
        400,
        400,
    );
    filters.set_open(true);
    relayout_if_dirty();
    settle_motion();
    relayout_if_dirty();
    tree
}

#[test]
fn the_wheel_over_a_sidebar_in_its_drawer_leaves_the_page_still() {
    let filters = SidebarContext::new();
    let mut tree = opened_over_a_long_page(filters);
    let page = |tree: &ComponentList| drawn_text(tree, "Top of the page").unwrap().rect;
    let (before, line) = (page(&tree), at(&tree, "Line 5"));
    wheel(&mut tree, line, 60.0);
    assert_eq!(at(&tree, "Line 5").1, line.1 - 60.0);
    wheel(&mut tree, line, 5000.0);
    wheel(&mut tree, line, 60.0);
    assert_eq!(page(&tree), before);

    filters.set_open(false);
    relayout_if_dirty();
    settle_motion();
    wheel(&mut tree, line, 60.0);
    assert_eq!(page(&tree).y, before.y - 60.0, "shut, the page scrolls");
}

#[test]
fn a_swipe_given_up_leaves_a_sidebar_open_in_its_drawer() {
    let filters = SidebarContext::new();
    let mut tree = opened_over_a_long_page(filters);
    let rest = title(&tree).unwrap();
    let from = at(&tree, "Filters");
    hold(&mut tree, Hand::Mouse, from, (-120.0, 0.0), Pace::Slow);
    assert_ne!(title(&tree), Some(rest), "the panel follows the hand");
    route(&mut tree, &named(NamedKey::Escape));
    settle_motion();
    let_go(&mut tree, Hand::Mouse, (from.0 - 120.0, from.1));
    settle_motion();
    assert_eq!(title(&tree), Some(rest));
    assert!(filters.is_open());
}

/// Whichever row or gap lies beside the middle of the rail, since a row keeps the pointer on its own side.
#[test]
fn the_rail_is_found_across_a_whole_target_beside_the_rows() {
    let rows = Children::new(|| {
        (0..20)
            .map(|row| {
                sidebar_item(
                    SidebarItemProps::props()
                        .label(format!("Row {row}"))
                        .build(),
                )
            })
            .collect()
    });
    for height in (400..=440).step_by(8) {
        fresh_layout_runtime();
        let tree = mount(
            || sidebar(SidebarProps::props().label("Files").children(rows).build()).unwrap(),
            1000,
            height,
        );
        let nodes = telar::inspect::snapshot(&tree.commands());
        let rail = nodes
            .iter()
            .find(|node| node.role == Role::Splitter)
            .expect("the rail");
        assert!(
            rail.rect.width + 0.01 >= telar::MIN_TARGET,
            "in a surface {height} px tall: {:?}",
            rail.rect
        );
    }
}

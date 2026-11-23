use telar::testing::{named, press, release, route};
use telar::{
    AvailableSpace, Component, ComponentList, ConsumedKeys, Direction, DrawCommand, NamedKey,
    NodeId, compute_layout, new_container,
};

use super::*;

/// A bar in a region that declared its own ink writes the tabs that are not selected in a quieter shade of *that*, rather than in a gray no theme and no declaration can move.
#[test]
fn an_inactive_tab_fades_the_ink_of_the_region_around_it() {
    crate::test_support::fresh_layout_runtime();
    let item = tabs(TabsProps::props().items(vec!["One", "Two"]).build()).unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(100.0),
        &[item.layout_node()],
    )
    .unwrap();
    let declared = Color::rgba(0.9, 0.2, 0.1, 1.0);
    telar::declare(root, telar::Declared::default().with_color(declared));
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let tree = ComponentList::new(item);
    let ink = tree
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text { text, style, .. } if text.as_ref() == "Two" => {
                Some(style.color.solid_color())
            }
            _ => None,
        })
        .expect("the bar drew the tab that is not selected");
    assert_eq!(ink, declared.with_alpha(shared::QUIET_ALPHA));
}

// As the sole child of a 400×100 root: an auto-size root fills its available space, so laying `node` out as the root would force it to 400px wide instead of its natural content width.
fn lay_out(node: NodeId) -> telar::Rect {
    telar::testing::lay_out_row(node, 400.0, 100.0)
}

#[test]
fn builds_and_lays_out() {
    crate::test_support::fresh_layout_runtime();
    let item = tabs(
        TabsProps::props()
            .items(vec!["One", "Two", "Three"])
            .build(),
    )
    .unwrap();
    let r = lay_out(item.layout_node());
    assert!(r.width > 0.0, "the tab row takes some width");
    let _ = item.view();
}

// With two content-sized tabs and no `flex_grow`, the row's right edge sits flush against the second tab's padding, so a point just inside it lands on index 1 without hardcoding font metrics.
#[test]
fn pressing_the_last_tab_sets_selected_index() {
    crate::test_support::fresh_layout_runtime();
    let selected = signal(0usize);
    let mut item = tabs(
        TabsProps::props()
            .items(vec!["One", "Two"])
            .selected(selected)
            .build(),
    )
    .unwrap();
    let r = lay_out(item.layout_node());
    let (cx, cy) = ((r.x + r.width - 2.0) as f64, (r.y + r.height / 2.0) as f64);

    item.on_event(&press(cx, cy));
    item.on_event(&release(cx, cy));

    assert_eq!(
        selected.get(),
        1,
        "pressing the last (second) tab sets selected to its index"
    );
}

/// The bar is the tab list its tabs belong to, named when the caller names it, and naming it does not rename a tab.
#[test]
fn the_bar_is_a_tab_list_a_reader_can_name() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = tabs(
        TabsProps::props()
            .items(vec!["General", "Advanced"])
            .label("Settings sections")
            .build(),
    )
    .unwrap();
    lay_out(item.layout_node());
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());

    let mut tabs: Vec<_> = nodes
        .iter()
        .filter(|node| node.role == Role::Tab)
        .map(|node| node.name.as_str())
        .collect();
    tabs.sort();
    assert_eq!(tabs, ["Advanced", "General"]);
    assert!(
        nodes
            .iter()
            .any(|node| node.id.is_none() && node.name == "Settings sections"),
        "the list's name is read: {nodes:?}"
    );
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    First,
    Second,
    Third,
}

fn pages() -> Vec<Tab<Page>> {
    vec![
        Tab::new(Page::First, "First"),
        Tab::new(Page::Second, "Second"),
        Tab::new(Page::Third, "Third"),
    ]
}

/// A row of three tabs with the first one pressed, so it holds focus and the keys that follow are its to answer.
fn focused_row(selected: RwSignal<Page>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = tab_list(selected, pages(), None, None, None, ControlSize::Regular).unwrap();
    let r = lay_out(item.layout_node());
    let mut tree = ComponentList::new(item);
    let (x, y) = ((r.x + 2.0) as f64, (r.y + r.height / 2.0) as f64);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    tree
}

#[test]
fn a_tab_list_selects_a_value_that_is_not_an_index() {
    let selected = signal(Page::Third);
    let mut tree = focused_row(selected);
    assert_eq!(selected.get(), Page::First, "the first tab was pressed");
    route(&mut tree, &named(NamedKey::ArrowRight));
    assert_eq!(selected.get(), Page::Second);
}

#[test]
fn the_arrows_home_and_end_move_the_selection_along_the_row_and_wrap() {
    let selected = signal(Page::First);
    let mut tree = focused_row(selected);
    route(&mut tree, &named(NamedKey::ArrowLeft));
    assert_eq!(selected.get(), Page::Third, "wraps back past the start");
    route(&mut tree, &named(NamedKey::ArrowRight));
    assert_eq!(selected.get(), Page::First, "and forward past the end");
    route(&mut tree, &named(NamedKey::End));
    assert_eq!(selected.get(), Page::Third);
    route(&mut tree, &named(NamedKey::Home));
    assert_eq!(selected.get(), Page::First);
    route(&mut tree, &named(NamedKey::ArrowDown));
    assert_eq!(selected.get(), Page::First, "down is not along the row");
}

#[test]
fn focus_follows_the_selection_so_the_next_key_continues_from_there() {
    let selected = signal(Page::First);
    let mut tree = focused_row(selected);
    route(&mut tree, &named(NamedKey::ArrowRight));
    route(&mut tree, &named(NamedKey::ArrowRight));
    assert_eq!(selected.get(), Page::Third);
}

/// The name of the tab holding focus.
fn focused_tab(tree: &ComponentList) -> Option<String> {
    telar::relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Tab && node.focused)
        .map(|node| node.name)
}

fn tab_named(tree: &ComponentList, name: &str) -> telar::focus::FocusId {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Tab && node.name == name)
        .and_then(|node| node.id.map(|id| id.id))
        .unwrap_or_else(|| panic!("a tab named {name}"))
}

#[test]
fn the_arrows_move_focus_with_the_selection() {
    let selected = signal(Page::First);
    let mut tree = focused_row(selected);
    route(&mut tree, &named(NamedKey::ArrowRight));
    assert_eq!(focused_tab(&tree).as_deref(), Some("Second"));
    route(&mut tree, &named(NamedKey::End));
    assert_eq!(focused_tab(&tree).as_deref(), Some("Third"));
}

#[test]
fn tab_enters_the_row_once_on_the_chosen_tab_and_leaves_it_on_the_next_press() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let row = tab_list(
        signal(Page::Second),
        pages(),
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    let after = crate::button(crate::ButtonProps::props().label("After").build()).unwrap();
    let root = telar::Container::new(LayoutStyle::column(), vec![row, after]).unwrap();
    lay_out(root.layout_node());
    let tree = ComponentList::new(telar::box_item(root));
    telar::focus::focus_next();
    assert_eq!(focused_tab(&tree).as_deref(), Some("Second"));
    telar::focus::focus_next();
    assert_eq!(focused_tab(&tree), None, "the next Tab leaves the row");
    telar::focus::focus_prev();
    assert_eq!(focused_tab(&tree).as_deref(), Some("Second"));
    telar::focus::clear();
}

/// A reader can move to a tab that is not chosen; Enter or Space then chooses it.
#[test]
fn enter_and_space_select_the_focused_tab() {
    for activation in [NamedKey::Enter, NamedKey::Space] {
        let selected = signal(Page::First);
        let mut tree = focused_row(selected);
        let third = tab_named(&tree, "Third");
        assert!(telar::focus::perform(
            third,
            telar::focus::AccessAction::Focus
        ));
        assert_eq!(selected.get(), Page::First, "{activation:?}");
        route(&mut tree, &named(activation.clone()));
        assert_eq!(selected.get(), Page::Third, "{activation:?}");
    }
}

#[test]
fn the_left_arrow_moves_forward_when_the_surface_reads_right_to_left() {
    let selected = signal(Page::First);
    let mut tree = focused_row(selected);
    telar::set_direction(Direction::Rtl);
    route(&mut tree, &named(NamedKey::ArrowLeft));
    telar::set_direction(Direction::Ltr);
    assert_eq!(selected.get(), Page::Second);
}

#[test]
fn a_trailing_item_is_drawn_but_not_part_of_the_tabs_name() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let selected = signal(Page::First);
    let item = tab_list(
        selected,
        vec![Tab::new(Page::First, "Actions").trailing(count_badge())],
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    lay_out(item.layout_node());
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());
    assert!(
        nodes
            .iter()
            .any(|node| node.role == Role::Tab && node.name == "Actions")
    );
    assert!(telar::testing::find_text(&tree, "7"));
}

#[test]
fn a_reactive_label_follows_what_it_reads() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let word = signal("Canvas".to_string());
    let item = tab_list(
        signal(Page::First),
        vec![Tab::new(Page::First, word)],
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    let node = item.layout_node();
    lay_out(node);
    let tree = ComponentList::new(item);
    assert!(telar::testing::find_text(&tree, "Canvas"));
    word.set("Lienzo".to_string());
    lay_out(node);
    assert!(telar::testing::find_text(&tree, "Lienzo"));
}

#[test]
fn an_icon_tab_is_the_same_square_as_a_button_drawn_as_an_icon() {
    crate::test_support::fresh_layout_runtime();
    let tab_list = tab_list(
        signal(0usize),
        vec![Tab::new(0usize, "One").icon(telar::icon!("lucide:square"))],
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    let button = crate::button(
        crate::test_support::ghost_ink_button()
            .icon(telar::icon!("lucide:square"))
            .label("Two")
            .build(),
    )
    .unwrap();
    let root = telar::Container::new(
        LayoutStyle::new()
            .flex_row()
            .align_items(telar::AlignItems::START)
            .width(400.0)
            .height(100.0),
        vec![tab_list, button],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let _tree = ComponentList::new(telar::box_item(root));
    let tab = crate::test_support::drawn(Role::Tab)[0];
    let pressed = crate::test_support::drawn(Role::Button)[0];
    assert_eq!((tab.width, tab.height), (pressed.width, pressed.height));
}

#[test]
fn the_selected_icon_tab_draws_its_icon_on_the_accent_and_the_others_in_the_ink_around_them() {
    crate::test_support::fresh_layout_runtime();
    let tab_list = tab_list(
        signal(0usize),
        vec![
            Tab::new(0usize, "One").icon(telar::icon!("lucide:search")),
            Tab::new(1usize, "Two").icon(telar::icon!("lucide:search")),
        ],
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_row().width(400.0).height(100.0),
        &[tab_list.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let tree = ComponentList::new(tab_list);
    let inks = crate::test_support::icon_inks(&tree.commands());
    let accent = telar::Paint::Solid(shared::on_accent());
    assert!(inks.len() >= 2, "{inks:?}");
    assert_eq!(inks.first(), Some(&accent), "{inks:?}");
    assert_ne!(inks.last(), Some(&accent), "{inks:?}");
}

fn mounted(props: TabsProps) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    let item = tabs(props).unwrap();
    lay_out(item.layout_node());
    ComponentList::new(item)
}

fn tab_at(tree: &ComponentList, index: usize) -> RectStyle {
    crate::test_support::painted_at(tree, crate::test_support::drawn(Role::Tab)[index])
}

#[test]
fn the_corner_is_the_theme_s_control_role_until_the_tabs_tokens_name_one() {
    crate::test_support::assert_corner_follows_the_role_until_the_tokens_name_one(
        || mounted(TabsProps::props().items(vec!["One", "Two"]).build()),
        |tree| tab_at(tree, 0).radius,
        |_, role| BorderRadius::all(role),
        |radius| TabsTokens {
            radius: Some(radius),
            ..TabsTokens::default()
        },
    );
}

/// `@class` and the `style` prop amend the finished paint of every tab, so they reach the selected tab, the others, and a tab under the pointer.
#[test]
fn a_style_amendment_reshapes_every_tab_in_every_state() {
    use telar::testing::{center, moved};

    let flat: SurfaceAmendment = Rc::new(|s: RectStyle| s.with_radius(BorderRadius::all(0.0)));
    let mut tree = mounted(
        TabsProps::props()
            .items(vec!["One", "Two"])
            .style(flat)
            .build(),
    );
    let selected = tab_at(&tree, 0);
    assert!(selected.fill.is_some(), "the selected tab is filled");
    assert_eq!(selected.radius, BorderRadius::all(0.0));
    assert_eq!(
        crate::test_support::drawn_at(&tree, crate::test_support::drawn(Role::Tab)[1]),
        None,
        "a tab neither selected nor hovered paints nothing"
    );
    let (x, y) = center(crate::test_support::drawn(Role::Tab)[1]);
    route(&mut tree, &moved(x, y));
    let hovered = tab_at(&tree, 1);
    assert_eq!(
        hovered.fill.map(|paint| paint.solid_color()),
        Some(telar::use_theme_tokens().highlight_low()),
        "the hover wash is drawn"
    );
    assert_eq!(
        hovered.radius,
        BorderRadius::all(0.0),
        "on the amended shape"
    );
}

#[test]
fn the_padding_tokens_scale_with_the_size() {
    let tokens = TabsTokens {
        pad_x: Some(10.0),
        ..TabsTokens::default()
    };
    assert_eq!(tokens.pad_x(ControlSize::Small), 7.5);
    assert_eq!(tokens.pad_x(ControlSize::Large), 12.5);
}

/// Every tab of a bar stands at the bar's size, and so do the gaps between them.
#[test]
fn the_size_sets_every_tab_s_height_and_the_gap_between_them() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let item = tabs(
            TabsProps::props()
                .items(vec!["One", "Two"])
                .size(size)
                .build(),
        )
        .unwrap();
        lay_out(item.layout_node());
        let _tree = ComponentList::new(item);
        let drawn = crate::test_support::drawn(Role::Tab);
        assert_eq!(drawn.len(), 2, "{size:?}");
        for tab in &drawn {
            assert_eq!(tab.height, shared::control_height(size), "{size:?}");
        }
        let gap = drawn[1].x - (drawn[0].x + drawn[0].width);
        assert!((gap - shared::gap_sm(size)).abs() < 0.5, "{size:?}: {gap}");
    }
}

/// A tab list of values stands every tab at the size it is given, as a bar of indices does.
#[test]
fn a_tab_list_stands_its_tabs_at_its_size() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let item = tab_list(signal(Page::First), pages(), None, None, None, size).unwrap();
        lay_out(item.layout_node());
        let _tree = ComponentList::new(item);
        let drawn = crate::test_support::drawn(Role::Tab);
        assert_eq!(drawn.len(), 3, "{size:?}");
        for tab in &drawn {
            assert_eq!(tab.height, shared::control_height(size), "{size:?}");
        }
    }
}

/// A count after a tab's name reads as its own word, not run into the name.
#[test]
fn a_trailing_item_keeps_a_gap_from_the_name() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = tab_list(
        signal(Page::First),
        vec![Tab::new(Page::First, "Actions").trailing(count_badge())],
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    lay_out(item.layout_node());
    let tree = ComponentList::new(item);
    let at = |wanted: &str| {
        let mut found = None;
        telar::for_each_with_matrix(&tree.commands(), |command, matrix| {
            if let DrawCommand::Text { text, rect, .. } = command
                && text.as_ref() == wanted
            {
                found = Some(telar::transform_clip_rect(matrix, *rect));
            }
        });
        found.unwrap_or_else(|| panic!("{wanted} is drawn"))
    };
    let (name, count) = (at("Actions"), at("7"));
    let gap = count.x - (name.x + name.width);
    assert!(
        (gap - shared::gap_sm(telar::ControlSize::Regular)).abs() < 0.5,
        "{gap}"
    );
}

const MANY: [&str; 6] = [
    "Overview", "Activity", "Settings", "Members", "Billing", "Archive",
];

/// Six tabs in a row `width` wide, the second chosen, laid out and drawn.
fn strip_of(width: f32, selected: RwSignal<usize>) -> (ComponentList, NodeId) {
    strip_after(None, width, selected)
}

/// [`strip_of`] after a box `label` wide, if one is given, that gives way when the row is short as the strip does: a form's label column.
fn strip_after(
    label: Option<f32>,
    width: f32,
    selected: RwSignal<usize>,
) -> (ComponentList, NodeId) {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = tab_list(
        selected,
        MANY.iter()
            .zip(0usize..)
            .map(|(name, i)| Tab::new(i, *name))
            .collect(),
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    let node = item.layout_node();
    let mut row = Vec::new();
    if let Some(label) = label {
        row.push(new_container(LayoutStyle::new().width(label).height(20.0), &[]).unwrap());
    }
    row.push(node);
    let root = new_container(
        LayoutStyle::new().flex_row().width(width).height(100.0),
        &row,
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(width),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(item);
    settle(&mut tree);
    (tree, node)
}

fn settle(tree: &mut ComponentList) {
    for _ in 0..3 {
        telar::relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// Where each tab is drawn, after every transform and clip between it and the surface.
fn tab_rects() -> Vec<telar::Rect> {
    crate::test_support::drawn(Role::Tab)
}

#[test]
fn tabs_that_fit_stand_as_they_are_with_no_arrows() {
    let (_tree, strip) = strip_of(800.0, signal(0));
    let tabs = tab_rects();
    let strip = telar::track_layout(strip).unwrap().get();
    assert_eq!(tabs[0].x, strip.x, "the first tab starts the strip");
    let last = tabs[tabs.len() - 1];
    assert!(
        (last.x + last.width - (strip.x + strip.width)).abs() < 0.5,
        "and the last one ends it: nothing beside them"
    );
}

#[test]
fn an_arrow_chooses_the_tab_before_or_after_the_chosen_one() {
    let selected = signal(0usize);
    let (mut tree, strip) = strip_of(220.0, selected);
    let strip = telar::track_layout(strip).unwrap().get();
    let first = tab_rects()[0];
    assert!(
        first.x > strip.x,
        "an arrow stands before the tabs: {first:?}"
    );
    let y = (first.y + first.height / 2.0) as f64;
    let click = |tree: &mut ComponentList, x: f32| {
        route(tree, &press(x as f64, y));
        route(tree, &release(x as f64, y));
        settle(tree);
    };

    click(&mut tree, strip.x + 4.0);
    assert_eq!(
        selected.get(),
        0,
        "before the first tab there is none to choose"
    );
    click(&mut tree, strip.x + strip.width - 4.0);
    assert_eq!(selected.get(), 1);
    click(&mut tree, strip.x + 4.0);
    assert_eq!(selected.get(), 0);
}

#[test]
fn the_tab_chosen_stands_in_the_middle_of_the_strip() {
    let selected = signal(0usize);
    let (mut tree, strip) = strip_of(220.0, selected);
    let strip = telar::track_layout(strip).unwrap().get();
    selected.set(3);
    settle(&mut tree);
    let chosen = tab_rects()[3];
    let middle = strip.x + strip.width / 2.0;
    assert!(
        (chosen.x + chosen.width / 2.0 - middle).abs() < 1.0,
        "{chosen:?} centered in {strip:?}"
    );
}

/// A mouse with one wheel moves the strip too, and moving it chooses nothing.
#[test]
fn the_wheel_moves_the_tabs_along_without_choosing_one() {
    let selected = signal(0usize);
    let (mut tree, _) = strip_of(220.0, selected);
    let first = tab_rects()[0];
    route(
        &mut tree,
        &telar::Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y: -40.0 },
            x: (first.x + first.width / 2.0) as f64,
            y: (first.y + first.height / 2.0) as f64,
        },
    );
    settle(&mut tree);
    assert_eq!(tab_rects()[0].x, first.x - 40.0);
    assert_eq!(selected.get(), 0);
}

/// A strip a little short of room beside a box that gives way too keeps its arrows from one frame to the next, and keeps the tabs where the wheel moved them.
#[test]
fn a_strip_squeezed_beside_a_box_that_gives_way_holds_still() {
    let (_, alone) = strip_of(2000.0, signal(0));
    let list = telar::track_layout(alone).unwrap().get().width;
    let label = 120.0;
    let (mut tree, strip) = strip_after(Some(label), list + label - 4.0, signal(0));
    let strip = telar::track_layout(strip).unwrap().get();
    let drawn = tab_rects();
    assert!(
        drawn[0].x > strip.x,
        "an arrow stands before the tabs: {drawn:?}"
    );
    settle(&mut tree);
    assert_eq!(
        tab_rects(),
        drawn,
        "the next frame draws the tabs where they were"
    );

    let first = drawn[0];
    route(
        &mut tree,
        &telar::Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y: -40.0 },
            x: (first.x + first.width / 2.0) as f64,
            y: (first.y + first.height / 2.0) as f64,
        },
    );
    settle(&mut tree);
    let moved = tab_rects();
    assert_ne!(moved, drawn, "the wheel moved the tabs");
    settle(&mut tree);
    assert_eq!(tab_rects(), moved, "and they stay where it left them");
}

/// A list a fraction wider than the whole-pixel view snapping gave it fits: read as overflowing, the arrows would come and go every frame.
#[test]
fn a_list_overflows_its_view_only_by_more_than_snapping_opens_between_them() {
    assert!(!overflows(480.62, 480.0));
    assert!(!overflows(480.0, 480.0));
    assert!(overflows(500.0, 480.0));
}

fn count_badge() -> Children {
    Children::one(|| {
        let badge = Text::declaring(|| "7".to_string(), LayoutStyle::new(), |t| t)?;
        Ok(box_item(badge))
    })
}

/// An icon tab is built inside the tooltip that names it, and is walked by the arrows like any other.
#[test]
fn the_arrows_walk_tabs_drawn_as_icons() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let selected = signal(Page::First);
    let item = tab_list(
        selected,
        pages()
            .into_iter()
            .map(|tab| tab.icon(telar::icon!("lucide:square")))
            .collect(),
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    lay_out(item.layout_node());
    let mut tree = ComponentList::new(item);
    telar::focus::focus_next();
    route(&mut tree, &named(NamedKey::ArrowRight));
    assert_eq!(selected.get(), Page::Second);
    assert_eq!(focused_tab(&tree).as_deref(), Some("Second"));
    telar::focus::clear();
}

#[test]
fn every_tab_keeps_the_arrows_the_edges_and_its_activation_keys() {
    let keys = crate::test_support::declared_keys(Role::Tab, || {
        mounted(
            TabsProps::props()
                .items(vec!["One", "Two", "Three"])
                .build(),
        )
    });
    assert_eq!(
        keys,
        vec![ConsumedKeys::HORIZONTAL_ARROWS | ConsumedKeys::EDGES | ConsumedKeys::ACTIVATION; 3],
    );
}

/// Every text drawn while the keyboard is on the only tab, `tab`.
fn drawn_with_the_keyboard_on(tab: Tab<Page>) -> Vec<String> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = tab_list(
        signal(Page::First),
        vec![tab],
        None,
        None,
        None,
        ControlSize::Regular,
    )
    .unwrap();
    let node = item.layout_node();
    lay_out(node);
    let tree = ComponentList::new(item);
    telar::focus::focus_next();
    lay_out(node);
    let drawn = tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect();
    telar::focus::clear();
    drawn
}

/// A tab drawn as its words shows them already, so its hint is the shortcut alone; one drawn as an icon is named by its hint too.
#[test]
fn a_tab_s_hint_names_it_only_where_its_words_are_not_drawn() {
    let worded = drawn_with_the_keyboard_on(Tab::new(Page::First, "First").shortcut("Alt+1"));
    assert_eq!(worded, ["First", "Alt+1"]);
    let pictured = drawn_with_the_keyboard_on(
        Tab::new(Page::First, "First")
            .icon(telar::icon!("lucide:square"))
            .shortcut("Alt+1"),
    );
    assert!(
        pictured.ends_with(&["First".to_string(), "Alt+1".to_string()]),
        "{pictured:?}"
    );
}

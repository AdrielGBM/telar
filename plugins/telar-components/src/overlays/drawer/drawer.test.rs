use crate::test_support::{PanelRole, PanelTheme, find_text, tall_body, text_body};
use crate::{DrawerProps, DrawerTokens, drawer};
use telar::{
    AvailableSpace, BorderRadius, Children, Color, ComponentList, ControlSize, Direction,
    DrawCommand, LayoutStyle, Reactive, RectStyle, ShapeStyle, Side, ThemeTokens, compute_layout,
    focus::Role, new_container, relayout_if_dirty, signal,
};

const FILTERS: telar::OverlayName = telar::OverlayName::new("filters-test");

#[test]
fn a_named_drawer_opens_and_closes_by_its_name() {
    crate::test_support::fresh_layout_runtime();
    telar::close_overlay(FILTERS);
    let drawer = drawer(
        DrawerProps::props()
            .open(FILTERS)
            .title("Filters")
            .children(text_body("Drawer body"))
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[drawer.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let tree = ComponentList::new(drawer);
    assert!(
        !find_text(&tree.commands(), "Drawer body"),
        "a closed name draws nothing"
    );

    telar::open_overlay(FILTERS);
    relayout_if_dirty();
    assert!(
        find_text(&tree.commands(), "Drawer body"),
        "opening the name shows the panel"
    );

    telar::close_overlay(FILTERS);
    relayout_if_dirty();
    assert!(
        !find_text(&tree.commands(), "Drawer body"),
        "closing the name hides it"
    );
}

/// An open drawer titled "Filters" holding `body` in a window of `window`.
fn open_drawer_in(
    window: (f32, f32),
    body: Children,
    props: DrawerProps,
) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_surface_size(telar::Size::new(window.0, window.1));
    let tree = telar::testing::scoped(|| {
        let drawer = drawer(DrawerProps {
            open: Some(signal(true).into()),
            title: Reactive::constant("Filters".to_string()),
            children: body,
            ..props
        })
        .unwrap();
        let root = new_container(
            LayoutStyle::new()
                .flex_column()
                .width(window.0)
                .height(window.1),
            &[drawer.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(window.0),
            AvailableSpace::Definite(window.1),
        )
        .unwrap();
        ComponentList::new(drawer)
    });
    relayout_if_dirty();
    tree
}

fn open_drawer(props: DrawerProps) -> telar::testing::Scoped<ComponentList> {
    open_drawer_in((400.0, 400.0), text_body("Drawer body"), props)
}

/// The panel's box and paint, found where a reader is told the drawer is.
fn panel(tree: &ComponentList) -> (telar::Rect, RectStyle) {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let panel = nodes
        .iter()
        .find(|node| node.role == Role::Dialog)
        .expect("the drawer is open");
    (
        panel.rect,
        crate::test_support::painted_at(tree, panel.rect),
    )
}

fn rounded(left: f32, right: f32) -> BorderRadius {
    BorderRadius {
        top_left: left,
        top_right: right,
        bottom_right: right,
        bottom_left: left,
    }
}

fn plain_theme(tokens: Option<DrawerTokens>) {
    telar::set_theme(PanelTheme {
        role: PanelRole::Dialog,
        radius: 9.0,
        tokens,
    });
}

#[test]
fn the_panel_rounds_the_side_facing_the_page_by_the_dialog_role() {
    crate::test_support::assert_panel_corner_follows_its_role(
        PanelRole::Dialog,
        || open_drawer(DrawerProps::props().title("Layers").build()),
        |tree| panel(tree).1.radius,
        |radius| rounded(0.0, radius),
        |radius| DrawerTokens {
            radius: Some(radius),
            ..DrawerTokens::default()
        },
    );
}

/// Which edges of a 400 × 400 surface reading `direction` a drawer on `side` touches, as (top, right, bottom, left), and the corners it rounds.
fn pinned(side: Side, direction: Direction) -> ((bool, bool, bool, bool), BorderRadius) {
    plain_theme(None);
    telar::set_direction(direction);
    let tree = open_drawer(DrawerProps::props().title("Layers").side(side).build());
    let (rect, paint) = panel(&tree);
    telar::set_direction(Direction::Ltr);
    (
        (
            rect.y == 0.0,
            rect.x + rect.width == 400.0,
            rect.y + rect.height == 400.0,
            rect.x == 0.0,
        ),
        paint.radius,
    )
}

#[test]
fn a_drawer_at_the_end_opens_on_the_right_of_a_left_to_right_surface_and_on_the_left_of_a_right_to_left_one()
 {
    assert_eq!(
        pinned(Side::End, Direction::Ltr),
        ((true, true, true, false), rounded(9.0, 0.0))
    );
    assert_eq!(
        pinned(Side::End, Direction::Rtl),
        ((true, false, true, true), rounded(0.0, 9.0))
    );
    assert_eq!(
        pinned(Side::Start, Direction::Rtl),
        ((true, true, true, false), rounded(9.0, 0.0)),
        "and the start the other way round"
    );
}

/// A drawer declared inside a right-to-left region of a left-to-right surface reads the way that region does: its start is the right edge of the surface, where it is pinned, rounded on the side facing the page.
#[test]
fn a_drawer_at_the_start_of_a_right_to_left_region_opens_on_the_right() {
    use telar::Accessible;
    plain_theme(None);
    crate::test_support::fresh_layout_runtime();
    let tree = telar::testing::mount(
        || {
            let drawer = drawer(
                DrawerProps::props()
                    .open(signal(true))
                    .title("Filters")
                    .children(text_body("Drawer body"))
                    .side(Side::Start)
                    .build(),
            )
            .expect("the drawer builds");
            telar::Container::new(LayoutStyle::new().width(100.0), vec![drawer])
                .expect("the region builds")
                .dir(Direction::Rtl)
        },
        400,
        400,
    );
    telar::testing::settle_motion();
    relayout_if_dirty();
    let (rect, paint) = panel(&tree);
    assert_eq!(rect.x + rect.width, 400.0, "{rect:?}");
    assert_eq!(paint.radius, rounded(9.0, 0.0));
}

#[test]
fn a_drawer_above_or_below_spans_the_surface_s_width_and_rounds_the_corners_facing_the_page() {
    let (edges, corners) = pinned(Side::Above, Direction::Ltr);
    assert_eq!(edges, (true, true, false, true));
    assert_eq!(
        corners,
        BorderRadius {
            top_left: 0.0,
            top_right: 0.0,
            bottom_right: 9.0,
            bottom_left: 9.0,
        }
    );
    let (edges, corners) = pinned(Side::Below, Direction::Ltr);
    assert_eq!(edges, (false, true, true, true));
    assert_eq!(
        corners,
        BorderRadius {
            top_left: 9.0,
            top_right: 9.0,
            bottom_right: 0.0,
            bottom_left: 0.0,
        }
    );
}

#[test]
fn a_style_amendment_repaints_the_panel_and_an_absent_one_leaves_the_surface() {
    let transparent = |paint: RectStyle, _: telar::Rect| paint.with_fill(Color::TRANSPARENT);
    let tree = open_drawer(
        DrawerProps::props()
            .title("Layers")
            .style(transparent)
            .build(),
    );
    assert_eq!(
        panel(&tree).1.fill.map(|paint| paint.solid_color()),
        Some(Color::TRANSPARENT)
    );
    drop(tree);
    let tree = open_drawer(DrawerProps::props().title("Layers").build());
    assert_eq!(
        panel(&tree).1.fill.map(|paint| paint.solid_color()),
        Some(crate::shared::surface())
    );
}

#[test]
fn an_unset_extent_is_the_tokens_and_a_named_one_wins() {
    plain_theme(Some(DrawerTokens {
        extent: Some(250.0),
        ..DrawerTokens::default()
    }));
    let tree = open_drawer(DrawerProps::props().title("Layers").build());
    assert_eq!(panel(&tree).0.width, 250.0);
    drop(tree);

    let tree = open_drawer(DrawerProps::props().title("Layers").extent(180.0).build());
    assert_eq!(panel(&tree).0.width, 180.0, "the drawer's own extent wins");
}

/// An unset panel is the measure of the drawer's own size wide, and the widths and pad its tokens name at the regular size scale with it.
#[test]
fn the_panel_s_extent_and_pad_follow_the_drawer_s_size() {
    plain_theme(None);
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let tree = open_drawer(DrawerProps::props().title("Layers").size(size).build());
        assert_eq!(
            panel(&tree).0.width,
            crate::metrics::measure(size, 20.0),
            "{size:?}"
        );
    }
    let tokens = DrawerTokens {
        extent: Some(250.0),
        pad: Some(10.0),
        ..DrawerTokens::default()
    };
    let large = ControlSize::Large;
    assert_eq!(
        (tokens.extent(large), tokens.pad(large)),
        ((250.0 * large.text_scale()).round(), 10.0 * large.scale())
    );
    let unset = DrawerTokens::default();
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        assert_eq!(
            unset.pad(size),
            crate::metrics::gap_xl(size),
            "an unset pad is the extra-large gap of the drawer's size"
        );
    }
}

#[derive(Clone)]
struct Dimmed;

impl ThemeTokens for Dimmed {
    fn overlay(&self) -> Color {
        Color::rgba(0.2, 0.1, 0.0, 0.6)
    }
}

#[test]
fn a_style_amendment_restyles_the_panel_over_the_theme_s_scrim() {
    telar::set_theme(Dimmed);
    let ink = Color::rgb(0.1, 0.5, 0.9);
    let tree = open_drawer(
        DrawerProps::props()
            .title("Layers")
            .side(Side::End)
            .style(move |paint: RectStyle, _: telar::Rect| paint.with_fill(ink))
            .build(),
    );
    let paint = panel(&tree).1;
    assert_eq!(paint.fill, Some(ink.into()));
    assert_eq!(
        paint.radius.top_right, 0.0,
        "what the amendment left alone is the drawer's own"
    );
    assert!(tree.commands().iter().any(|command| matches!(
        command,
        DrawCommand::Rect { style, .. } if style.fill == Some(Dimmed.overlay().into())
    )));
}

#[test]
fn a_panel_reaching_past_the_window_leaves_the_peek_of_the_page_in_view() {
    plain_theme(Some(DrawerTokens {
        peek: Some(30.0),
        ..DrawerTokens::default()
    }));
    for width in [150.0, 280.0] {
        let tree = open_drawer_in(
            (width, 400.0),
            text_body("Drawer body"),
            DrawerProps::props().title("Layers").extent(500.0).build(),
        );
        let rect = panel(&tree).0;
        assert_eq!(
            (rect.x, rect.x + rect.width),
            (0.0, width - 30.0),
            "{rect:?}"
        );
    }
    let tree = open_drawer_in(
        (400.0, 200.0),
        tall_body(40),
        DrawerProps::props()
            .title("Layers")
            .side(Side::Below)
            .build(),
    );
    let rect = panel(&tree).0;
    assert_eq!((rect.y, rect.y + rect.height), (30.0, 200.0), "{rect:?}");
}

/// A drawer above or below is as tall as what it holds: more of it makes it taller, and the drawer's own extent still wins.
#[test]
fn a_panel_above_or_below_is_as_tall_as_what_it_holds() {
    let height = |body: Children, props: DrawerProps| {
        panel(&open_drawer_in((400.0, 400.0), body, props)).0.height
    };
    let short = height(
        tall_body(1),
        DrawerProps::props()
            .title("Layers")
            .side(Side::Below)
            .build(),
    );
    let longer = height(
        tall_body(3),
        DrawerProps::props()
            .title("Layers")
            .side(Side::Above)
            .build(),
    );
    assert!(short < longer && longer < 400.0, "{short} {longer}");
    assert_eq!(
        height(
            tall_body(1),
            DrawerProps::props()
                .title("Layers")
                .side(Side::Below)
                .extent(300.0)
                .build()
        ),
        300.0
    );
}

/// An inset floats the panel off every edge of the window by that much and rounds all its corners.
#[test]
fn an_inset_floats_the_panel_off_the_window_s_edges_and_rounds_every_corner() {
    plain_theme(Some(DrawerTokens {
        inset: Some(12.0),
        ..DrawerTokens::default()
    }));
    let tree = open_drawer(DrawerProps::props().title("Layers").side(Side::End).build());
    let (rect, paint) = panel(&tree);
    assert_eq!(
        (rect.y, rect.x + rect.width, rect.y + rect.height),
        (12.0, 388.0, 388.0)
    );
    assert_eq!(paint.radius, BorderRadius::all(9.0));
}

#[test]
fn a_tall_body_scrolls_inside_a_panel_as_tall_as_the_window_and_is_named_after_it() {
    let tree = open_drawer_in(
        (400.0, 300.0),
        tall_body(40),
        DrawerProps::props().title("Layers").build(),
    );
    let rect = panel(&tree).0;
    assert!(rect.y >= 0.0 && rect.y + rect.height <= 300.0, "{rect:?}");

    let close = crate::test_support::drawn(Role::Button);
    assert_eq!(close.len(), 1, "the Close button is on screen");
    assert!(close[0].y >= rect.y, "{close:?} {rect:?}");

    let stops = telar::focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::ScrollArea)
        .filter_map(|exposed| telar::visible_rect(exposed.node))
        .collect::<Vec<_>>();
    assert_eq!(
        stops.len(),
        1,
        "an overflowing body is a stop the keyboard can scroll"
    );
    assert!(stops[0].y + stops[0].height <= rect.y + rect.height);

    let names: Vec<String> = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::ScrollArea)
        .map(|node| node.name)
        .collect();
    assert_eq!(names, ["Filters"], "named as the drawer is");
}

/// The headings a reader meets in the open drawer, each with the role of the node holding it.
fn headings(tree: &ComponentList) -> Vec<(Role, String, Option<Role>)> {
    let nodes = telar::inspect::snapshot(&tree.commands());
    nodes
        .iter()
        .filter(|node| matches!(node.role, Role::Heading(_)))
        .map(|node| {
            let parent = node.parent.map(|parent| nodes[parent].role.clone());
            (node.role.clone(), node.name.clone(), parent)
        })
        .collect()
}

#[test]
fn the_title_is_a_second_level_heading_inside_the_drawer() {
    let tree = open_drawer(DrawerProps::props().title("Layers").build());
    assert_eq!(
        headings(&tree),
        vec![(
            Role::Heading(telar::HeadingLevel::Two),
            "Filters".to_string(),
            Some(Role::Dialog)
        )]
    );
}

#[test]
fn the_title_takes_the_heading_level_it_is_given() {
    let tree = open_drawer(
        DrawerProps::props()
            .title("Layers")
            .heading_level(telar::HeadingLevel::Three)
            .build(),
    );
    assert_eq!(
        headings(&tree),
        vec![(
            Role::Heading(telar::HeadingLevel::Three),
            "Filters".to_string(),
            Some(Role::Dialog)
        )]
    );
}

/// Every opening runs `on_open` once, before what the drawer holds is built, and `on_close` once as it ends, whether the person closed it or the app wrote false to its `open`.
#[test]
fn each_opening_of_a_drawer_is_told_once_whoever_opens_and_closes_it() {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_surface_size(telar::Size::new(400.0, 400.0));
    let told = crate::test_support::Told::default();
    let open = signal(false);
    let tree = telar::testing::scoped(|| {
        let drawer = drawer(
            DrawerProps::props()
                .open(open)
                .title("Filters")
                .on_open(told.on_open())
                .on_close(told.on_close())
                .children(told.body())
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[drawer.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(drawer)
    });
    relayout_if_dirty();
    assert!(told.so_far().is_empty(), "nothing is told while it is shut");

    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();
    assert_eq!(told.so_far(), ["open", "body"]);

    open.set(false);
    relayout_if_dirty();
    assert_eq!(
        told.so_far(),
        ["open", "body", "close"],
        "the app closed it"
    );

    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();
    assert!(telar::dismiss_top(telar::CloseCause::Escape));
    relayout_if_dirty();
    assert!(!open.peek(), "the person closed it");
    assert_eq!(
        told.so_far(),
        ["open", "body", "close", "open", "body", "close"]
    );
}

#[test]
fn the_bar_of_a_tall_body_stands_beside_its_lines() {
    let tree = open_drawer_in(
        (400.0, 400.0),
        crate::test_support::tall_body(40),
        DrawerProps::props().title("Filters").build(),
    );
    crate::test_support::assert_the_bar_stands_beside_the_lines(&tree);
}

/// Whether each control an open drawer on `side` of a window too short for its title and its footer together holds is brought wholly into view as the keyboard reaches it.
fn reached_in_view(side: Side) -> Vec<(&'static str, bool)> {
    use telar::{Container, box_item};
    let window = (600.0, 130.0);
    let named = |label: &'static str| {
        crate::button(crate::ButtonProps::props().label(label).build()).expect("a button builds")
    };
    let body = Children::new(move || {
        let apart = Container::new(LayoutStyle::new().height(200.0).shrink(0.0), vec![])?;
        Ok(vec![named("First"), box_item(apart), named("Last")])
    });
    let props = DrawerProps::props()
        .title("Filters")
        .description("What the list leaves out")
        .side(side)
        .footer(Children::one(move || Ok(named("Apply"))))
        .build();
    let tree = open_drawer_in(window, body, props);
    telar::testing::settle_motion();
    let window = telar::Rect::new(0.0, 0.0, window.0, window.1);
    ["Close", "First", "Last", "Apply"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let buttons = telar::focus::exposed()
                .into_iter()
                .filter(|exposed| exposed.role == Role::Button);
            let button = buttons.map(|button| button.id).nth(index);
            telar::focus::request(button.expect("the drawer holds it"));
            relayout_if_dirty();
            let _ = tree.commands();
            relayout_if_dirty();
            let drawn = crate::test_support::drawn(Role::Button)[index];
            (name, crate::test_support::inside(drawn, window))
        })
        .collect()
}

/// On a phone lying on its side with its keyboard up, the title and the footer leave the body no room between them: nothing stays put then, whichever edge the drawer is pinned to.
#[test]
fn a_drawer_in_too_little_room_scrolls_whole_on_every_edge() {
    for side in [Side::Start, Side::End, Side::Above, Side::Below] {
        for (name, in_view) in reached_in_view(side) {
            assert!(in_view, "{name} on {side:?}");
        }
    }
}

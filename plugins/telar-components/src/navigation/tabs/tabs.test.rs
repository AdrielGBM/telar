use std::cell::{Cell, RefCell};
use std::rc::Rc;

use telar::{
    AccessNode, Axis, BorderRadius, Children, ComponentList, Container, ControlSize, DrawCommand,
    LayoutItem as _, LayoutStyle, Rect, Role, RwSignal, box_item, inspect, relayout_if_dirty,
    signal,
};

use crate::test_support::{
    Does, Done, TokensTheme, doing, drawn, painted_at, tabs_named, text_body,
};
use crate::{TabProps, TabsAppearance, TabsProps, TabsTokens, tab, tabs};
use telar::testing::{press, release, route};

fn mounted(appearance: TabsAppearance) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let bar = tabs(
        TabsProps::props()
            .value(signal("Design"))
            .label("Mode")
            .appearance(appearance)
            .children(tabs_named(&["Design", "Prototype"]))
            .build(),
    )
    .unwrap();
    telar::testing::lay_out_row(bar.layout_node(), 400.0, 100.0);
    ComponentList::new(bar)
}

fn chosen_tab(tree: &ComponentList) -> telar::RectStyle {
    painted_at(tree, drawn(Role::Tab)[0])
}

#[test]
fn the_corner_is_the_theme_s_control_role_until_the_tabs_tokens_name_one() {
    crate::test_support::assert_corner_follows_the_role_until_the_tokens_name_one(
        || mounted(TabsAppearance::Segmented),
        |tree| chosen_tab(tree).radius,
        |_, role| BorderRadius::all(role),
        |radius| TabsTokens {
            radius: Some(radius),
            ..TabsTokens::default()
        },
    );
}

/// The line marking the chosen tab of a line bar is as wide as the tokens say, on the edge the bar's rule runs along.
#[test]
fn the_line_under_the_chosen_tab_is_as_wide_as_the_tokens_say() {
    telar::set_theme(TokensTheme {
        role: 4.0,
        tokens: Some(TabsTokens {
            line_width: Some(3.0),
            ..TabsTokens::default()
        }),
    });
    let tree = mounted(TabsAppearance::Line);
    let border = chosen_tab(&tree).border.expect("the chosen tab is marked");
    assert_eq!(border.widths, [0.0, 0.0, 3.0, 0.0]);
}

/// A bar of two tabs, `Design` and `Prototype`, each with a panel whose builds are counted in `builds`, `Design` chosen.
fn with_panels(value: RwSignal<&'static str>, builds: Rc<Cell<[u32; 2]>>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let panel = move |at: usize, text: &'static str| {
        let builds = Rc::clone(&builds);
        Children::new(move || {
            let mut counted = builds.get();
            counted[at] += 1;
            builds.set(counted);
            text_body(text).build()
        })
    };
    let children = Children::new(move || {
        [("Design", 0), ("Prototype", 1)]
            .into_iter()
            .map(|(name, at)| {
                tab(TabProps::props()
                    .value(name)
                    .label(name)
                    .children(panel(at, name))
                    .build())
            })
            .collect()
    });
    let bar = tabs(
        TabsProps::props()
            .value(value)
            .label("Mode")
            .children(children)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out_row(bar.layout_node(), 400.0, 200.0);
    ComponentList::new(bar)
}

fn node(tree: &ComponentList, role: Role, name: &str) -> Option<AccessNode> {
    relayout_if_dirty();
    inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == role && node.name == name)
}

/// The chosen tab names the panel shown as the one it controls, and a tab not chosen names none.
#[test]
fn the_chosen_tab_controls_the_panel_shown() {
    let value = signal("Design");
    let tree = with_panels(value, Rc::default());
    let shown = node(&tree, Role::TabPanel, "Design").expect("the chosen tab's panel is shown");
    let design = node(&tree, Role::Tab, "Design").expect("the tab is drawn");
    assert_eq!(design.controls, shown.id);
    assert_eq!(node(&tree, Role::Tab, "Prototype").unwrap().controls, None);

    value.set("Prototype");
    let shown = node(&tree, Role::TabPanel, "Prototype").expect("the panel follows the choice");
    assert!(node(&tree, Role::TabPanel, "Design").is_none());
    assert_eq!(
        node(&tree, Role::Tab, "Prototype").unwrap().controls,
        shown.id
    );
    assert_eq!(node(&tree, Role::Tab, "Design").unwrap().controls, None);
}

/// A panel is built the first time its tab is chosen and kept from then on, and a panel never chosen is never built.
#[test]
fn a_panel_is_built_once_when_its_tab_is_first_chosen() {
    let value = signal("Design");
    let builds = Rc::new(Cell::new([0, 0]));
    let tree = with_panels(value, Rc::clone(&builds));
    node(&tree, Role::TabPanel, "Design");
    assert_eq!(builds.get(), [1, 0]);

    for name in ["Prototype", "Design", "Prototype"] {
        value.set(name);
        node(&tree, Role::TabPanel, name).expect("the chosen tab's panel is shown");
    }
    assert_eq!(builds.get(), [1, 1]);
}

#[test]
fn the_spacing_tokens_scale_with_the_size() {
    let tokens = TabsTokens {
        pad_x: Some(10.0),
        inset: Some(4.0),
        ..TabsTokens::default()
    };
    assert_eq!(tokens.pad_x(ControlSize::Small), 7.5);
    assert_eq!(tokens.pad_x(ControlSize::Large), 12.5);
    assert_eq!(tokens.inset(ControlSize::Small), 3.0);
    assert_eq!(tokens.inset(ControlSize::Large), 5.0);
}

const NARROW: f32 = 240.0;

/// A bar too narrow for its eight tabs, `Tab 1` to `Tab 8`, read in `direction`, with `chosen` chosen.
fn narrow_bar(direction: telar::Direction, chosen: RwSignal<&'static str>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::set_direction(direction);
    const NAMES: [&str; 8] = [
        "Tab 1", "Tab 2", "Tab 3", "Tab 4", "Tab 5", "Tab 6", "Tab 7", "Tab 8",
    ];
    let bar = tabs(
        TabsProps::props()
            .value(chosen)
            .label("Panels")
            .children(tabs_named(&NAMES))
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(bar.layout_node(), NARROW, 100.0);
    relayout_if_dirty();
    ComponentList::new(bar)
}

/// The middle of each tab as drawn, in reading order.
fn tab_middles() -> Vec<f32> {
    relayout_if_dirty();
    drawn(Role::Tab)
        .into_iter()
        .map(|tab| tab.x + tab.width / 2.0)
        .collect()
}

#[test]
fn right_to_left_a_narrow_bar_opens_at_its_first_tab_and_keeps_the_chosen_one_in_its_middle() {
    let chosen = signal("Tab 1");
    let _tree = narrow_bar(telar::Direction::Rtl, chosen);
    let middles = tab_middles();
    assert!(
        middles[0] > NARROW / 2.0 && middles[0] < NARROW,
        "the first tab shows at the right, where the bar starts: {middles:?}"
    );

    chosen.set("Tab 5");
    let middles = tab_middles();
    let strip_middle = NARROW / 2.0;
    assert!(
        (middles[4] - strip_middle).abs() < 40.0,
        "the chosen tab is brought to the middle of the strip: {middles:?}"
    );
    assert!(
        middles[0] > NARROW,
        "the first has gone past the right edge: {middles:?}"
    );

    chosen.set("Tab 8");
    let middles = tab_middles();
    assert!(
        middles[7] > 0.0 && middles[7] < strip_middle,
        "the last tab stops short of the middle, at the strip's left end: {middles:?}"
    );
}

#[test]
fn a_narrow_bar_keeps_the_chosen_tab_in_its_middle() {
    let chosen = signal("Tab 1");
    let _tree = narrow_bar(telar::Direction::Ltr, chosen);
    assert!(
        tab_middles()[0] < NARROW / 2.0,
        "the first tab shows at the left"
    );
    chosen.set("Tab 5");
    let middles = tab_middles();
    assert!(
        (middles[4] - NARROW / 2.0).abs() < 40.0,
        "the chosen tab is brought to the middle of the strip: {middles:?}"
    );
}

#[test]
fn a_narrow_bar_whose_direction_flips_while_shown_keeps_the_chosen_tab_where_it_was_from_its_start()
{
    let chosen = signal("Tab 1");
    let _tree = narrow_bar(telar::Direction::Ltr, chosen);

    telar::set_direction(telar::Direction::Rtl);
    let middles = tab_middles();
    assert!(
        middles[0] > NARROW / 2.0 && middles[0] < NARROW,
        "the first tab shows at the right, where the bar now starts: {middles:?}"
    );

    chosen.set("Tab 5");
    telar::set_direction(telar::Direction::Ltr);
    let middles = tab_middles();
    assert!(
        (middles[4] - NARROW / 2.0).abs() < 40.0,
        "the chosen tab stays in the middle of the strip: {middles:?}"
    );
}

/// A bar of the eight tabs of [`narrow_bar`] laid out `width` wide, its tabs fading as `fade_edges` says, or as they do by default with `None`.
fn bar_of_eight(width: f32, fade_edges: Option<bool>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::set_direction(telar::Direction::Ltr);
    const NAMES: [&str; 8] = [
        "Tab 1", "Tab 2", "Tab 3", "Tab 4", "Tab 5", "Tab 6", "Tab 7", "Tab 8",
    ];
    let props = TabsProps::props()
        .value(signal("Tab 1"))
        .label("Panels")
        .children(tabs_named(&NAMES));
    let props = match fade_edges {
        Some(fade) => props.fade_edges(fade),
        None => props,
    };
    let bar = tabs(props.build()).unwrap();
    telar::testing::lay_out(bar.layout_node(), width, 100.0);
    relayout_if_dirty();
    ComponentList::new(bar)
}

/// Whether the tree draws anything through a mask, which is how a scroll fades its edges.
fn masked(tree: &ComponentList) -> bool {
    tree.commands().iter().any(|command| {
        matches!(
            command,
            telar::DrawCommand::PushLayer {
                mask: telar::LayerMask::Source,
                ..
            }
        )
    })
}

#[test]
fn a_bar_too_narrow_for_its_tabs_fades_them_toward_the_edges_they_run_past() {
    assert!(masked(&bar_of_eight(NARROW, None)));
}

#[test]
fn a_bar_whose_tabs_fit_fades_nothing() {
    assert!(!masked(&bar_of_eight(1200.0, None)));
}

#[test]
fn a_bar_told_not_to_fade_shows_its_tabs_whole_where_they_run_on() {
    assert!(!masked(&bar_of_eight(NARROW, Some(false))));
}

/// Where the hint of the first of two icon tabs is drawn, and where that tab is, with the tabs running along `orientation` in the middle of the surface and the keyboard on the tab.
fn hint_and_first_tab(orientation: Axis) -> (Rect, Rect) {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let tree = telar::testing::scoped(|| {
        let bar = tabs(
            TabsProps::props()
                .value(signal("Layers"))
                .label("Panels")
                .orientation(orientation)
                .children(Children::new(|| {
                    ["Layers", "Assets"]
                        .into_iter()
                        .map(|name| {
                            tab(TabProps::props()
                                .value(name)
                                .label(name)
                                .icon("lucide:layers")
                                .build())
                        })
                        .collect()
                }))
                .build(),
        )
        .unwrap();
        let root = Container::new(
            LayoutStyle::new()
                .flex_row()
                .width(400.0)
                .height(400.0)
                .pad_x(150.0)
                .pad_y(150.0),
            vec![bar],
        )
        .unwrap();
        telar::testing::lay_out(root.layout_node(), 400.0, 400.0);
        ComponentList::new(box_item(root))
    });
    let _ = tree.commands();
    telar::focus::focus_next();
    for _ in 0..4 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
    let mut hint = None;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let DrawCommand::Text { text, rect, .. } = command
            && text.as_ref() == "Layers"
        {
            hint.get_or_insert(telar::backend::transform_clip_rect(matrix, *rect));
        }
    });
    (hint.expect("the tab's hint shows"), drawn(Role::Tab)[0])
}

/// An icon tab's hint stands below it in a row of tabs, and beside it, toward the end the surface reads to, in a column, where below would cover the next tab.
#[test]
fn an_icon_tab_s_hint_stands_clear_of_the_tabs_beside_it() {
    let (hint, tab) = hint_and_first_tab(Axis::Horizontal);
    assert!(hint.y >= tab.y + tab.height, "{hint:?} below {tab:?}");
    let (hint, tab) = hint_and_first_tab(Axis::Vertical);
    assert!(hint.x >= tab.x + tab.width, "{hint:?} after {tab:?}");
}

/// A bar of tabs named as `names` reads, each disabled while `disabled` reads its name, over `value` where one is handed, and what it told of.
fn changing_bar(
    names: RwSignal<Vec<&'static str>>,
    disabled: RwSignal<Vec<&'static str>>,
    value: Option<RwSignal<&'static str>>,
) -> (ComponentList, Rc<RefCell<Vec<&'static str>>>) {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let children = Children::one(move || {
        let list = telar::ReactiveList::new(
            LayoutStyle::row(),
            move || names.get(),
            |name| *name,
            move |name| {
                let name = name.peek();
                tab(TabProps::props()
                    .value(name)
                    .label(name)
                    .disabled(telar::Reactive::of(move || {
                        disabled.with(|disabled| disabled.contains(&name))
                    }))
                    .build())
            },
        )?;
        Ok(telar::box_item(list))
    });
    let told = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&told);
    let bar = tabs(
        TabsProps::props()
            .maybe_value(value.map(telar::Binding::from))
            .label("Mode")
            .on_change(move |name| sink.borrow_mut().push(name))
            .children(children)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out_row(bar.layout_node(), 400.0, 200.0);
    let tree = ComponentList::new(bar);
    relayout_if_dirty();
    (tree, told)
}

/// The name of the tab a reader hears as the one chosen.
fn chosen_name(tree: &ComponentList) -> Option<String> {
    relayout_if_dirty();
    inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Tab && node.toggled == Some(telar::Toggled::On))
        .map(|node| node.name)
}

const MODES: [&str; 4] = ["Design", "Prototype", "Inspect", "Share"];

#[test]
fn a_bar_with_its_own_value_starts_at_the_first_tab_that_can_be_used() {
    let (tree, told) = changing_bar(
        signal(MODES.to_vec()),
        signal(vec!["Design", "Prototype"]),
        None,
    );
    assert_eq!(chosen_name(&tree).as_deref(), Some("Inspect"));
    assert!(told.borrow().is_empty(), "nobody chose it");
}

#[test]
fn a_bar_whose_chosen_tab_is_disabled_goes_to_the_nearest_that_can_be_used() {
    let disabled = signal(vec![]);
    let (tree, told) = changing_bar(signal(MODES.to_vec()), disabled, None);
    assert_eq!(chosen_name(&tree).as_deref(), Some("Design"));
    disabled.set(vec!["Design"]);
    assert_eq!(chosen_name(&tree).as_deref(), Some("Prototype"));
    disabled.set(vec!["Prototype", "Inspect"]);
    assert_eq!(chosen_name(&tree).as_deref(), Some("Design"));
    assert_eq!(*told.borrow(), ["Prototype", "Design"]);
}

#[test]
fn a_bar_whose_chosen_tab_goes_takes_the_one_after_it_or_else_the_one_before() {
    let names = signal(MODES.to_vec());
    let (tree, told) = changing_bar(names, signal(vec!["Design"]), None);
    assert_eq!(chosen_name(&tree).as_deref(), Some("Prototype"));
    names.set(vec!["Design", "Inspect", "Share"]);
    assert_eq!(chosen_name(&tree).as_deref(), Some("Inspect"));
    names.set(vec!["Design", "Share"]);
    names.set(vec!["Prototype", "Design"]);
    assert_eq!(chosen_name(&tree).as_deref(), Some("Prototype"));
    assert_eq!(*told.borrow(), ["Inspect", "Share", "Prototype"]);
}

#[test]
fn a_value_bound_to_the_bar_is_left_where_the_application_put_it() {
    let (value, names, disabled) = (
        signal("Prototype"),
        signal(MODES.to_vec()),
        signal(vec!["Prototype"]),
    );
    let (_tree, told) = changing_bar(names, disabled, Some(value));
    assert_eq!(value.get(), "Prototype");
    names.set(vec!["Design", "Share"]);
    relayout_if_dirty();
    assert_eq!(value.get(), "Prototype");
    assert!(told.borrow().is_empty());
}

#[test]
fn a_bar_says_which_way_it_runs() {
    for (orientation, said) in [
        (Axis::Horizontal, None),
        (Axis::Vertical, Some(Axis::Vertical)),
    ] {
        crate::test_support::fresh_layout_runtime();
        let tree = telar::testing::scoped(|| {
            let bar = tabs(
                TabsProps::<&'static str>::props()
                    .label("Mode")
                    .orientation(orientation)
                    .children(crate::test_support::tabs_named(&["Design", "Prototype"]))
                    .build(),
            )
            .unwrap();
            telar::testing::lay_out_row(bar.layout_node(), 400.0, 200.0);
            ComponentList::new(bar)
        });
        let list = node(&tree, Role::TabList, "Mode").expect("the bar");
        assert_eq!(list.orientation, said);
    }
}

/// A tab with a command is called what the command is and says its keys; a press on it chooses it without running the command, whose work is choosing it.
#[test]
fn a_tab_with_a_command_shows_its_keys_and_is_chosen_by_a_press() {
    const LAYERS: Does = Does("Layers", "Alt+1");
    const ASSETS: Does = Does("Assets", "Alt+2");
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let done = Done::default();
    let value = signal("Layers");
    let children = Children::new(|| {
        [LAYERS, ASSETS]
            .into_iter()
            .map(|command| tab(TabProps::props().value(command.0).command(command).build()))
            .collect()
    });
    let bar = tabs(
        TabsProps::props()
            .label("Panels")
            .value(value)
            .children(children)
            .build(),
    )
    .unwrap();
    let bar = doing("page", &[LAYERS, ASSETS], &done, vec![bar]);
    telar::testing::lay_out_row(bar.layout_node(), 400.0, 200.0);
    let mut tree = ComponentList::new(bar);
    let assets = node(&tree, Role::Tab, "Assets").expect("the tab is called what its command is");
    assert_eq!(assets.keyboard_shortcut.as_deref(), Some("Alt+2"));
    let (x, y) = telar::testing::center(assets.rect);
    for event in [press(x, y), release(x, y)] {
        route(&mut tree, &event);
    }
    assert_eq!((value.get(), done.take().len()), ("Assets", 0));
}

use std::cell::Cell;
use std::rc::Rc;

use telar::{
    AccessNode, BorderRadius, Children, ComponentList, ControlSize, Role, RwSignal, inspect,
    relayout_if_dirty, signal,
};

use crate::test_support::{TokensTheme, drawn, painted_at, tabs_named, text_body};
use crate::{TabProps, TabsAppearance, TabsProps, TabsTokens, tab, tabs};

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

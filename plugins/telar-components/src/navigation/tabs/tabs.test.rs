use telar::{BorderRadius, ComponentList, ControlSize, Role, signal};

use crate::test_support::{TokensTheme, drawn, painted_at, tabs_named};
use crate::{TabsProps, TabsTokens, TabsVariant, tabs};

fn mounted(variant: TabsVariant) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let bar = tabs(
        TabsProps::props()
            .value(signal("Design"))
            .label("Mode")
            .variant(variant)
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
        || mounted(TabsVariant::Segmented),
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
    let tree = mounted(TabsVariant::Line);
    let border = chosen_tab(&tree).border.expect("the chosen tab is marked");
    assert_eq!(border.widths, [0.0, 0.0, 3.0, 0.0]);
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

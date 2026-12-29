use std::sync::Arc;
use telar::HeadingLevel;

use telar::testing::{Scoped, scoped};
use telar::{
    AvailableSpace, ComponentList, DrawCommand, LayoutItem, Role, TextStyle, compute_layout,
};

use crate::{HeadingProps, heading};

fn drawn(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Scoped<ComponentList> {
    scoped(|| {
        let item = build();
        compute_layout(
            item.layout_node(),
            AvailableSpace::MaxContent,
            AvailableSpace::MaxContent,
        )
        .unwrap();
        ComponentList::new(item)
    })
}

fn title_style(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Arc<TextStyle> {
    drawn(build)
        .commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { style, .. } => Some(style.clone()),
            _ => None,
        })
        .expect("the heading draws its text")
}

fn exposed_roles(tree: &ComponentList) -> Vec<Role> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .map(|node| node.role)
        .collect()
}

fn titled(level: HeadingLevel) -> Box<dyn LayoutItem> {
    heading(HeadingProps::props().text("Account").level(level).build()).unwrap()
}

fn body() -> TextStyle {
    telar::Inherited::initial().text
}

#[test]
fn a_heading_takes_the_ink_around_it_in_the_strong_weight() {
    crate::test_support::fresh_layout_runtime();
    let style = title_style(|| titled(HeadingLevel::Two));
    assert_eq!(
        style.font_weight,
        telar::use_theme_tokens().font_weight_strong()
    );
    assert_eq!(style.color, body().color);
}

#[test]
fn a_heading_is_sized_by_its_level_against_the_text_around_it() {
    let scales: Vec<f32> = HeadingLevel::ALL
        .into_iter()
        .map(|level| {
            crate::test_support::fresh_layout_runtime();
            title_style(|| titled(level)).font_size / body().font_size
        })
        .collect();
    assert_eq!(scales, [2.0, 1.5, 1.25, 1.0, 0.875, 0.75]);
}

/// A reader hears a heading at the level it is given.
#[test]
fn a_heading_is_read_at_its_level() {
    for level in HeadingLevel::ALL {
        crate::test_support::fresh_layout_runtime();
        let roles = exposed_roles(&drawn(|| titled(level)));
        assert!(
            roles.contains(&Role::Heading(level)),
            "read as {level:?}: {roles:?}"
        );
    }
}

#[test]
fn a_stretch_of_a_title_is_drawn_and_followed_apart_from_the_rest() {
    use telar::{Declared, Location, Span};
    crate::test_support::fresh_layout_runtime();
    let spans = vec![
        Span::new(0..4, Declared::default().with_font_weight(400)),
        Span::new(9..14, Declared::default())
            .linking_to(telar::Destination::Route(Location::root().segment("guide"))),
    ];
    let title = drawn(move || {
        let title = HeadingProps::props().text("Read the guide").spans(spans);
        heading(title.level(HeadingLevel::Two).build()).unwrap()
    });

    let read: Vec<(Role, String)> = telar::inspect::snapshot(&title.commands())
        .into_iter()
        .map(|node| (node.role, node.name))
        .collect();
    assert_eq!(
        read[0],
        (
            Role::Heading(HeadingLevel::Two),
            "Read the guide".to_string()
        )
    );
    assert!(
        read.iter()
            .any(|(role, name)| role.link().is_some() && name == "guide"),
        "{read:?}"
    );
}

/// What the call authors replaces what the heading chose, and what it does not name stays the heading's: a lighter `h1` keeps its size, and a size in `em` is of the text around it.
#[test]
fn what_the_call_authors_wins_over_the_heading_s_own_style() {
    use telar::{AuthoredText, Declared, TextLength};
    crate::test_support::fresh_layout_runtime();
    let style = title_style(|| {
        Box::new(
            titled(HeadingLevel::One).authored_text(|| Declared::default().with_font_weight(400)),
        )
    });
    assert_eq!(
        (style.font_weight, style.font_size),
        (400, body().font_size * 2.0)
    );
    crate::test_support::fresh_layout_runtime();
    let smaller = title_style(|| {
        Box::new(
            titled(HeadingLevel::One)
                .authored_text(|| Declared::default().with_font_size(TextLength::Em(1.25))),
        )
    });
    assert_eq!(smaller.font_size, body().font_size * 1.25);
}

/// Every level returns the text itself, so what a call authors lands on it.
#[test]
fn what_the_call_authors_lands_on_every_level() {
    use telar::{AuthoredText, Declared};
    for level in HeadingLevel::ALL {
        crate::test_support::fresh_layout_runtime();
        let lighter = title_style(|| {
            Box::new(titled(level).authored_text(|| Declared::default().with_font_weight(300)))
        });
        assert_eq!(lighter.font_weight, 300, "{level:?}");
    }
}

#[test]
fn a_heading_is_as_large_as_the_theme_says_of_its_level() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(crate::test_support::TokensTheme {
        role: 0.0,
        tokens: Some(crate::HeadingTokens {
            two: Some(1.2),
            ..crate::HeadingTokens::default()
        }),
    });
    let size = |level| title_style(|| titled(level)).font_size / body().font_size;
    assert_eq!(size(HeadingLevel::Two), 1.2);
    assert_eq!(size(HeadingLevel::One), 2.0);
}

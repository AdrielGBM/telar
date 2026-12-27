use telar::testing::{Scoped, lay_out, scoped};
use telar::{Children, ComponentList, DrawCommand, HeadingLevel, Role, Variant};

use crate::{ButtonProps, CardProps, CardTitle, CardTokens, button, card};

#[derive(Clone, Default)]
struct Carded {
    cards: Option<CardTokens>,
}

impl telar::ThemeTokens for Carded {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(cards) = &self.cards {
            extensions.insert(cards.clone());
        }
    }
}

fn mounted() -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    let content = Children::one(|| button(ButtonProps::props().label("Upgrade").build()));
    let item = card(CardProps::props().children(content).build()).unwrap();
    lay_out(item.layout_node(), 300.0, 200.0);
    ComponentList::new(item)
}

/// A reader hears what the card holds as it would without it: the card adds no node of its own.
#[test]
fn what_a_card_holds_is_read_as_it_is() {
    let tree = mounted();
    let nodes = telar::inspect::snapshot(&tree.commands());
    let roles: Vec<Role> = nodes.iter().map(|node| node.role.clone()).collect();
    assert_eq!(roles, vec![Role::Button], "{nodes:?}");
}

#[test]
fn a_titled_card_is_a_section_named_by_its_title() {
    crate::test_support::fresh_layout_runtime();
    let content = Children::one(|| button(ButtonProps::props().label("Upgrade").build()));
    let item = card(CardProps::props().title("Plan").children(content).build()).unwrap();
    lay_out(item.layout_node(), 300.0, 200.0);
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());
    let read: Vec<(Role, &str, Option<usize>)> = nodes
        .iter()
        .map(|node| (node.role.clone(), node.name.as_str(), node.parent))
        .collect();
    assert_eq!(
        read,
        vec![
            (Role::Section, "Plan", None),
            (Role::Heading(telar::HeadingLevel::Three), "Plan", Some(0)),
            (Role::Button, "Upgrade", Some(0)),
        ],
        "{nodes:?}"
    );
}

/// A plain title is drawn and read as words, the card no section and its title no heading, for what holds the card to say what it is.
#[test]
fn a_card_with_a_plain_title_is_no_section_and_its_title_no_heading() {
    crate::test_support::fresh_layout_runtime();
    let content = Children::one(|| button(ButtonProps::props().label("Upgrade").build()));
    let item = card(
        CardProps::props()
            .title("Plan")
            .title_kind(CardTitle::Plain)
            .children(content)
            .build(),
    )
    .unwrap();
    lay_out(item.layout_node(), 300.0, 200.0);
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());
    let read: Vec<(Role, &str)> = nodes
        .iter()
        .map(|node| (node.role.clone(), node.name.as_str()))
        .collect();
    assert_eq!(
        read,
        vec![(Role::Label, "Plan"), (Role::Button, "Upgrade")],
        "{nodes:?}"
    );
}

#[test]
fn a_card_s_title_takes_the_heading_level_it_is_given() {
    crate::test_support::fresh_layout_runtime();
    let item = card(
        CardProps::props()
            .title("Plan")
            .heading_level(telar::HeadingLevel::Two)
            .build(),
    )
    .unwrap();
    lay_out(item.layout_node(), 300.0, 200.0);
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());
    let headings: Vec<(Role, &str)> = nodes
        .iter()
        .filter(|node| matches!(node.role, Role::Heading(_)))
        .map(|node| (node.role.clone(), node.name.as_str()))
        .collect();
    assert_eq!(
        headings,
        vec![(Role::Heading(telar::HeadingLevel::Two), "Plan")],
        "{nodes:?}"
    );
}

#[test]
fn the_card_tokens_frame_and_round_the_card() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Carded {
        cards: Some(CardTokens {
            radius: Some(3.0),
            pad: None,
            border_width: Some(4.0),
        }),
    });
    let tree = mounted();
    let framed = tree.commands().iter().any(|command| {
        matches!(command, DrawCommand::Rect { style, .. }
            if style.border.is_some_and(|border| border.widths[0] == 4.0)
                && style.radius == telar::BorderRadius::all(3.0))
    });
    assert!(framed);
}

#[test]
fn a_call_can_make_a_titled_card_an_article() {
    use telar::Accessible;
    crate::test_support::fresh_layout_runtime();
    let item = card(CardProps::props().title("Release notes").build())
        .unwrap()
        .a11y_role(Role::Article);
    lay_out(item.layout_node(), 300.0, 200.0);
    let tree = ComponentList::new(item);
    let nodes = telar::inspect::snapshot(&tree.commands());
    assert_eq!(nodes[0].role, Role::Article, "{nodes:?}");
    assert_eq!(nodes[0].name, "Release notes", "{nodes:?}");
}

fn read_controls(item: Box<dyn telar::LayoutItem>) -> Vec<(Role, String)> {
    lay_out(item.layout_node(), 320.0, 240.0);
    let tree = ComponentList::new(item);
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| {
            matches!(
                node.role,
                Role::Button | Role::Link(_) | Role::Section | Role::Heading(_)
            )
        })
        .map(|node| (node.role, node.name))
        .collect()
}

/// A card pressed as a whole is one control named by its title, with no section or heading round it, and the button in its action stays a control of its own after it.
#[test]
fn a_card_pressed_as_a_whole_is_one_control_named_by_its_title() {
    crate::test_support::fresh_layout_runtime();
    let pin = Children::one(|| button(ButtonProps::props().label("Pin").build()));
    let item = card(
        CardProps::props()
            .title("Brand colors")
            .description("Used by 4 files in this team.")
            .on_press(|_| {})
            .action(pin)
            .build(),
    )
    .unwrap();
    assert_eq!(
        read_controls(item),
        vec![
            (Role::Button, String::from("Brand colors")),
            (Role::Button, String::from("Pin")),
        ]
    );
}

#[test]
fn a_card_that_goes_somewhere_is_a_link_named_by_its_title() {
    crate::test_support::fresh_layout_runtime();
    let item = card(
        CardProps::props()
            .title("Summer fair poster")
            .to(telar::Location::root().segment("poster"))
            .build(),
    )
    .unwrap();
    let read = read_controls(item);
    assert!(
        matches!(read.as_slice(), [(Role::Link(_), name)] if name == "Summer fair poster"),
        "{read:?}"
    );
}

#[test]
fn a_card_that_leaves_the_application_is_named_an_external_link() {
    crate::test_support::fresh_layout_runtime();
    let item = card(
        CardProps::props()
            .title("Color guidelines")
            .to(telar::external("https://example.com/colors"))
            .build(),
    )
    .unwrap();
    let read = read_controls(item);
    assert!(
        matches!(read.as_slice(), [(Role::Link(_), name)] if name == "Color guidelines (external link)"),
        "{read:?}"
    );
}

/// A control a reader could not name is refused as the card is built, rather than drawn unnamed.
#[test]
fn a_card_pressed_as_a_whole_cannot_be_built_without_a_title() {
    crate::test_support::fresh_layout_runtime();
    let refused = card(CardProps::props().on_press(|_| {}).build());
    assert!(refused.is_err());
}

#[test]
fn the_hover_wash_is_laid_over_a_card_s_fill_and_stands_alone_where_it_has_none() {
    use crate::layout::card::card_press::washed;
    use telar::{Color, Paint, RectStyle, ShapeStyle};
    crate::test_support::fresh_layout_runtime();
    let wash = crate::shared::hover_wash();
    let quiet = Color::rgb(0.9, 0.9, 0.9);
    let filled = washed(RectStyle::default().with_fill(quiet), true);
    assert_eq!(filled.fill, Some(Paint::Solid(wash.over(quiet))));
    let bare = washed(RectStyle::default(), true);
    assert_eq!(bare.fill, Some(Paint::Solid(wash)));
    let resting = washed(RectStyle::default().with_fill(quiet), false);
    assert_eq!(resting.fill, Some(Paint::Solid(quiet)));
}

fn read_title(props: CardProps) -> telar::AccessNode {
    crate::test_support::fresh_layout_runtime();
    let item = card(props).unwrap();
    lay_out(item.layout_node(), 320.0, 240.0);
    let tree = ComponentList::new(item);
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button)
        .expect("the card is a button")
}

#[test]
fn a_disabled_card_pressed_as_a_whole_is_heard_disabled() {
    let title = read_title(
        CardProps::props()
            .title("Archived project")
            .disabled(true)
            .on_press(|_| {})
            .build(),
    );
    assert!(!title.enabled, "{title:?}");
    assert!(!title.busy, "{title:?}");
}

#[test]
fn a_loading_card_pressed_as_a_whole_is_heard_busy_and_stays_available() {
    let title = read_title(
        CardProps::props()
            .title("Brand colors")
            .icon("lucide:layers")
            .loading(true)
            .on_press(|_| {})
            .build(),
    );
    assert!(title.busy, "{title:?}");
    assert!(title.enabled, "{title:?}");
}

#[derive(Clone)]
struct Tiled(crate::TileTokens);

impl telar::ThemeTokens for Tiled {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        extensions.insert(self.0.clone());
    }
}

fn tile_sides(
    build: impl FnOnce() -> Result<Box<dyn telar::LayoutItem>, telar::LayoutError>,
) -> Vec<f32> {
    crate::test_support::fresh_layout_runtime();
    let tree = telar::testing::scoped(|| {
        let item = build().unwrap();
        lay_out(item.layout_node(), 400.0, 400.0);
        ComponentList::new(item)
    });
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, style }
                if style.fill.is_some() && rect.width == rect.height =>
            {
                Some(rect.width)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_theme_s_tile_sets_the_icon_of_a_card_a_control_card_and_an_empty_state_alike() {
    telar::set_theme(Tiled(crate::TileTokens { side: Some(44.0) }));
    let carded = tile_sides(|| {
        card(
            CardProps::props()
                .title("Brand assets")
                .icon("lucide:folder")
                .build(),
        )
    });
    assert!(carded.contains(&44.0), "{carded:?}");
    let empty = tile_sides(|| {
        crate::empty_state(
            crate::EmptyStateProps::props()
                .title("No layers yet")
                .icon("lucide:layers")
                .build(),
        )
    });
    assert!(empty.contains(&44.0), "{empty:?}");
    let chosen = telar::signal(false);
    let content = Children::one(move || {
        crate::checkbox(
            crate::CheckboxProps::props()
                .label("Keep the background")
                .selected(chosen)
                .build(),
        )
    });
    let control = tile_sides(|| {
        crate::control_card(
            crate::ControlCardProps::props()
                .icon("lucide:layers")
                .children(content)
                .build(),
        )
    });
    assert!(control.contains(&44.0), "{control:?}");
    telar::set_theme(Tiled(crate::TileTokens::default()));
}

/// A titled card holding two buttons, laid out 300 px wide.
fn two_rows(amend: impl FnOnce(CardProps) -> CardProps) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    let rows = Children::new(|| {
        ["Undo", "Redo"]
            .into_iter()
            .map(|label| button(ButtonProps::props().label(label).build()))
            .collect()
    });
    let props = amend(CardProps::props().title("Edits").children(rows).build());
    scoped(|| {
        let item = card(props).unwrap();
        lay_out(item.layout_node(), 300.0, 300.0);
        ComponentList::new(item)
    })
}

fn heard(tree: &ComponentList, name: &str, role: Role) -> telar::Rect {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.name == name && node.role == role)
        .unwrap_or_else(|| panic!("nothing named {name:?}"))
        .rect
}

#[test]
fn a_card_stands_what_it_holds_as_far_in_and_apart_as_it_says() {
    for variant in [Variant::Outline, Variant::Ghost] {
        let tree = two_rows(|props| CardProps {
            pad: Some(30.0),
            gap: Some(20.0),
            variant,
            ..props
        });
        let title = heard(&tree, "Edits", Role::Heading(HeadingLevel::Three));
        let (undo, redo) = (
            heard(&tree, "Undo", Role::Button),
            heard(&tree, "Redo", Role::Button),
        );
        assert_eq!((title.x, title.y), (30.0, 30.0), "{variant:?}");
        assert_eq!(undo.y - title.y - title.height, 20.0, "{variant:?}");
        assert_eq!(redo.y - undo.y - undo.height, 20.0, "{variant:?}");
    }
}

#[test]
fn a_title_scale_draws_the_title_larger_and_leaves_its_heading_level() {
    let level = Role::Heading(HeadingLevel::Three);
    let plain = two_rows(|props| props);
    let by_level = heard(&plain, "Edits", level.clone());
    drop(plain);
    let scaled = two_rows(|props| CardProps {
        title_scale: Some(2.5),
        ..props
    });
    let larger = heard(&scaled, "Edits", level);
    let drawn_twice_as_tall = larger.height / by_level.height;
    assert!(
        (drawn_twice_as_tall - 2.0).abs() < 0.1,
        "{drawn_twice_as_tall}"
    );
}

use telar::focus::Role;
use telar::{
    AccessNode, BorderRadius, Children, ComponentList, DrawCommand, LayoutItem, Paint,
    relayout_if_dirty,
};

use crate::{
    BubbleAlign, BubbleGroupProps, BubbleProps, BubbleTokens, ButtonProps, bubble, bubble_group,
    button,
};

#[derive(Clone, Default)]
struct Rounded(Option<BubbleTokens>);

impl telar::ThemeTokens for Rounded {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(bubbles) = &self.0 {
            extensions.insert(bubbles.clone());
        }
    }
}

struct Mounted {
    tree: telar::testing::Scoped<ComponentList>,
}

impl Mounted {
    fn new(build: impl FnOnce() -> Result<Box<dyn LayoutItem>, telar::LayoutError>) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::focus::clear();
        let tree = telar::testing::scoped(|| {
            let item = build().unwrap();
            telar::testing::lay_out(item.layout_node(), 480.0, 400.0);
            ComponentList::new(item)
        });
        let mounted = Self { tree };
        mounted.settle();
        mounted
    }

    fn settle(&self) {
        for _ in 0..3 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn nodes(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    /// What a reader is told, in reading order: each node's role and name.
    fn read(&self) -> Vec<(Role, String)> {
        self.nodes()
            .into_iter()
            .map(|node| (node.role, node.name))
            .collect()
    }

    /// The corners of each box drawn with a fill, in the order they are drawn: each bubble's surface.
    fn filled_corners(&self) -> Vec<BorderRadius> {
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Rect { style, .. }
                    if style
                        .fill
                        .as_ref()
                        .is_some_and(|fill| !matches!(fill, Paint::Solid(c) if c.a == 0.0)) =>
                {
                    Some(style.radius)
                }
                _ => None,
            })
            .collect()
    }
}

fn words(said: &'static str) -> Children {
    crate::test_support::text_body(said)
}

fn said(said: &'static str) -> BubbleProps {
    BubbleProps::props().children(words(said)).build()
}

#[test]
fn a_bubble_is_read_as_the_words_it_holds() {
    let bubble = Mounted::new(|| bubble(said("See you at five")));
    assert_eq!(
        bubble.read(),
        vec![(Role::Label, "See you at five".to_string())],
        "{:?}",
        bubble.nodes()
    );
}

#[test]
fn a_bubble_pressed_as_a_whole_is_one_button_named_by_its_words() {
    let bubble = Mounted::new(|| {
        bubble(
            BubbleProps::props()
                .children(words("Try again"))
                .on_press(|_| {})
                .build(),
        )
    });
    assert_eq!(
        bubble.read(),
        vec![(Role::Button, "Try again".to_string())],
        "{:?}",
        bubble.nodes()
    );
}

#[test]
fn a_bubble_that_goes_somewhere_is_a_link_named_by_its_words() {
    let bubble = Mounted::new(|| {
        bubble(
            BubbleProps::props()
                .children(words("Open the thread"))
                .to(crate::test_support::docs())
                .build(),
        )
    });
    let read = bubble.read();
    assert!(
        matches!(read.as_slice(), [(Role::Link(_), name)] if name == "Open the thread"),
        "{read:?}"
    );
}

#[test]
fn a_bubble_that_leaves_the_application_is_named_an_external_link() {
    let bubble = Mounted::new(|| {
        bubble(
            BubbleProps::props()
                .children(words("Color guidelines"))
                .to(telar::external("https://example.com/colors"))
                .build(),
        )
    });
    let read = bubble.read();
    assert!(
        matches!(read.as_slice(), [(Role::Link(_), name)] if name == "Color guidelines (external link)"),
        "{read:?}"
    );
}

fn glyphs() -> Children {
    words("👍 🔥 10")
}

#[test]
fn reactions_with_a_label_are_heard_once_as_one_picture() {
    let bubble = Mounted::new(|| {
        bubble(
            BubbleProps::props()
                .children(words("Shipped it"))
                .reactions(glyphs())
                .reactions_label("thumbs up, fire")
                .reactions_more(8usize)
                .build(),
        )
    });
    assert_eq!(
        bubble.read(),
        vec![
            (Role::Label, "Shipped it".to_string()),
            (
                Role::Drawing,
                "Reactions: thumbs up, fire and 8 more".to_string()
            ),
        ],
        "{:?}",
        bubble.nodes()
    );
}

#[test]
fn reactions_are_said_in_the_reader_s_locale() {
    let bubble = Mounted::new(|| {
        telar::set_locale(telar::locale_tag!("es"));
        bubble(
            BubbleProps::props()
                .children(words("Listo"))
                .reactions(glyphs())
                .reactions_label("pulgar arriba, fuego")
                .reactions_more(8usize)
                .build(),
        )
    });
    let pictures: Vec<String> = bubble
        .read()
        .into_iter()
        .filter(|(role, _)| *role == Role::Drawing)
        .map(|(_, name)| name)
        .collect();
    assert_eq!(pictures, vec!["Reacciones: pulgar arriba, fuego y 8 más"]);
}

#[test]
fn reactions_with_no_more_name_only_what_they_show() {
    let bubble = Mounted::new(|| {
        bubble(
            BubbleProps::props()
                .children(words("Shipped it"))
                .reactions(glyphs())
                .reactions_label("thumbs up")
                .build(),
        )
    });
    assert!(
        bubble
            .read()
            .contains(&(Role::Drawing, "Reactions: thumbs up".to_string())),
        "{:?}",
        bubble.nodes()
    );
}

#[test]
fn reactions_that_are_buttons_are_each_heard_by_their_own_name() {
    let bubble = Mounted::new(|| {
        let reactions = Children::new(|| {
            Ok(vec![
                button(ButtonProps::props().label("Thumbs up, 3").build())?,
                button(ButtonProps::props().label("Fire, 1").build())?,
            ])
        });
        bubble(
            BubbleProps::props()
                .children(words("Shipped it"))
                .reactions(reactions)
                .build(),
        )
    });
    assert_eq!(
        bubble.read(),
        vec![
            (Role::Label, "Shipped it".to_string()),
            (Role::Button, "Thumbs up, 3".to_string()),
            (Role::Button, "Fire, 1".to_string()),
        ],
        "{:?}",
        bubble.nodes()
    );
}

const FULL: f32 = 10.0;
const JOINED: f32 = 2.0;

fn three_in_a_group(align: BubbleAlign) -> Result<Box<dyn LayoutItem>, telar::LayoutError> {
    let bubbles = Children::new(move || {
        [
            "Are you coming?",
            "The fair opens at five",
            "Bring the poster",
        ]
        .into_iter()
        .map(|line| {
            bubble(
                BubbleProps::props()
                    .children(words(line))
                    .align(align)
                    .build(),
            )
        })
        .collect()
    });
    bubble_group(BubbleGroupProps::props().children(bubbles).build())
}

fn rounded() {
    telar::set_theme(Rounded(Some(BubbleTokens {
        radius: Some(FULL),
        joined_radius: Some(JOINED),
        ..BubbleTokens::default()
    })));
}

fn with_corners(direction: telar::Direction, align: BubbleAlign) -> Vec<BorderRadius> {
    rounded();
    telar::set_direction(direction);
    Mounted::new(move || three_in_a_group(align)).filled_corners()
}

fn corners(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> BorderRadius {
    BorderRadius {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
}

/// Bubbles of one sender round less the corners on their own side where they meet another, and keep the rest.
#[test]
fn a_group_rounds_less_the_touching_corners_on_the_sender_s_side() {
    assert_eq!(
        with_corners(telar::Direction::Ltr, BubbleAlign::Start),
        vec![
            corners(FULL, FULL, FULL, JOINED),
            corners(JOINED, FULL, FULL, JOINED),
            corners(JOINED, FULL, FULL, FULL),
        ]
    );
    assert_eq!(
        with_corners(telar::Direction::Ltr, BubbleAlign::End),
        vec![
            corners(FULL, FULL, JOINED, FULL),
            corners(FULL, JOINED, JOINED, FULL),
            corners(FULL, JOINED, FULL, FULL),
        ]
    );
}

#[test]
fn right_to_left_the_sender_s_side_is_mirrored() {
    assert_eq!(
        with_corners(telar::Direction::Rtl, BubbleAlign::Start),
        vec![
            corners(FULL, FULL, JOINED, FULL),
            corners(FULL, JOINED, JOINED, FULL),
            corners(FULL, JOINED, FULL, FULL),
        ]
    );
}

#[test]
fn a_bubble_alone_keeps_every_corner() {
    rounded();
    let bubble = Mounted::new(|| bubble(said("Alone")));
    assert_eq!(bubble.filled_corners(), vec![BorderRadius::all(FULL)]);
}

#[test]
fn a_group_adds_nothing_a_reader_hears() {
    let group = Mounted::new(|| three_in_a_group(BubbleAlign::Start));
    assert_eq!(
        group.read(),
        vec![
            (Role::Label, "Are you coming?".to_string()),
            (Role::Label, "The fair opens at five".to_string()),
            (Role::Label, "Bring the poster".to_string()),
        ]
    );
}

use telar::testing::Scoped;
use telar::{
    AlignItems, ComponentList, Container, Direction, DrawCommand, LayoutStyle, PathVerb, Role,
    signal,
};

use super::*;
use crate::{CheckboxProps, checkbox};
#[cfg(feature = "icons")]
use crate::{SpinnerProps, TagProps, spinner, tag};

#[derive(Clone)]
struct Marked(MarkTokens);

impl telar::ThemeTokens for Marked {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        extensions.insert(self.0.clone());
    }
}

fn mapping(icons: impl IntoIterator<Item = (Mark, IconName)>) -> Marked {
    Marked(icons.into_iter().collect())
}

fn check_as_an_icon() -> Marked {
    mapping([(Mark::Check, telar::icon!("lucide:check"))])
}

/// What `build` makes, laid out alone in a row of a 200 × 100 window.
fn shown(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Scoped<ComponentList> {
    telar::testing::scoped(|| {
        let row = Container::new(
            LayoutStyle::row().align_items(AlignItems::CENTER),
            vec![build()],
        )
        .unwrap();
        telar::testing::lay_out(row.layout_node(), 200.0, 100.0);
        ComponentList::new(row)
    })
}

fn shown_under(
    theme: Marked,
    build: impl FnOnce() -> Box<dyn LayoutItem>,
) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(theme);
    shown(build)
}

fn checked_box() -> Box<dyn LayoutItem> {
    checkbox(
        CheckboxProps::props()
            .label("Snap to grid")
            .selected(signal(true))
            .build(),
    )
    .unwrap()
}

fn lone(shape: Mark) -> Box<dyn LayoutItem> {
    drawn_mark(
        ControlSize::Regular,
        MarkBeside::Control,
        move || shape,
        |text| text.color,
    )
    .unwrap()
}

/// Every point the paths `tree` draws run through or bend toward, where it lands on the surface.
fn outline(tree: &ComponentList) -> Vec<Point> {
    let mut points = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        let DrawCommand::Path { data, .. } = command else {
            return;
        };
        for verb in data.verbs() {
            match *verb {
                PathVerb::MoveTo(to) | PathVerb::LineTo(to) => points.push(matrix.apply(to)),
                PathVerb::QuadTo { ctrl, to } => {
                    points.extend([ctrl, to].map(|point| matrix.apply(point)))
                }
                PathVerb::CubicTo { ctrl1, ctrl2, to } => {
                    points.extend([ctrl1, ctrl2, to].map(|point| matrix.apply(point)))
                }
                PathVerb::Close => {}
            }
        }
    });
    points
}

/// `points` scaled into a unit box from their top left corner: the shape they draw, whatever size and place it is drawn at.
fn shape(points: &[Point]) -> Vec<Point> {
    let min_x = points.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let min_y = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let max_x = points.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
    let max_y = points.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
    let extent = (max_x - min_x).max(max_y - min_y);
    points
        .iter()
        .map(|p| Point::new((p.x - min_x) / extent, (p.y - min_y) / extent))
        .collect()
}

fn mirrored(points: &[Point]) -> Vec<Point> {
    points.iter().map(|p| Point::new(-p.x, p.y)).collect()
}

fn same_shape(drawn: &[Point], expected: &[Point]) -> bool {
    let (drawn, expected) = (shape(drawn), shape(expected));
    !drawn.is_empty()
        && drawn.len() == expected.len()
        && drawn
            .iter()
            .zip(&expected)
            .all(|(a, b)| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01)
}

fn heard(tree: &ComponentList) -> Vec<(Role, String)> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .map(|node| (node.role, node.name))
        .collect()
}

#[test]
fn a_mark_the_theme_leaves_out_stays_drawn() {
    let indeterminate = || {
        checkbox(
            CheckboxProps::props()
                .label("Export all layers")
                .indeterminate(true)
                .build(),
        )
        .unwrap()
    };
    let drawn = outline(&shown_under(mapping([]), indeterminate));
    let beside_a_mapped_check = outline(&shown_under(check_as_an_icon(), indeterminate));
    assert!(same_shape(&beside_a_mapped_check, &drawn));
}

#[cfg(feature = "icons")]
fn icon_alone(name: IconName) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    shown(|| {
        telar_icons::icon(
            telar_icons::IconProps::props()
                .name(name)
                .icon_size(24.0)
                .build(),
        )
        .unwrap()
    })
}

#[cfg(feature = "icons")]
#[test]
fn a_mapped_mark_draws_its_icon_in_place_of_the_strokes() {
    let drawn = outline(&shown_under(mapping([]), checked_box));
    let mapped = outline(&shown_under(check_as_an_icon(), checked_box));
    let icon = outline(&icon_alone(telar::icon!("lucide:check")));
    assert!(same_shape(&mapped, &icon), "the check is the icon's");
    assert!(!same_shape(&mapped, &drawn), "and no longer the drawn one");
}

#[cfg(feature = "icons")]
#[test]
fn every_component_showing_a_mapped_mark_draws_the_icon() {
    let icon = outline(&icon_alone(telar::icon!("lucide:check")));
    let filter = outline(&shown_under(check_as_an_icon(), || {
        tag(TagProps::props()
            .label("Frames")
            .selected(signal(true))
            .build())
        .unwrap()
    }));
    let box_ = outline(&shown_under(check_as_an_icon(), checked_box));
    assert!(same_shape(&filter, &icon), "a selected filter");
    assert!(same_shape(&box_, &icon), "a checked box");
}

#[cfg(not(feature = "icons"))]
#[test]
fn without_the_icons_feature_a_mapped_mark_stays_drawn() {
    let drawn = outline(&shown_under(mapping([]), checked_box));
    let mapped = outline(&shown_under(check_as_an_icon(), checked_box));
    assert!(same_shape(&mapped, &drawn));
}

#[cfg(feature = "icons")]
#[test]
fn a_mark_follows_the_theme_mapping_it_and_letting_it_go() {
    let icon = outline(&icon_alone(telar::icon!("lucide:check")));
    let tree = shown_under(mapping([]), checked_box);
    let drawn = outline(&tree);

    telar::set_theme(check_as_an_icon());
    assert!(same_shape(&outline(&tree), &icon), "redrawn as the icon");

    telar::set_theme(mapping([]));
    assert!(same_shape(&outline(&tree), &drawn), "and drawn again");
}

#[cfg(feature = "icons")]
#[test]
fn a_mapped_mark_is_inked_as_the_drawn_one_and_unseen_where_it_is() {
    let inks = |tree: &ComponentList| crate::test_support::icon_inks(&tree.commands());
    let drawn = inks(&shown_under(mapping([]), checked_box));
    let mapped = inks(&shown_under(check_as_an_icon(), checked_box));
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert!(!mapped.is_empty());
    assert!(mapped.iter().all(|ink| *ink == drawn[0]), "{mapped:?}");

    let unchecked = inks(&shown_under(check_as_an_icon(), || {
        checkbox(CheckboxProps::props().label("Snap to grid").build()).unwrap()
    }));
    assert!(!unchecked.is_empty());
    assert!(
        unchecked
            .iter()
            .all(|ink| ink.solid_color() == Color::TRANSPARENT),
        "an unchecked box shows no check: {unchecked:?}"
    );
}

fn forward_in(direction: Direction, theme: Marked) -> Vec<Point> {
    telar::set_direction(direction);
    let points = outline(&shown_under(theme, || lone(Mark::ChevronForward)));
    telar::set_direction(Direction::Ltr);
    points
}

fn forward_as_an_icon() -> Marked {
    mapping([(Mark::ChevronForward, telar::icon!("lucide:chevron-right"))])
}

#[test]
fn a_mark_along_the_line_is_mirrored_right_to_left_drawn_or_mapped() {
    for theme in [mapping([]), forward_as_an_icon()] {
        let ltr = forward_in(Direction::Ltr, theme.clone());
        let rtl = forward_in(Direction::Rtl, theme);
        assert!(same_shape(&rtl, &mirrored(&ltr)));
        assert!(!same_shape(&rtl, &ltr), "it turns round");
    }
}

#[cfg(feature = "icons")]
#[test]
fn a_mapped_chevron_is_its_icon_left_to_right() {
    let icon = outline(&icon_alone(telar::icon!("lucide:chevron-right")));
    assert!(same_shape(
        &forward_in(Direction::Ltr, forward_as_an_icon()),
        &icon
    ));
}

#[test]
fn a_mark_across_the_line_is_the_same_either_way() {
    let check = |direction: Direction| {
        telar::set_direction(direction);
        let points = outline(&shown_under(check_as_an_icon(), || lone(Mark::Check)));
        telar::set_direction(Direction::Ltr);
        points
    };
    assert!(same_shape(&check(Direction::Rtl), &check(Direction::Ltr)));
}

#[test]
fn a_mapped_mark_stays_unheard() {
    let drawn = heard(&shown_under(mapping([]), checked_box));
    let mapped = heard(&shown_under(check_as_an_icon(), checked_box));
    assert!(drawn.contains(&(Role::CheckBox, "Snap to grid".to_string())));
    assert_eq!(mapped, drawn);
}

#[cfg(feature = "icons")]
#[test]
fn a_spinner_turns_the_icon_its_arc_is_mapped_to() {
    let icon = outline(&icon_alone(telar::icon!("lucide:rotate-cw")));
    let tree = shown_under(
        mapping([(Mark::Arc, telar::icon!("lucide:rotate-cw"))]),
        || {
            spinner(
                SpinnerProps::props()
                    .label("Saving")
                    .label_hidden(true)
                    .build(),
            )
            .unwrap()
        },
    );
    telar::motion::tick();
    let before = outline(&tree);
    telar::testing::advance_clock(std::time::Duration::from_millis(225));
    telar::motion::tick();
    let after = outline(&tree);
    assert!(same_shape(&before, &icon), "the icon stands for the arc");
    assert!(!same_shape(&after, &before), "and turns");
}

#[test]
fn a_mark_a_theme_maps_twice_takes_the_last_icon() {
    let tokens = MarkTokens::from([
        (Mark::Close, telar::icon!("lucide:x")),
        (Mark::Close, telar::icon!("lucide:minus")),
    ]);
    let icon = tokens.icon(Mark::Close).map(IconName::id);
    assert_eq!(icon.as_deref(), Some("lucide:minus"));
    assert!(tokens.icon(Mark::Check).is_none());
}

/// Where the words after `shape` start, laid out in a row with them.
fn words_after(theme: Marked, shape: Mark) -> f32 {
    let tree = shown_under(theme, || {
        let mut row = vec![lone(shape)];
        row.extend(crate::test_support::text_body("Label").build().unwrap());
        Box::new(Container::new(LayoutStyle::row(), row).unwrap())
    });
    let mut at = None;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let DrawCommand::Text { .. } = command {
            at.get_or_insert(matrix.apply(Point::new(0.0, 0.0)).x);
        }
    });
    at.expect("the words are drawn")
}

#[test]
fn every_mark_stands_in_the_square_of_its_icon_size_drawn_or_mapped() {
    let side = icon_size(ControlSize::Regular);
    for shape in [
        Mark::ChevronDown,
        Mark::ChevronForward,
        Mark::Close,
        Mark::Info,
    ] {
        assert_eq!(words_after(mapping([]), shape), side, "{shape:?} drawn");
    }
    let mapped = mapping([(Mark::ChevronDown, telar::icon!("lucide:chevron-down"))]);
    assert_eq!(
        words_after(mapped, Mark::ChevronDown),
        side,
        "a chevron the theme maps to an icon moves nothing"
    );
}

/// The mark of each kind of file is the page of a file with what sets the kind apart drawn on it, so no two kinds look alike.
#[test]
fn each_kind_of_file_is_a_page_with_its_own_sign_on_it() {
    crate::test_support::fresh_layout_runtime();
    let page = outline(&shown(|| lone(Mark::File)));
    let kinds = [Mark::Audio, Mark::Video, Mark::Archive, Mark::Document];
    let drawn: Vec<Vec<Point>> = kinds
        .iter()
        .map(|kind| outline(&shown(|| lone(*kind))))
        .collect();
    for (kind, points) in kinds.iter().zip(&drawn) {
        assert!(
            points.len() > page.len() && points[..page.len()] == page[..],
            "{kind:?} is a page with more on it"
        );
    }
    for (at, points) in drawn.iter().enumerate() {
        for other in &drawn[at + 1..] {
            assert_ne!(points, other);
        }
    }
}

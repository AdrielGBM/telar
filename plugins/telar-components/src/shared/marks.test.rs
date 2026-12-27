use telar::testing::Scoped;
use telar::{AlignItems, ComponentList, Container, DrawCommand, PathVerb, Point, signal};

use super::*;
use crate::shared::{MarkProps, mark};
use crate::{CheckboxProps, SpinnerProps, TagProps, checkbox, spinner, tag};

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

/// A theme that draws a check as the catalog draws a dash, so one is told from the other.
fn check_as_an_icon() -> Marked {
    mapping([(Mark::Check, telar::icon!("lucide:minus"))])
}

/// What `build` makes, laid out alone in a row of a 200 × 100 window.
fn shown(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Scoped<ComponentList> {
    telar::testing::scoped(|| {
        let row =
            Container::new(LayoutStyle::row().align(AlignItems::CENTER), vec![build()]).unwrap();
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

fn mixed_box() -> Box<dyn LayoutItem> {
    checkbox(
        CheckboxProps::props()
            .label("Snap to grid")
            .indeterminate(true)
            .build(),
    )
    .unwrap()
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
fn a_mark_the_theme_leaves_out_stays_the_catalogs() {
    let own = outline(&shown_under(mapping([]), mixed_box));
    let beside_a_mapped_check = outline(&shown_under(check_as_an_icon(), mixed_box));
    assert_eq!(beside_a_mapped_check, own);
}

#[test]
fn a_mapped_mark_draws_its_icon_where_the_catalogs_own_would_stand() {
    let own = outline(&shown_under(mapping([]), checked_box));
    let mapped = outline(&shown_under(check_as_an_icon(), checked_box));
    let dash = outline(&shown_under(mapping([]), mixed_box));
    assert_eq!(mapped, dash, "the check is the dash's icon");
    assert_ne!(mapped, own, "and no longer the catalog's");
}

#[test]
fn every_component_showing_a_mapped_mark_draws_the_icon() {
    let filter = |theme: Marked| {
        outline(&shown_under(theme, || {
            tag(TagProps::props()
                .label("Frames")
                .selected(signal(true))
                .build())
            .unwrap()
        }))
    };
    let dash = outline(&shown(|| lone(Mark::Dash)));
    let mapped = filter(check_as_an_icon());
    assert!(same_shape(&mapped, &dash), "a selected filter: {mapped:?}");
    assert!(!same_shape(&filter(mapping([])), &dash));
}

#[test]
fn a_mark_follows_the_theme_mapping_it_and_letting_it_go() {
    let dash = outline(&shown_under(mapping([]), mixed_box));
    let tree = shown_under(mapping([]), checked_box);
    let own = outline(&tree);

    telar::set_theme(check_as_an_icon());
    assert_eq!(outline(&tree), dash, "redrawn as the icon");

    telar::set_theme(mapping([]));
    assert_eq!(outline(&tree), own, "and as the catalog's again");
}

#[test]
fn a_mapped_mark_is_inked_as_the_catalogs_and_unseen_where_it_is() {
    let inks = |tree: &ComponentList| crate::test_support::icon_inks(&tree.commands());
    let own = inks(&shown_under(mapping([]), checked_box));
    let mapped = inks(&shown_under(check_as_an_icon(), checked_box));
    assert!(!own.is_empty());
    assert_eq!(mapped, own);

    let unchecked = inks(&shown_under(check_as_an_icon(), || {
        checkbox(CheckboxProps::props().label("Snap to grid").build()).unwrap()
    }));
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
    mapping([(Mark::ChevronForward, telar::icon!("lucide:play"))])
}

#[test]
fn a_mark_along_the_line_is_mirrored_right_to_left_mapped_or_not() {
    for theme in [mapping([]), forward_as_an_icon()] {
        let ltr = forward_in(Direction::Ltr, theme.clone());
        let rtl = forward_in(Direction::Rtl, theme);
        assert!(same_shape(&rtl, &mirrored(&ltr)));
        assert!(!same_shape(&rtl, &ltr), "it turns round");
    }
}

#[test]
fn a_mapped_chevron_is_its_icon_left_to_right() {
    let play = outline(&shown_under(mapping([]), || lone(Mark::Play)));
    assert_eq!(forward_in(Direction::Ltr, forward_as_an_icon()), play);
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

#[test]
fn a_spinner_turns_the_icon_its_arc_is_mapped_to() {
    let icon = outline(&shown_under(mapping([]), || {
        let icon = telar_icons::IconProps::props().name(telar::icon!("lucide:rotate-cw"));
        telar_icons::icon(icon.build()).unwrap()
    }));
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
fn every_mark_stands_in_the_square_of_its_icon_size_mapped_or_not() {
    let side = icon_size(ControlSize::Regular);
    for shape in [
        Mark::ChevronDown,
        Mark::ChevronForward,
        Mark::Close,
        Mark::Info,
    ] {
        assert_eq!(words_after(mapping([]), shape), side, "{shape:?}");
    }
    let mapped = mapping([(Mark::ChevronDown, telar::icon!("lucide:star"))]);
    assert_eq!(
        words_after(mapped, Mark::ChevronDown),
        side,
        "a chevron the theme maps to an icon moves nothing"
    );
}

const MARKS: [Mark; 35] = [
    Mark::ChevronDown,
    Mark::ChevronUp,
    Mark::ChevronForward,
    Mark::ChevronBack,
    Mark::Close,
    Mark::Check,
    Mark::Dash,
    Mark::Plus,
    Mark::Ellipsis,
    Mark::Minimize,
    Mark::Maximize,
    Mark::Restore,
    Mark::Ring,
    Mark::Arc,
    Mark::Search,
    Mark::Calendar,
    Mark::Clock,
    Mark::External,
    Mark::PanelStart,
    Mark::PanelEnd,
    Mark::Eye,
    Mark::EyeStruck,
    Mark::Play,
    Mark::Pause,
    Mark::Retry,
    Mark::File,
    Mark::Image,
    Mark::Audio,
    Mark::Video,
    Mark::Archive,
    Mark::Document,
    Mark::Info,
    Mark::Success,
    Mark::Warning,
    Mark::Danger,
];

/// A dash and the control that sends a window away are the one level stroke; no other two marks look alike.
#[test]
fn no_two_marks_look_alike() {
    let drawn: Vec<(Mark, Vec<Point>)> = MARKS
        .into_iter()
        .map(|shape| {
            (
                shape,
                outline(&shown_under(mapping([]), move || lone(shape))),
            )
        })
        .collect();
    for (at, (shape, points)) in drawn.iter().enumerate() {
        assert!(!points.is_empty(), "{shape:?} is drawn");
        for (other, others) in &drawn[at + 1..] {
            let is_one_stroke = (*shape, *other) == (Mark::Dash, Mark::Minimize);
            assert_eq!(points == others, is_one_stroke, "{shape:?} and {other:?}");
        }
    }
}

#[test]
fn every_mark_is_stroked_in_whole_pixels_of_its_surface() {
    crate::test_support::fresh_layout_runtime();
    for density in [1.0, 1.5, 2.0] {
        telar::backend::set_surface_scale_factor(density);
        for (shape, size) in MARKS.into_iter().flat_map(|shape| {
            [ControlSize::Small, ControlSize::Regular, ControlSize::Large].map(|size| (shape, size))
        }) {
            let tree = shown(|| mark(MarkProps::props().name(shape).size(size).build()).unwrap());
            for command in tree.commands().iter() {
                let DrawCommand::Path { style, .. } = command else {
                    continue;
                };
                let width = style.stroke.expect("a mark is drawn in strokes").width * density;
                assert!(
                    width >= 1.0 && (width - width.round()).abs() < 0.001,
                    "{shape:?} {size:?} at {density}: {width}"
                );
            }
        }
    }
    telar::backend::set_surface_scale_factor(1.0);
}

#[derive(Clone)]
struct Weighted(IconTokens);

impl telar::ThemeTokens for Weighted {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        extensions.insert(self.0);
    }
}

#[test]
fn a_mark_is_as_heavy_as_the_theme_draws_every_icon() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Weighted(IconTokens {
        stroke_width: Some(3.0),
        stroke_in_pixels: Some(true),
    }));
    let tree = shown(|| lone(Mark::Check));
    let widths: Vec<f32> = tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Path { style, .. } => Some(style.stroke?.width),
            _ => None,
        })
        .collect();
    assert_eq!(widths, vec![3.0]);
}

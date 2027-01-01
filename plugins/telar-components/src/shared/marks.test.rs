use telar::testing::Scoped;
use telar::{
    AlignItems, Canvas, Children, ComponentList, Container, DrawCommand, PathVerb, Point, signal,
};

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

/// What the application draws a mark as in these tests, no color of the catalog's.
const OWN: Color = Color::rgb(1.0, 0.0, 1.0);

/// A theme drawing `mark` as content of the application's: a box `width` by `height`, before one of a third of its width in the text's ink.
fn drawing(mark: Mark, width: f32, height: f32) -> Marked {
    let block = move |width: f32, own: bool| {
        Canvas::declaring(
            LayoutStyle::new().width(width).height(height).shrink(0.0),
            move |rect, text| {
                let ink = if own { OWN } else { text.color.solid_color() };
                RenderNode::rect(rect, RectStyle::filled(ink, 0.0))
            },
        )
        .map(box_item)
    };
    let content = Children::one(move || {
        let row = Container::new(
            LayoutStyle::row(),
            vec![block(width, true)?, block(width / 3.0, false)?],
        )?;
        Ok(box_item(row))
    });
    Marked(MarkTokens::from([(mark, IconContent::drawn(content))]))
}

/// Where `tree` fills a box with `color`.
fn filled(tree: &ComponentList, color: Color) -> Vec<Rect> {
    let mut found = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let DrawCommand::Rect { rect, style } = command
            && style.fill.as_ref().map(|fill| fill.solid_color()) == Some(color)
        {
            let at = matrix.apply(Point::new(rect.x, rect.y));
            let to = matrix.apply(Point::new(rect.x + rect.width, rect.y + rect.height));
            found.push(Rect::new(
                at.x.min(to.x),
                at.y.min(to.y),
                (to.x - at.x).abs(),
                (to.y - at.y).abs(),
            ));
        }
    });
    found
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
fn a_mapped_mark_is_inked_as_the_catalogs() {
    let inks = |tree: &ComponentList| crate::test_support::icon_inks(&tree.commands());
    let own = inks(&shown_under(mapping([]), checked_box));
    let mapped = inks(&shown_under(check_as_an_icon(), checked_box));
    assert!(!own.is_empty());
    assert_eq!(mapped, own);
}

#[test]
fn an_unchecked_box_shows_no_check_whatever_it_is_drawn_as() {
    for theme in [
        mapping([]),
        check_as_an_icon(),
        drawing(Mark::Check, 6.0, 4.0),
    ] {
        let selected = signal(false);
        let tree = shown_under(theme, || {
            checkbox(
                CheckboxProps::props()
                    .label("Snap to grid")
                    .selected(selected)
                    .build(),
            )
            .unwrap()
        });
        let shows =
            |tree: &ComponentList| !outline(tree).is_empty() || !filled(tree, OWN).is_empty();
        assert!(!shows(&tree));
        selected.set(true);
        telar::relayout_if_dirty();
        assert!(shows(&tree), "and shows it once it is checked");
    }
}

#[test]
fn a_mark_is_drawn_as_the_applications_content_in_its_square_and_its_ink() {
    let tree = shown_under(drawing(Mark::Close, 6.0, 4.0), || lone(Mark::Close));
    assert!(outline(&tree).is_empty(), "the catalog's own is gone");
    let side = icon_size(ControlSize::Regular);
    let own = filled(&tree, OWN);
    assert_eq!(own.len(), 1);
    assert_eq!((own[0].width, own[0].height), (6.0, 4.0));
    assert_eq!(
        own[0].x,
        (side - 8.0) / 2.0,
        "centered with what follows it"
    );
    let ink = telar::use_theme_tokens().ink();
    assert_eq!(filled(&tree, ink)[0].x, own[0].x + 6.0);
    drop(tree);
    assert_eq!(
        words_after(drawing(Mark::Close, 6.0, 4.0), Mark::Close),
        side,
        "and moves nothing around it"
    );
}

#[test]
fn content_of_the_applications_changes_with_what_it_reads() {
    let on = signal(false);
    let content = Children::one(move || {
        Canvas::new(
            LayoutStyle::new().width(8.0).height(8.0),
            move |rect| match on.get() {
                true => RenderNode::rect(rect, RectStyle::filled(OWN, 0.0)),
                false => RenderNode::Empty,
            },
        )
        .map(box_item)
    });
    let theme = Marked(MarkTokens::from([(Mark::Arc, IconContent::drawn(content))]));
    let tree = shown_under(theme, || lone(Mark::Arc));
    assert!(filled(&tree, OWN).is_empty());
    on.set(true);
    assert_eq!(filled(&tree, OWN).len(), 1);
}

#[test]
fn content_of_the_applications_outlives_where_its_theme_was_made() {
    crate::test_support::fresh_layout_runtime();
    drop(telar::testing::scoped(|| {
        telar::set_theme(drawing(Mark::Close, 6.0, 4.0));
        ComponentList::new(lone(Mark::Check))
    }));
    let tree = shown(|| lone(Mark::Close));
    assert_eq!(filled(&tree, OWN).len(), 1);
}

#[test]
fn a_mark_changes_between_an_icon_and_content_with_the_theme() {
    let tree = shown_under(mapping([]), || lone(Mark::Close));
    let own = outline(&tree);

    telar::set_theme(drawing(Mark::Close, 6.0, 4.0));
    telar::relayout_if_dirty();
    assert!(outline(&tree).is_empty());
    assert_eq!(filled(&tree, OWN).len(), 1);

    telar::set_theme(mapping([]));
    assert_eq!(outline(&tree), own);
    assert!(filled(&tree, OWN).is_empty());
}

#[test]
fn content_along_the_line_is_mirrored_right_to_left_and_across_it_is_not() {
    let order = |mark: Mark, direction: Direction| {
        telar::set_direction(direction);
        let tree = shown_under(drawing(mark, 6.0, 4.0), move || lone(mark));
        let ink = telar::use_theme_tokens().ink();
        let is_first = filled(&tree, OWN)[0].x < filled(&tree, ink)[0].x;
        telar::set_direction(Direction::Ltr);
        is_first
    };
    for mark in [Mark::ChevronForward, Mark::Check] {
        assert!(order(mark, Direction::Ltr), "{mark:?} as it was drawn");
    }
    assert!(!order(Mark::ChevronForward, Direction::Rtl), "turned round");
    assert!(order(Mark::Check, Direction::Rtl), "the same either way");
}

#[test]
fn a_mark_drawn_as_another_of_the_catalogs_is_that_one() {
    let dash = outline(&shown_under(mapping([]), || lone(Mark::Dash)));
    let theme = Marked(MarkTokens::from([(Mark::Check, Mark::Dash)]));
    assert_eq!(outline(&shown_under(theme, || lone(Mark::Check))), dash);
    let swapped = Marked(MarkTokens::from([
        (Mark::Check, Mark::Dash),
        (Mark::Dash, Mark::Check),
    ]));
    assert_eq!(outline(&shown_under(swapped, || lone(Mark::Check))), dash);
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
    assert!(drawn.contains(&(Role::CheckBox, "Snap to grid".to_string())));
    let said = Children::one(|| {
        telar::Text::declaring(|| "Yes".to_string(), LayoutStyle::new(), |text| text).map(box_item)
    });
    let words = Marked(MarkTokens::from([(Mark::Check, IconContent::drawn(said))]));
    for theme in [check_as_an_icon(), words] {
        assert_eq!(heard(&shown_under(theme, checked_box)), drawn);
    }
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
fn a_spinner_turns_the_content_its_arc_is_mapped_to() {
    let tree = shown_under(drawing(Mark::Arc, 6.0, 4.0), || {
        let props = SpinnerProps::props().label("Saving").label_hidden(true);
        spinner(props.build()).unwrap()
    });
    telar::motion::tick();
    let before = filled(&tree, OWN);
    telar::testing::advance_clock(std::time::Duration::from_millis(225));
    telar::motion::tick();
    let after = filled(&tree, OWN);
    assert_eq!((before[0].width, before[0].height), (6.0, 4.0));
    assert!(
        (after[0].width - 4.0).abs() < 0.01 && (after[0].height - 6.0).abs() < 0.01,
        "a quarter turned: {after:?}"
    );
}

#[test]
fn a_mark_a_theme_maps_twice_takes_the_last() {
    let theme = mapping([
        (Mark::Close, telar::icon!("lucide:x")),
        (Mark::Close, telar::icon!("lucide:minus")),
    ]);
    assert!(theme.0.maps(Mark::Close) && !theme.0.maps(Mark::Check));
    let dash = outline(&shown_under(mapping([]), || lone(Mark::Dash)));
    assert_eq!(outline(&shown_under(theme, || lone(Mark::Close))), dash);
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

const MARKS: [Mark; 37] = [
    Mark::ChevronDown,
    Mark::ChevronUp,
    Mark::ChevronForward,
    Mark::ChevronBack,
    Mark::ArrowDown,
    Mark::ArrowUp,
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

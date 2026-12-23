use std::rc::Rc;

use telar::testing::{Scoped, drawn_text, scoped};
use telar::{
    AvailableSpace, Color, ComponentList, Container, Direction, DrawCommand, LayoutError,
    LayoutItem, LayoutStyle, LoadingMotion, Rect, RectStyle, ShapeStyle, SurfaceAmendment, Text,
    ThemeTokens, box_item, compute_layout, provide_theme, relayout_if_dirty,
};

use crate::test_support::fresh_layout_runtime;
use crate::{SkeletonProps, SkeletonShape, skeleton};

const LOADING: Color = Color::rgba(0.2, 0.6, 0.4, 1.0);

/// A theme whose placeholders rest in a fill no other paint of the tree takes.
#[derive(Clone)]
struct Loading;

impl ThemeTokens for Loading {
    fn loading_motion(&self) -> LoadingMotion {
        LoadingMotion::Still
    }
    fn loading_fill(&self) -> Color {
        LOADING
    }
}

/// `build` laid out under [`Loading`] in a column 240 wide, flowing as `direction` says.
fn mounted(
    direction: Direction,
    build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Scoped<ComponentList> {
    fresh_layout_runtime();
    telar::set_direction(direction);
    let tree = scoped(|| {
        let themed = provide_theme(Loading, build).unwrap();
        let column =
            Container::new(LayoutStyle::column().width(240.0), vec![box_item(themed)]).unwrap();
        compute_layout(
            column.layout_node(),
            AvailableSpace::MaxContent,
            AvailableSpace::MaxContent,
        )
        .unwrap();
        ComponentList::new(box_item(column))
    });
    relayout_if_dirty();
    telar::set_direction(Direction::Ltr);
    tree
}

fn one(props: SkeletonProps) -> Scoped<ComponentList> {
    mounted(Direction::Ltr, move || skeleton(props))
}

fn lines(count: u32) -> SkeletonProps {
    SkeletonProps::props().lines(count).build()
}

/// Every placeholder the tree draws, in the order drawn.
fn placeholders(tree: &ComponentList) -> Vec<(Rect, RectStyle)> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, style, .. } => Some((*rect, **style)),
            _ => None,
        })
        .filter(|(_, style)| style.fill.is_some_and(|fill| fill.solid_color() == LOADING))
        .collect()
}

#[test]
fn no_reader_hears_a_skeleton_whatever_it_stands_for() {
    for props in [
        SkeletonProps::props().build(),
        SkeletonProps::props().shape(SkeletonShape::Circle).build(),
        lines(3),
    ] {
        let tree = one(props);
        assert!(!placeholders(&tree).is_empty(), "it draws a placeholder");
        assert_eq!(telar::inspect::snapshot(&tree.commands()), []);
    }
}

#[test]
fn a_skeleton_draws_one_placeholder_or_one_a_line() {
    assert_eq!(placeholders(&one(SkeletonProps::props().build())).len(), 1);
    assert_eq!(placeholders(&one(lines(1))).len(), 1);
    assert_eq!(placeholders(&one(lines(4))).len(), 4);
}

#[test]
fn a_style_shapes_the_placeholder_but_never_colors_it() {
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
    let style = Rc::new(move |paint: RectStyle, _: telar::Rect| {
        paint
            .with_fill(red)
            .with_radius(telar::BorderRadius::all(2.0))
    }) as SurfaceAmendment;
    let tree = one(SkeletonProps::props().style(style).build());
    let [(_, drawn)] = placeholders(&tree)[..] else {
        panic!("one placeholder in the theme's loading fill");
    };
    assert_eq!(drawn.radius, telar::BorderRadius::all(2.0));
}

#[test]
fn the_last_of_several_lines_ends_short_on_the_side_the_text_ends() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let tree = mounted(direction, || skeleton(lines(3)));
        let bars: Vec<Rect> = placeholders(&tree)
            .into_iter()
            .map(|(rect, _)| rect)
            .collect();
        let [first, second, last] = bars[..] else {
            panic!("three lines");
        };
        assert_eq!(first.width, second.width, "{direction:?}");
        assert!(last.width < first.width, "{direction:?}");
        match direction {
            Direction::Ltr => assert_eq!(last.x, first.x),
            Direction::Rtl => assert_eq!(last.x + last.width, first.x + first.width),
        }
    }
}

#[test]
fn a_single_line_runs_as_far_as_the_first_of_several() {
    let alone = placeholders(&one(lines(1)))[0].0;
    let first = placeholders(&one(lines(2)))[0].0;
    assert_eq!(alone.width, first.width);
}

#[test]
fn what_follows_three_lines_stands_where_it_follows_three_lines_of_text() {
    let tree = mounted(Direction::Ltr, || {
        let words = Text::declaring(
            || "Every save\nis kept\nfor 30 days".to_string(),
            LayoutStyle::new(),
            |inherited| inherited,
        )?;
        let after_words = Text::declaring(
            || "After the words".to_string(),
            LayoutStyle::new(),
            |inherited| inherited,
        )?;
        let after_lines = Text::declaring(
            || "After the lines".to_string(),
            LayoutStyle::new(),
            |inherited| inherited,
        )?;
        let side = |items: Vec<Box<dyn LayoutItem>>| -> Result<Box<dyn LayoutItem>, LayoutError> {
            Ok(box_item(Container::new(
                LayoutStyle::column().flex_grow(1.0).flex_basis(0.0),
                items,
            )?))
        };
        let row = Container::new(
            LayoutStyle::new().flex_row(),
            vec![
                side(vec![box_item(words), box_item(after_words)])?,
                side(vec![skeleton(lines(3))?, box_item(after_lines)])?,
            ],
        )?;
        Ok(box_item(row))
    });
    let words = drawn_text(&tree, "After the words").expect("drawn").rect;
    let lines = drawn_text(&tree, "After the lines").expect("drawn").rect;
    assert_eq!(lines.y, words.y);
}

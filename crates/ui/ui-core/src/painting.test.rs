use geometry_core::{Color, Point, Rect, Transform};
use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle};
use renderer_core::{Border, DrawCommand, Paint, RectStyle, ShapeStyle};
use ui_tree::ComponentList;

use crate::annotation::Accessible;
use crate::border::logical_border_widths;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime, set_direction};
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::transform_origin::{TransformOrigin, box_transform_about};

const INSIDE: Color = Color::rgb(1.0, 0.0, 0.0);
const OUTSIDE: Color = Color::rgb(0.0, 0.0, 1.0);

/// A box filled with `fill`, framed on its start side and scaled from its start.
fn framed(fill: Color) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(40.0).height(30.0),
        move |_| {
            RectStyle::default()
                .with_fill(fill)
                .with_border(Border::new(
                    Paint::Solid(Color::rgb(0.0, 0.0, 0.0)),
                    logical_border_widths(0.0, 0.0, 0.0, 0.0, Some(2.0), None),
                ))
        },
        vec![],
    )
    .unwrap()
    .with_transform(|r| box_transform_about(r, TransformOrigin::start(), 0.0, 2.0, 2.0, 0.0, 0.0))
}

/// How a box filled with `fill` is drawn: its frame's thicknesses, the matrix it is drawn under, and the box it was laid out as.
struct Drawn {
    widths: [f32; 4],
    matrix: Transform,
    rect: Rect,
}

impl Drawn {
    /// Where the middle of the box's left edge is drawn.
    fn left_edge(&self) -> Point {
        self.matrix.apply(Point::new(
            self.rect.x,
            self.rect.y + self.rect.height / 2.0,
        ))
    }

    fn laid_out_left_edge(&self) -> Point {
        Point::new(self.rect.x, self.rect.y + self.rect.height / 2.0)
    }
}

/// In a right-to-left surface, a framed box beside a box that reads left to right, and one inside it.
fn drawn() -> (Drawn, Drawn) {
    reset_layout_runtime();
    set_direction(Direction::Rtl);
    let island = Container::new(LayoutStyle::new(), vec![box_item(framed(INSIDE))])
        .unwrap()
        .dir(Direction::Ltr);
    let page = Container::new(
        LayoutStyle::new().flex_column().width(400.0),
        vec![box_item(framed(OUTSIDE)), box_item(island)],
    )
    .unwrap();
    compute_layout(
        page.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let tree = ComponentList::new(page);
    let mut matrix = Transform::IDENTITY;
    let mut found = Vec::new();
    for command in tree.commands().iter() {
        match command {
            DrawCommand::PushMatrix { transform } => matrix = *transform,
            DrawCommand::Rect { rect, style } => {
                if let (Some(Paint::Solid(fill)), Some(border)) = (style.fill, style.border) {
                    found.push((
                        fill,
                        Drawn {
                            widths: border.widths,
                            matrix,
                            rect: *rect,
                        },
                    ));
                }
            }
            _ => {}
        }
    }
    set_direction(Direction::Ltr);
    let mut take = |wanted: Color| {
        let at = found
            .iter()
            .position(|(fill, _)| *fill == wanted)
            .expect("the box is drawn");
        found.remove(at).1
    };
    let inside = take(INSIDE);
    let outside = take(OUTSIDE);
    (inside, outside)
}

/// A frame on the start side lands on the left inside a box that reads left to right, and on the right beside it.
#[test]
fn a_start_frame_follows_the_direction_of_the_box_it_frames() {
    let (inside, outside) = drawn();
    assert_eq!(inside.widths, [0.0, 0.0, 0.0, 2.0]);
    assert_eq!(outside.widths, [0.0, 2.0, 0.0, 0.0]);
}

/// A box scaled from its start keeps its left edge where it was laid out inside a box that reads left to right, and grows from its right edge beside it.
#[test]
fn a_start_origin_follows_the_direction_of_the_box_it_scales() {
    let (inside, outside) = drawn();
    assert_eq!(inside.left_edge(), inside.laid_out_left_edge());
    assert_ne!(outside.left_edge(), outside.laid_out_left_edge());
}

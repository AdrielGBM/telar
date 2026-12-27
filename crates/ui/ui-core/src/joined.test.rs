use geometry_core::{BorderRadius, Rect};
use i18n_core::Direction;
use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Axis, Event, PointerSource, Toggled};
use reactive_core::{RwSignal, signal};
use renderer_core::{Border, Color, DrawCommand, Paint, RectStyle, ShapeStyle};
use ui_tree::ComponentList;

use super::Joined;
use crate::OwnedBuild;
use crate::annotation::Accessible;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime, set_direction};
use crate::focus::{self, Role};
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;

const R: f32 = 6.0;
const FRAME: f32 = 2.0;
const WIDE: f32 = 40.0;

/// A tree laid out in a 400 by 200 space, with the build that made it, which frees its nodes when dropped.
struct Shown {
    tree: ComponentList,
    root: layout_core::NodeId,
    _built: OwnedBuild,
}

fn shown<T: LayoutItem + 'static>(build: impl FnOnce() -> T) -> Shown {
    reset_layout_runtime();
    focus::clear();
    let (item, built) = OwnedBuild::run(move || {
        let item = build();
        Container::new(
            LayoutStyle::new().flex_row().width(400.0).height(200.0),
            vec![box_item(item)],
        )
        .unwrap()
    });
    let shown = Shown {
        root: item.layout_node(),
        tree: ComponentList::new(item),
        _built: built,
    };
    shown.lay_out();
    shown
}

impl Shown {
    fn lay_out(&self) {
        compute_layout(
            self.root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
        crate::context::relayout_if_dirty();
        let _ = self.tree.commands();
    }

    /// Every box drawn in the color of one of `controls`, in the order it is drawn, as the rect it covers and its corners.
    fn drawn(&self, controls: &[Color]) -> Vec<(Color, Rect, BorderRadius)> {
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Rect { rect, style } => {
                    let Some(Paint::Solid(fill)) = style.fill.as_ref() else {
                        return None;
                    };
                    let fill = *fill;
                    controls
                        .contains(&fill)
                        .then_some((fill, *rect, style.radius))
                }
                _ => None,
            })
            .collect()
    }

    fn corners(&self, controls: &[Color]) -> Vec<BorderRadius> {
        let drawn = self.drawn(controls);
        controls
            .iter()
            .map(|color| {
                drawn
                    .iter()
                    .find(|(fill, _, _)| fill == color)
                    .map(|(_, _, radius)| *radius)
                    .expect("each control is drawn")
            })
            .collect()
    }

    fn rect_of(&self, control: Color) -> Rect {
        self.drawn(&[control])
            .first()
            .map(|(_, rect, _)| *rect)
            .expect("the control is drawn")
    }

    fn order(&self, controls: &[Color]) -> Vec<Color> {
        self.drawn(controls)
            .into_iter()
            .map(|(fill, _, _)| fill)
            .collect()
    }

    fn route(&mut self, event: &Event) {
        let _ = self.tree.dispatch(event);
        let _ = self.tree.commands();
    }
}

const ONE: Color = Color::rgba(0.9, 0.1, 0.1, 1.0);
const TWO: Color = Color::rgba(0.1, 0.9, 0.1, 1.0);
const THREE: Color = Color::rgba(0.1, 0.1, 0.9, 1.0);

/// A control's surface: rounded, framed `frame` wide on every side, filled in `fill`, a deeper fill while the pointer is over it.
fn surface(fill: Color, frame: f32) -> StyledContainer {
    let style = move |_: Rect| {
        RectStyle::default()
            .with_fill(fill)
            .with_radius(BorderRadius::all(R))
            .with_border(Border::new(Color::BLACK, [frame; 4]))
    };
    StyledContainer::new(
        LayoutStyle::new().width(WIDE).height(24.0),
        style,
        Vec::new(),
    )
    .unwrap()
    .hover_style(style)
    .principal_surface()
}

fn joined(axis: Axis, controls: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    let layout = match axis {
        Axis::Horizontal => LayoutStyle::row(),
        Axis::Vertical => LayoutStyle::column(),
    };
    StyledContainer::new(layout, |_| RectStyle::default(), controls)
        .unwrap()
        .joins(Joined::new(axis))
}

fn three(axis: Axis) -> Shown {
    shown(move || {
        joined(
            axis,
            vec![
                box_item(surface(ONE, FRAME)),
                box_item(surface(TWO, FRAME)),
                box_item(surface(THREE, FRAME)),
            ],
        )
    })
}

fn corners(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> BorderRadius {
    BorderRadius {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
}

fn left_to_right() -> Vec<BorderRadius> {
    vec![
        corners(R, 0.0, 0.0, R),
        BorderRadius::zero(),
        corners(0.0, R, R, 0.0),
    ]
}

#[test]
fn a_row_squares_the_corners_where_its_controls_meet_and_keeps_those_at_its_ends() {
    let row = three(Axis::Horizontal);
    assert_eq!(row.corners(&[ONE, TWO, THREE]), left_to_right());
}

#[test]
fn right_to_left_text_squares_the_corners_on_the_other_side() {
    set_direction(Direction::Rtl);
    let row = three(Axis::Horizontal);
    let squared = row.corners(&[ONE, TWO, THREE]);
    set_direction(Direction::Ltr);
    assert_eq!(
        squared,
        vec![
            corners(0.0, R, R, 0.0),
            BorderRadius::zero(),
            corners(R, 0.0, 0.0, R),
        ]
    );
}

#[test]
fn a_column_squares_the_tops_and_bottoms_where_its_controls_meet() {
    let column = three(Axis::Vertical);
    assert_eq!(
        column.corners(&[ONE, TWO, THREE]),
        vec![
            corners(R, R, 0.0, 0.0),
            BorderRadius::zero(),
            corners(0.0, 0.0, R, R),
        ]
    );
}

#[test]
fn a_lone_control_keeps_every_corner() {
    let alone = shown(|| joined(Axis::Horizontal, vec![box_item(surface(ONE, FRAME))]));
    assert_eq!(alone.corners(&[ONE]), vec![BorderRadius::all(R)]);
}

#[test]
fn neighbors_overlap_by_the_narrower_of_their_frames_so_one_line_stands_between_them() {
    let row = shown(|| {
        joined(
            Axis::Horizontal,
            vec![
                box_item(surface(ONE, FRAME)),
                box_item(surface(TWO, FRAME)),
                box_item(surface(THREE, 1.0)),
            ],
        )
    });
    let (one, two, three) = (row.rect_of(ONE), row.rect_of(TWO), row.rect_of(THREE));
    assert_eq!((one.x + one.width) - two.x, FRAME);
    assert_eq!((two.x + two.width) - three.x, 1.0);
}

/// A control as short as a pointer can do with loses the edge a neighbor drawn over it covers, so it stands that much longer.
#[test]
fn the_smallest_controls_keep_a_whole_target_beside_what_their_neighbors_cover() {
    let column = three(Axis::Vertical);
    let (one, two, three) = (
        column.rect_of(ONE),
        column.rect_of(TWO),
        column.rect_of(THREE),
    );
    assert_eq!(two.y - one.y, crate::MIN_TARGET);
    assert_eq!(three.y - (one.y + one.height), crate::MIN_TARGET);
    assert_eq!(
        (three.y + three.height) - (two.y + two.height),
        crate::MIN_TARGET
    );
}

#[test]
fn a_column_overlaps_its_controls_down_the_way_it_runs() {
    let column = three(Axis::Vertical);
    let (one, two) = (column.rect_of(ONE), column.rect_of(TWO));
    assert_eq!((one.y + one.height) - two.y, FRAME);
    assert_eq!(one.x, two.x);
}

/// A box that is no control's surface, as a rule standing between two controls is.
fn rule() -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            LayoutStyle::new().width(1.0).height(24.0),
            |_| RectStyle::default().with_fill(Color::BLACK),
            Vec::new(),
        )
        .unwrap(),
    )
}

#[test]
fn a_rule_between_two_controls_is_overlapped_by_neither_and_keeps_its_own_shape() {
    let row = shown(|| {
        joined(
            Axis::Horizontal,
            vec![
                box_item(surface(ONE, FRAME)),
                rule(),
                box_item(surface(TWO, FRAME)),
            ],
        )
    });
    let (one, two) = (row.rect_of(ONE), row.rect_of(TWO));
    assert_eq!(
        two.x - (one.x + one.width),
        1.0,
        "the rule stands whole between them"
    );
    assert_eq!(
        row.corners(&[ONE, TWO]),
        vec![corners(R, 0.0, 0.0, R), corners(0.0, R, R, 0.0)],
        "both still meet a neighbor there"
    );
}

#[test]
fn a_hidden_control_gives_its_place_up() {
    let shown_last: RwSignal<bool> = signal(true);
    let row = shown(move || {
        let last = surface(THREE, FRAME).styled_by(move || {
            let style = LayoutStyle::new().width(WIDE).height(24.0);
            match shown_last.get() {
                true => style,
                false => style.display_none(),
            }
        });
        joined(
            Axis::Horizontal,
            vec![
                box_item(surface(ONE, FRAME)),
                box_item(surface(TWO, FRAME)),
                box_item(last),
            ],
        )
    });
    shown_last.set(false);
    row.lay_out();
    assert_eq!(
        row.corners(&[ONE, TWO]),
        vec![corners(R, 0.0, 0.0, R), corners(0.0, R, R, 0.0)],
        "the one before it is last now"
    );
    shown_last.set(true);
    row.lay_out();
    assert_eq!(row.corners(&[ONE, TWO, THREE]), left_to_right());
}

#[test]
fn a_control_inside_another_control_s_surface_is_not_joined() {
    let row = shown(|| {
        let holder = StyledContainer::new(
            LayoutStyle::row().width(120.0).height(32.0),
            |_| {
                RectStyle::default()
                    .with_fill(ONE)
                    .with_radius(BorderRadius::all(R))
            },
            vec![box_item(surface(THREE, FRAME))],
        )
        .unwrap()
        .principal_surface();
        joined(
            Axis::Horizontal,
            vec![box_item(holder), box_item(surface(TWO, FRAME))],
        )
    });
    assert_eq!(
        row.corners(&[ONE, TWO, THREE]),
        vec![
            corners(R, 0.0, 0.0, R),
            corners(0.0, R, R, 0.0),
            BorderRadius::all(R),
        ]
    );
}

#[test]
fn a_box_that_is_no_principal_surface_keeps_its_corners() {
    let row = shown(|| {
        let plain = StyledContainer::new(
            LayoutStyle::new().width(WIDE).height(24.0),
            |_| {
                RectStyle::default()
                    .with_fill(ONE)
                    .with_radius(BorderRadius::all(R))
            },
            Vec::new(),
        )
        .unwrap();
        joined(
            Axis::Horizontal,
            vec![box_item(plain), box_item(surface(TWO, FRAME))],
        )
    });
    assert_eq!(
        row.corners(&[ONE, TWO]),
        vec![BorderRadius::all(R), corners(0.0, R, R, 0.0)]
    );
}

#[test]
fn a_joined_box_inside_another_takes_the_outer_one_s_joined_sides_too() {
    let row = shown(|| {
        let inner = joined(
            Axis::Vertical,
            vec![
                box_item(surface(TWO, FRAME)),
                box_item(surface(THREE, FRAME)),
            ],
        );
        joined(
            Axis::Horizontal,
            vec![box_item(surface(ONE, FRAME)), box_item(inner)],
        )
    });
    assert_eq!(
        row.corners(&[ONE, TWO, THREE]),
        vec![
            corners(R, 0.0, 0.0, R),
            corners(0.0, R, 0.0, 0.0),
            corners(0.0, 0.0, R, 0.0),
        ]
    );
}

fn moved_to(rect: Rect) -> Event {
    Event::PointerMoved {
        x: f64::from(rect.x + rect.width / 2.0),
        y: f64::from(rect.y + rect.height / 2.0),
        source: PointerSource::Mouse,
    }
}

#[test]
fn the_control_the_pointer_is_over_is_drawn_over_its_neighbors() {
    let mut row = three(Axis::Horizontal);
    assert_eq!(row.order(&[ONE, TWO, THREE]), vec![ONE, TWO, THREE]);
    let middle = row.rect_of(TWO);
    row.route(&moved_to(middle));
    assert_eq!(row.order(&[ONE, TWO, THREE]), vec![ONE, THREE, TWO]);
    row.route(&moved_to(Rect::new(390.0, 190.0, 1.0, 1.0)));
    assert_eq!(row.order(&[ONE, TWO, THREE]), vec![ONE, TWO, THREE]);
}

#[test]
fn a_control_turned_on_is_drawn_over_its_neighbors() {
    let on: RwSignal<bool> = signal(false);
    let row = shown(move || {
        let toggle = surface(ONE, FRAME)
            .stop(Role::Button)
            .toggled(move || match on.get() {
                true => Toggled::On,
                false => Toggled::Off,
            });
        joined(
            Axis::Horizontal,
            vec![box_item(toggle), box_item(surface(TWO, FRAME))],
        )
    });
    assert_eq!(row.order(&[ONE, TWO]), vec![ONE, TWO]);
    on.set(true);
    assert_eq!(row.order(&[ONE, TWO]), vec![TWO, ONE]);
}

#[test]
fn a_control_holding_focus_is_drawn_over_its_neighbors() {
    let row = shown(|| {
        joined(
            Axis::Horizontal,
            vec![
                box_item(surface(ONE, FRAME).stop(Role::Button)),
                box_item(surface(TWO, FRAME)),
            ],
        )
    });
    focus::focus_next();
    assert_eq!(row.order(&[ONE, TWO]), vec![TWO, ONE]);
}

impl Shown {
    /// Whether the element a document makes of the control `name` names stacks it over the boxes beside it.
    fn raised_in_document(&self, name: &str) -> bool {
        self.tree
            .commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::PushElement { element }
                    if element.semantics.label.as_deref() == Some(name) =>
                {
                    Some(element.raised)
                }
                _ => None,
            })
            .expect("the control is an element")
    }
}

#[test]
fn a_document_stacks_the_control_drawn_over_its_neighbors_above_them() {
    let was = ui_tree::set_element_capture(true);
    let on: RwSignal<bool> = signal(false);
    let row = shown(move || {
        let toggle = surface(ONE, FRAME)
            .stop(Role::Button)
            .a11y_label(|| "Bold".to_string())
            .toggled(move || match on.get() {
                true => Toggled::On,
                false => Toggled::Off,
            });
        joined(
            Axis::Horizontal,
            vec![box_item(toggle), box_item(surface(TWO, FRAME))],
        )
    });
    let off = row.raised_in_document("Bold");
    on.set(true);
    let turned_on = row.raised_in_document("Bold");
    ui_tree::set_element_capture(was);
    assert!(!off);
    assert!(turned_on);
}

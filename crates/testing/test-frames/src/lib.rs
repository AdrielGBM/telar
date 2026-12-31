//! What the tests of every renderer draw to hold a frame drawn over the one before it to the same frame drawn from scratch.

#![warn(missing_docs)]

use std::sync::Arc;

use geometry_core::{Point, Rect, Transform};
use renderer_core::{
    BackdropBlur, BlendMode, Border, BorderRadius, Color, DrawCommand, Element, ElementId,
    Gradient, LayerMask, LineCap, LineJoin, Paint, PathData, PathStyle, RectStyle, Semantics,
    Shadow, ShapeStyle, Stroke, TextShadow, TextStyle, TextWrap,
};
use test_generated::{Just, Strategy, any, collection, prop_oneof};

/// The size, in pixels, the frames are made for.
pub const SURFACE: (u32, u32) = (96, 64);

const WORDS: [&str; 4] = ["", "fjg", "A wide line of words", "é\nqy"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Nothing,
    Plain,
    Rounded(u8),
    Bordered(u8),
    Shadowed(u8),
    /// Filled from its color to white, across or down.
    Ramp(bool),
    Line(u8, LineCap),
    /// A path, casting a shadow blurred this much.
    Slope(LineJoin, Option<u8>),
    /// A text, broken at the box's width or not, casting a shadow blurred this much.
    Words(usize, TextWrap, Option<u8>),
}

/// What the box and what it holds are drawn through.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Through {
    Nothing,
    Clip(u8),
    /// A clip whose content is moved by whole pixels, as a scroll moves its own.
    Scroll(i8, i8),
    Turn(i8),
    /// Drawn at this many quarters of its size, across and down.
    Grow(u8, u8),
    Fade(u8),
    Blur(u8),
    Multiply,
    /// Shown only where the box with these corners is.
    Mask(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    /// The box, in quarters of a pixel.
    place: (i16, i16),
    size: (u16, u16),
    shape: Shape,
    tint: (u8, u8, u8, u8),
    through: Through,
}

impl Look {
    fn rect(self) -> Rect {
        let ((x, y), (width, height)) = (self.place, self.size);
        let quarter = |px: f32| px / 4.0;
        Rect::new(
            quarter(f32::from(x)),
            quarter(f32::from(y)),
            quarter(f32::from(width)),
            quarter(f32::from(height)),
        )
    }

    fn color(self) -> Color {
        let (r, g, b, a) = self.tint;
        Color::from_rgba_u8(r, g, b, a)
    }

    fn drawn(self) -> Option<DrawCommand> {
        let (rect, color) = (self.rect(), self.color());
        let boxed = |style: RectStyle| {
            Some(DrawCommand::Rect {
                rect,
                style: Arc::new(style),
            })
        };
        match self.shape {
            Shape::Nothing => None,
            Shape::Plain => boxed(RectStyle::filled(color, 0.0)),
            Shape::Rounded(radius) => boxed(RectStyle::filled(color, f32::from(radius))),
            Shape::Bordered(width) => boxed(RectStyle {
                border: Some(Border::uniform(color, f32::from(width) / 2.0)),
                ..RectStyle::default()
            }),
            Shape::Shadowed(blur) => boxed(RectStyle::filled(color, 3.0).with_shadow(shadow(blur))),
            Shape::Ramp(across) => {
                let end = match across {
                    true => Point::new(rect.x + rect.width, rect.y),
                    false => Point::new(rect.x, rect.y + rect.height),
                };
                boxed(RectStyle {
                    fill: Some(Paint::Gradient(Gradient::linear(
                        Point::new(rect.x, rect.y),
                        end,
                        &[(0.0, color), (1.0, Color::WHITE)],
                    ))),
                    ..RectStyle::default()
                })
            }
            Shape::Line(width, cap) => Some(DrawCommand::Line {
                p1: Point::new(rect.x, rect.y),
                p2: Point::new(rect.x + rect.width, rect.y + rect.height),
                style: Arc::new(Stroke::new(color, f32::from(width)).with_cap(cap)),
            }),
            Shape::Slope(join, cast) => {
                let path = PathData::new()
                    .move_to(Point::new(rect.x, rect.y))
                    .line_to(Point::new(rect.x + rect.width, rect.y))
                    .line_to(Point::new(rect.x, rect.y + rect.height))
                    .close();
                let style = PathStyle::default()
                    .with_fill(color)
                    .with_stroke(Stroke::new(color, 1.5).with_join(join));
                Some(DrawCommand::Path {
                    data: Arc::new(path),
                    style: Arc::new(PathStyle {
                        shadow: cast.map(shadow),
                        ..style
                    }),
                })
            }
            Shape::Words(which, wrap, cast) => {
                let style = TextStyle::new(9.0, color).with_text_wrap(wrap);
                Some(DrawCommand::Text {
                    text: WORDS[which % WORDS.len()].into(),
                    spans: None,
                    rect,
                    style: Arc::new(TextStyle {
                        text_shadow: cast
                            .map_or(TextShadow::None, |blur| TextShadow::Cast(shadow(blur))),
                        ..style
                    }),
                })
            }
        }
    }

    /// `content` between the commands opening and closing what it is drawn through.
    fn around(self, content: Vec<DrawCommand>) -> Vec<DrawCommand> {
        let rect = self.rect();
        let center = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let clip = |radius: f32| DrawCommand::PushClip {
            rect,
            radius: BorderRadius::all(radius),
        };
        let layer = |opacity, backdrop_blur, blend| DrawCommand::PushLayer {
            opacity,
            backdrop_blur,
            blend,
            mask: LayerMask::None,
        };
        let (opening, closing) = match self.through {
            Through::Nothing => return content,
            Through::Clip(radius) => (vec![clip(f32::from(radius))], vec![DrawCommand::PopClip]),
            Through::Scroll(x, y) => {
                let transform = Transform::translate(f32::from(x), f32::from(y));
                (
                    vec![clip(0.0), DrawCommand::PushMatrix { transform }],
                    vec![DrawCommand::PopMatrix, DrawCommand::PopClip],
                )
            }
            Through::Turn(degrees) => {
                let transform = Transform::rotate_around(f32::from(degrees), center.0, center.1);
                (
                    vec![DrawCommand::PushMatrix { transform }],
                    vec![DrawCommand::PopMatrix],
                )
            }
            Through::Grow(across, down) => {
                let (across, down) = (f32::from(across) / 4.0, f32::from(down) / 4.0);
                let transform = Transform::scale_around(across, down, center.0, center.1);
                (
                    vec![DrawCommand::PushMatrix { transform }],
                    vec![DrawCommand::PopMatrix],
                )
            }
            Through::Fade(opacity) => (
                vec![layer(f32::from(opacity) / 255.0, None, BlendMode::Normal)],
                vec![DrawCommand::PopLayer],
            ),
            Through::Blur(blur) => {
                let blur = BackdropBlur {
                    area: rect,
                    radius: f32::from(blur),
                };
                (
                    vec![layer(1.0, Some(blur), BlendMode::Normal)],
                    vec![DrawCommand::PopLayer],
                )
            }
            Through::Multiply => (
                vec![layer(1.0, None, BlendMode::Multiply)],
                vec![DrawCommand::PopLayer],
            ),
            Through::Mask(radius) => {
                let masking = |mask| DrawCommand::PushLayer {
                    opacity: 1.0,
                    backdrop_blur: None,
                    blend: BlendMode::Normal,
                    mask,
                };
                let shown = DrawCommand::Rect {
                    rect,
                    style: Arc::new(RectStyle::filled(self.color(), f32::from(radius))),
                };
                (
                    vec![
                        masking(LayerMask::Source),
                        shown,
                        DrawCommand::PopLayer,
                        masking(LayerMask::Apply),
                    ],
                    vec![DrawCommand::PopLayer],
                )
            }
        };
        [opening, content, closing].concat()
    }
}

fn shadow(blur: u8) -> Shadow {
    Shadow::new(1.5, 2.0, f32::from(blur), Color::BLACK)
}

#[derive(Clone, Copy, Debug)]
struct Piece {
    id: u64,
    under: Option<u64>,
    look: Look,
}

/// What is on screen: boxes in the order they are painted, each under one of those before it or under none.
#[derive(Clone, Debug, Default)]
struct Scene {
    pieces: Vec<Piece>,
    made: u64,
}

impl Scene {
    fn apply(&mut self, change: &Change) {
        let count = self.pieces.len();
        match *change {
            Change::Add { under, look } => {
                let under = (count > 0 && under % 3 > 0).then(|| self.pieces[under % count].id);
                self.made += 1;
                self.pieces.push(Piece {
                    id: self.made,
                    under,
                    look,
                });
            }
            _ if count == 0 => {}
            Change::Look(which, look) => self.pieces[which % count].look = look,
            Change::Move(which, (x, y)) => {
                let place = &mut self.pieces[which % count].look.place;
                *place = (place.0 + i16::from(x), place.1 + i16::from(y));
            }
            Change::Scroll(which, down, to) => {
                let through = &mut self.pieces[which % count].look.through;
                let (x, y) = match *through {
                    Through::Scroll(x, y) => (x, y),
                    _ => (0, 0),
                };
                *through = match down {
                    true => Through::Scroll(x, to),
                    false => Through::Scroll(to, y),
                };
            }
            Change::Remove(which) => {
                let mut gone = vec![self.pieces.remove(which % count).id];
                while let Some(id) = gone.pop() {
                    let (under, kept): (Vec<Piece>, Vec<Piece>) = self
                        .pieces
                        .iter()
                        .partition(|piece| piece.under == Some(id));
                    gone.extend(under.iter().map(|piece| piece.id));
                    self.pieces = kept;
                }
            }
            Change::Raise(which) => {
                let piece = self.pieces.remove(which % count);
                self.pieces.push(piece);
            }
        }
    }

    fn commands(&self) -> Vec<DrawCommand> {
        self.under(None)
    }

    fn under(&self, id: Option<u64>) -> Vec<DrawCommand> {
        let held = self.pieces.iter().filter(|piece| piece.under == id);
        held.flat_map(|piece| {
            let element = Element::new(
                ElementId(piece.id),
                Semantics::group(),
                "",
                piece.look.rect(),
            );
            let content = (piece.look.drawn().into_iter())
                .chain(self.under(Some(piece.id)))
                .collect();
            let mut commands = vec![DrawCommand::PushElement {
                element: Arc::new(element),
            }];
            commands.extend(piece.look.around(content));
            commands.push(DrawCommand::PopElement);
            commands
        })
        .collect()
    }
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Add {
        under: usize,
        look: Look,
    },
    Look(usize, Look),
    Move(usize, (i8, i8)),
    /// Its content moved to so far along one axis, down or across.
    Scroll(usize, bool, i8),
    Remove(usize),
    /// Painted over everything beside it.
    Raise(usize),
}

fn looks() -> impl Strategy<Value = Look> {
    let cap = prop_oneof![
        Just(LineCap::Butt),
        Just(LineCap::Round),
        Just(LineCap::Square),
    ];
    let join = prop_oneof![
        Just(LineJoin::Miter),
        Just(LineJoin::Round),
        Just(LineJoin::Bevel),
    ];
    let wrap = prop_oneof![2 => Just(TextWrap::Wrap), 1 => Just(TextWrap::NoWrap)];
    let blurred = || prop_oneof![3 => Just(None), 1 => (0..6u8).prop_map(Some)];
    let shape = prop_oneof![
        1 => Just(Shape::Nothing),
        3 => Just(Shape::Plain),
        2 => (1..12u8).prop_map(Shape::Rounded),
        1 => (1..8u8).prop_map(Shape::Bordered),
        1 => (0..8u8).prop_map(Shape::Shadowed),
        1 => (1..5u8, cap).prop_map(|(width, cap)| Shape::Line(width, cap)),
        1 => any::<bool>().prop_map(Shape::Ramp),
        1 => (join, blurred()).prop_map(|(join, cast)| Shape::Slope(join, cast)),
        2 => (0..WORDS.len(), wrap, blurred())
            .prop_map(|(which, wrap, cast)| Shape::Words(which, wrap, cast)),
    ];
    let through = prop_oneof![
        6 => Just(Through::Nothing),
        2 => (0..8u8).prop_map(Through::Clip),
        2 => (-20..20i8, -20..20i8).prop_map(|(x, y)| Through::Scroll(x, y)),
        1 => (-90..90i8).prop_map(Through::Turn),
        1 => (1..12u8, 1..12u8).prop_map(|(across, down)| Through::Grow(across, down)),
        1 => any::<u8>().prop_map(Through::Fade),
        1 => (0..6u8).prop_map(Through::Blur),
        1 => Just(Through::Multiply),
        1 => (0..8u8).prop_map(Through::Mask),
    ];
    let place = (-60..400i16, -60..270i16);
    let size = (0..300u16, 0..200u16);
    (place, size, shape, any::<(u8, u8, u8, u8)>(), through).prop_map(
        |(place, size, shape, tint, through)| Look {
            place,
            size,
            shape,
            tint,
            through,
        },
    )
}

/// Two frames or more of boxes, words and lines that come, go, move and scroll, each drawn through clips, turns and layers.
pub fn frames() -> impl Strategy<Value = Frames> {
    let which = || 0..32usize;
    let change = prop_oneof![
        3 => (which(), looks()).prop_map(|(under, look)| Change::Add { under, look }),
        2 => (which(), looks()).prop_map(|(which, look)| Change::Look(which, look)),
        2 => (which(), any::<(i8, i8)>()).prop_map(|(which, by)| Change::Move(which, by)),
        2 => (which(), any::<bool>(), -20..20i8)
            .prop_map(|(which, down, to)| Change::Scroll(which, down, to)),
        1 => which().prop_map(Change::Remove),
        1 => which().prop_map(Change::Raise),
    ];
    let first = (which(), looks()).prop_map(|(under, look)| Change::Add { under, look });
    (
        collection::vec(first, 1..8),
        collection::vec(collection::vec(change, 0..3), 1..4),
    )
        .prop_map(|(first, rest)| Frames([vec![first], rest].concat()))
}

/// The changes each frame draws, the first of them from nothing.
#[derive(Clone, Debug)]
pub struct Frames(Vec<Vec<Change>>);

impl Frames {
    /// What each frame draws, whole.
    pub fn drawn(&self) -> Vec<Vec<DrawCommand>> {
        let mut scene = Scene::default();
        (self.0.iter())
            .map(|changes| {
                changes.iter().for_each(|change| scene.apply(change));
                scene.commands()
            })
            .collect()
    }
}

/// How far off a pixel may be: one of the sixteen samples it is smoothed from, which a curve cut by the edge of the buffer it is drawn in gains or loses with where it is cut.
const SAMPLE: u8 = 16;

/// Where two pictures of [`SURFACE`], as RGBA bytes, show something else.
pub fn differing(one: &[u8], other: &[u8]) -> Vec<(u32, u32)> {
    let pixels = |all: &[u8]| all.as_chunks::<4>().0.to_vec();
    (0u32..)
        .zip(pixels(one).into_iter().zip(pixels(other)))
        .filter(|(_, (a, b))| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > SAMPLE))
        .map(|(at, _)| (at % SURFACE.0, at / SURFACE.0))
        .collect()
}

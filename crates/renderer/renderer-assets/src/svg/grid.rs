//! Standing fitted artwork on the device's pixels: strokes a whole number of pixels wide, their level and upright runs along pixel edges.

use std::sync::Arc;

use geometry_core::Point;
use renderer_core::{DrawCommand, PathData, PathStyle, PathVerb, Stroke};

use super::PixelGrid;

/// How far off level or upright a run may be, as a share of its length, and still count as one: an arc flattened into curves meets its ends only nearly square.
const SQUARENESS: f32 = 0.01;

/// Added to a distance before it is rounded, so two that differ only by the noise of the fit round alike.
const NOISE: f32 = 0.001;

/// `commands`, fitted in a box of `size`, redrawn on `grid`. Artwork without strokes comes back as it is.
pub(super) fn on_grid(
    commands: Vec<DrawCommand>,
    size: (f32, f32),
    grid: PixelGrid,
) -> Vec<DrawCommand> {
    let Some(drawn) = commands
        .iter()
        .find_map(|command| Some(stroke_of(command)?.width))
        .filter(|_| grid.density > 0.0)
    else {
        return commands;
    };
    let stands = grid
        .places
        .then(|| Placement::new(&commands, size, drawn, grid.density));
    commands
        .into_iter()
        .map(|command| match command {
            DrawCommand::Path { data, style } => DrawCommand::Path {
                data: match &stands {
                    Some(placement) => Arc::new(moved(&data, |p| placement.of(p))),
                    None => data,
                },
                style: match &style.stroke {
                    Some(stroke) => Arc::new(PathStyle {
                        stroke: Some(Stroke {
                            width: whole_width(stroke.width, grid.density) / grid.density,
                            ..*stroke
                        }),
                        ..*style
                    }),
                    None => style,
                },
            },
            other => other,
        })
        .collect()
}

fn stroke_of(command: &DrawCommand) -> Option<&Stroke> {
    match command {
        DrawCommand::Path { style, .. } => style.stroke.as_ref(),
        _ => None,
    }
}

/// `width` in whole device pixels, never less than one.
fn whole_width(width: f32, density: f32) -> f32 {
    (width * density).round().max(1.0)
}

/// Where each point of the artwork stands on the pixels.
struct Placement {
    x: Axis,
    y: Axis,
    shift: Point,
}

impl Placement {
    fn new(commands: &[DrawCommand], size: (f32, f32), stroke: f32, density: f32) -> Self {
        let parts = stroked_parts(commands);
        let whole = whole_width(stroke, density);
        let anchors = anchors(&parts, stroke);
        let is_free = anchors.x.is_empty() && anchors.y.is_empty();
        let mut placement = Self {
            x: Axis::new(anchors.x, size.0, whole, density),
            y: Axis::new(anchors.y, size.1, whole, density),
            shift: Point::new(0.0, 0.0),
        };
        if is_free {
            placement.shift = diagonal_shift(&parts, &placement, whole, density);
        }
        placement
    }

    fn of(&self, p: Point) -> Point {
        Point::new(self.x.at(p.x) + self.shift.x, self.y.at(p.y) + self.shift.y)
    }
}

/// How far to move artwork whose only straight runs are diagonal ones, as a check's and a chevron's are, for the longest of each slope to run from pixel to pixel rather than between two. Of the ways to do it, the one that leaves the ends of its runs nearest to where a stroke covers whole pixels.
fn diagonal_shift(parts: &[Vec<Segment>], placed: &Placement, stroke: f32, density: f32) -> Point {
    let straight = || parts.iter().flatten().filter(|segment| !segment.curved);
    let off = |rises: bool| {
        let longest = straight()
            .filter(|segment| segment.is_diagonal(rises))
            .max_by(|a, b| a.span().total_cmp(&b.span()))?;
        let at = placed.of(longest.from);
        let line = match rises {
            true => at.x + at.y,
            false => at.x - at.y,
        } * density;
        Some(line - (line + NOISE).floor())
    };
    let (rising, falling) = (off(true), off(false));
    let ways = |off: Option<f32>| match off {
        Some(off) if off.abs() > 2.0 * NOISE => vec![-off, 1.0 - off],
        _ => vec![0.0],
    };
    let rests = |at: f32| {
        let from_edge = at * density - stroke / 2.0;
        (from_edge - from_edge.round()).abs()
    };
    let unrest = |shift: Point| -> f32 {
        straight()
            .flat_map(|segment| [segment.from, segment.to])
            .map(|end| {
                let end = placed.of(end);
                rests(end.x + shift.x) + rests(end.y + shift.y)
            })
            .sum::<f32>()
            + (shift.x.abs() + shift.y.abs()) * density * NOISE
    };
    let falling = ways(falling);
    ways(rising)
        .into_iter()
        .flat_map(|rise| falling.iter().map(move |fall| (rise, *fall)))
        .map(|(rise, fall)| {
            Point::new((rise + fall) / 2.0 / density, (rise - fall) / 2.0 / density)
        })
        .min_by(|a, b| unrest(*a).total_cmp(&unrest(*b)))
        .expect("each slope has at least one way to move")
}

/// Where the artwork wants a pixel's edge along each axis.
#[derive(Default)]
struct Anchors {
    x: Vec<f32>,
    y: Vec<f32>,
}

/// The lines each level or upright run of `parts` follows, the middle of each part no larger than a dot, and the sides of each round, each passed over where it nearly repeats one before it.
fn anchors(parts: &[Vec<Segment>], stroke: f32) -> Anchors {
    let mut found = Anchors::default();
    let mut rounds = Anchors::default();
    let mut runs = Anchors::default();
    for part in parts {
        let dot = |of: fn(&Point) -> f32| {
            let ends = || part.iter().flat_map(|s| [of(&s.from), of(&s.to)]);
            let (low, high) = (
                ends().fold(f32::INFINITY, f32::min),
                ends().fold(f32::NEG_INFINITY, f32::max),
            );
            (high - low <= stroke * 2.0).then_some((low + high) / 2.0)
        };
        let (dot_x, dot_y) = (dot(|p| p.x), dot(|p| p.y));
        runs.x.extend(dot_x);
        runs.y.extend(dot_y);
        for segment in part {
            let to = match segment.curved {
                true => &mut rounds,
                false => &mut runs,
            };
            if dot_x.is_none() {
                to.x.extend(segment.upright_at());
            }
            if dot_y.is_none() {
                to.y.extend(segment.level_at());
            }
        }
    }
    let apart = stroke / 4.0;
    for (into, from) in [
        (&mut found.x, runs.x.into_iter().chain(rounds.x)),
        (&mut found.y, runs.y.into_iter().chain(rounds.y)),
    ] {
        for at in from {
            if into.iter().all(|stood| (stood - at).abs() > apart) {
                into.push(at);
            }
        }
    }
    found
}

/// A straight run or a curve, and the directions it leaves and arrives in.
struct Segment {
    from: Point,
    to: Point,
    leaves: Point,
    arrives: Point,
    curved: bool,
}

impl Segment {
    fn new(from: Point, first: Point, last: Point, to: Point, curved: bool) -> Self {
        Self {
            from,
            to,
            leaves: Point::new(first.x - from.x, first.y - from.y),
            arrives: Point::new(to.x - last.x, to.y - last.y),
            curved,
        }
    }

    /// How far it runs across.
    fn span(&self) -> f32 {
        (self.to.x - self.from.x).abs()
    }

    /// Whether it runs at half a right angle, up to the right where `rises` and down to it otherwise.
    fn is_diagonal(&self, rises: bool) -> bool {
        let (across, down) = (self.to.x - self.from.x, self.to.y - self.from.y);
        let along = if rises { across + down } else { across - down };
        across != 0.0 && along.abs() <= across.abs() * SQUARENESS
    }

    fn upright_at(&self) -> impl Iterator<Item = f32> {
        [(self.leaves, self.from.x), (self.arrives, self.to.x)]
            .into_iter()
            .filter(|(way, _)| way.y != 0.0 && way.x.abs() <= way.y.abs() * SQUARENESS)
            .map(|(_, at)| at)
    }

    fn level_at(&self) -> impl Iterator<Item = f32> {
        [(self.leaves, self.from.y), (self.arrives, self.to.y)]
            .into_iter()
            .filter(|(way, _)| way.x != 0.0 && way.y.abs() <= way.x.abs() * SQUARENESS)
            .map(|(_, at)| at)
    }
}

/// The separate lines the strokes of `commands` draw.
fn stroked_parts(commands: &[DrawCommand]) -> Vec<Vec<Segment>> {
    commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Path { data, style } if style.stroke.is_some() => Some(parts(data)),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The separate lines `data` draws, each as its segments, the one that closes it among them.
fn parts(data: &PathData) -> Vec<Vec<Segment>> {
    let mut parts: Vec<Vec<Segment>> = Vec::new();
    let (mut start, mut at) = (Point::new(0.0, 0.0), Point::new(0.0, 0.0));
    let mut open = false;
    for verb in data.verbs() {
        let segment = match *verb {
            PathVerb::MoveTo(to) => {
                (start, at, open) = (to, to, false);
                continue;
            }
            PathVerb::LineTo(to) => Segment::new(at, to, at, to, false),
            PathVerb::QuadTo { ctrl, to } => Segment::new(at, ctrl, ctrl, to, true),
            PathVerb::CubicTo { ctrl1, ctrl2, to } => Segment::new(at, ctrl1, ctrl2, to, true),
            PathVerb::Close => Segment::new(at, start, at, start, false),
        };
        at = segment.to;
        if !open {
            parts.push(Vec::new());
            open = true;
        }
        parts
            .last_mut()
            .expect("a part is open once one of its segments is drawn")
            .push(segment);
    }
    parts
}

fn moved(data: &PathData, to: impl Fn(Point) -> Point) -> PathData {
    data.verbs()
        .iter()
        .fold(PathData::new(), |path, verb| match *verb {
            PathVerb::MoveTo(p) => path.move_to(to(p)),
            PathVerb::LineTo(p) => path.line_to(to(p)),
            PathVerb::QuadTo { ctrl, to: end } => path.quad_to(to(ctrl), to(end)),
            PathVerb::CubicTo {
                ctrl1,
                ctrl2,
                to: end,
            } => path.cubic_to(to(ctrl1), to(ctrl2), to(end)),
            PathVerb::Close => path.close(),
        })
}

/// Where each coordinate along one axis goes: an anchor onto the pixels, what lies between two in proportion, and what lies past the last as far as that one went.
struct Axis(Vec<(f32, f32)>);

impl Axis {
    /// An axis `length` long whose middle and `anchors` stand a whole number of pixels from its middle, so what mirrors across it still does, the middle where a stroke `stroke` pixels wide covers whole ones.
    fn new(mut anchors: Vec<f32>, length: f32, stroke: f32, density: f32) -> Self {
        let middle = length / 2.0;
        // One too near the middle would be drawn onto the same pixel as it.
        anchors.retain(|at| (at - middle).abs() * density > stroke / 4.0);
        anchors.push(middle);
        let half = stroke / 2.0;
        let stood = (middle * density - half + NOISE).round() + half;
        anchors.sort_by(f32::total_cmp);
        Self(
            anchors
                .into_iter()
                .map(|at| {
                    let away = at - middle;
                    let whole = (away.abs() * density + NOISE).round().copysign(away);
                    (at, (stood + whole) / density)
                })
                .collect(),
        )
    }

    fn at(&self, at: f32) -> f32 {
        let after = self.0.partition_point(|(anchor, _)| *anchor <= at);
        let shift = |(anchor, stood): (f32, f32)| at + stood - anchor;
        match (after.checked_sub(1).map(|i| self.0[i]), self.0.get(after)) {
            (Some(below), Some(above)) => {
                let along = (at - below.0) / (above.0 - below.0);
                below.1 + (above.1 - below.1) * along
            }
            (Some(last), None) => shift(last),
            (None, Some(first)) => shift(*first),
            (None, None) => at,
        }
    }
}

#[cfg(all(test, feature = "dynamic-svg"))]
#[path = "grid.test.rs"]
mod tests;

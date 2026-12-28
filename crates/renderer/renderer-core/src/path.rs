//! [`PathData`]: vector geometry as a verb list, with a lazily computed bounding box.

use geometry_core::{Point, Rect};
use xxhash_rust::xxh3::Xxh3;

use crate::FillRule;

/// How many straight runs [`PathData::contains`] follows a curve as.
const CURVE_STEPS: u32 = 16;

#[derive(Debug, Clone, PartialEq)]
/// One step of a path: a move, a line, a curve, or the close that returns to the subpath's start.
pub enum PathVerb {
    /// Starts a new subpath at the point.
    MoveTo(Point),
    /// A straight line from the current point to the point.
    LineTo(Point),
    /// A quadratic curve from the current point to `to`, bent towards `ctrl`.
    QuadTo {
        /// The control point the curve is bent towards.
        ctrl: Point,
        /// Where the curve ends.
        to: Point,
    },
    /// A cubic curve from the current point to `to`, bent towards `ctrl1` and `ctrl2`.
    CubicTo {
        /// The control point nearest the start.
        ctrl1: Point,
        /// The control point nearest the end.
        ctrl2: Point,
        /// Where the curve ends.
        to: Point,
    },
    /// Ends the subpath with a straight line back to where it started.
    Close,
}

#[derive(Debug, Clone)]
/// Vector geometry as a verb list, with a content-addressed id and a lazily computed bounding box.
pub struct PathData {
    pub(crate) verbs: Vec<PathVerb>,
    // OnceLock is both Send and Sync, required for Arc<PathData>: Send when crossing thread boundaries.
    bounds_cache: std::sync::OnceLock<Option<Rect>>,
    id_cache: std::sync::OnceLock<u64>,
}

// Equal when the verbs match, ignoring the lazily filled caches.
impl PartialEq for PathData {
    fn eq(&self, other: &Self) -> bool {
        self.verbs == other.verbs
    }
}

impl Default for PathData {
    fn default() -> Self {
        Self {
            verbs: Vec::new(),
            bounds_cache: std::sync::OnceLock::new(),
            id_cache: std::sync::OnceLock::new(),
        }
    }
}

impl PathData {
    /// An empty path.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn from_verbs(verbs: Vec<PathVerb>) -> Self {
        Self {
            verbs,
            ..Self::default()
        }
    }

    /// A hash of the verbs: equal geometry has equal ids in every library and build, so it can key a cache shared between a host and its guests.
    pub fn id(&self) -> u64 {
        *self.id_cache.get_or_init(|| {
            let mut hasher = Xxh3::new();
            for verb in &self.verbs {
                match verb {
                    PathVerb::MoveTo(p) => hash_points(&mut hasher, 0, &[*p]),
                    PathVerb::LineTo(p) => hash_points(&mut hasher, 1, &[*p]),
                    PathVerb::QuadTo { ctrl, to } => hash_points(&mut hasher, 2, &[*ctrl, *to]),
                    PathVerb::CubicTo { ctrl1, ctrl2, to } => {
                        hash_points(&mut hasher, 3, &[*ctrl1, *ctrl2, *to])
                    }
                    PathVerb::Close => hash_points(&mut hasher, 4, &[]),
                }
            }
            hasher.digest()
        })
    }

    fn invalidate_caches(&mut self) {
        self.bounds_cache = std::sync::OnceLock::new();
        self.id_cache = std::sync::OnceLock::new();
    }

    /// The verbs in drawing order.
    pub fn verbs(&self) -> &[PathVerb] {
        &self.verbs
    }

    /// Appends a move to `p`, starting a new subpath.
    pub fn move_to(mut self, p: Point) -> Self {
        self.verbs.push(PathVerb::MoveTo(p));
        self.invalidate_caches();
        self
    }

    /// Appends a straight line to `p`.
    pub fn line_to(mut self, p: Point) -> Self {
        self.verbs.push(PathVerb::LineTo(p));
        self.invalidate_caches();
        self
    }

    /// Appends a quadratic curve to `to`, bent towards `ctrl`.
    pub fn quad_to(mut self, ctrl: Point, to: Point) -> Self {
        self.verbs.push(PathVerb::QuadTo { ctrl, to });
        self.invalidate_caches();
        self
    }

    /// Appends a cubic curve to `to`, bent towards `ctrl1` and `ctrl2`.
    pub fn cubic_to(mut self, ctrl1: Point, ctrl2: Point, to: Point) -> Self {
        self.verbs.push(PathVerb::CubicTo { ctrl1, ctrl2, to });
        self.invalidate_caches();
        self
    }

    /// Appends the close of the current subpath.
    pub fn close(mut self) -> Self {
        self.verbs.push(PathVerb::Close);
        self.invalidate_caches();
        self
    }

    /// Re-fits every point by `p' = p * s + (dx, dy)` (uniform scale + translation), returning a new path.
    ///
    /// Baking transforms points into path coordinates (not a matrix) so lyon never facets curves; this applies the runtime letterbox fit the same way, keeping the baked path equivalent to the dynamic one.
    pub fn refit(&self, s: f32, dx: f32, dy: f32) -> Self {
        self.refit_xy(s, s, dx, dy)
    }

    /// Non-uniform variant of `refit`: `p' = (p.x * sx + dx, p.y * sy + dy)`. `object-fit: fill` uses `sx != sy` to stretch the path to the box (distorting the aspect ratio).
    pub fn refit_xy(&self, sx: f32, sy: f32, dx: f32, dy: f32) -> Self {
        let map = |p: Point| Point::new(p.x * sx + dx, p.y * sy + dy);
        let mut out = Self::new();
        for verb in &self.verbs {
            out = match verb {
                PathVerb::MoveTo(p) => out.move_to(map(*p)),
                PathVerb::LineTo(p) => out.line_to(map(*p)),
                PathVerb::QuadTo { ctrl, to } => out.quad_to(map(*ctrl), map(*to)),
                PathVerb::CubicTo { ctrl1, ctrl2, to } => {
                    out.cubic_to(map(*ctrl1), map(*ctrl2), map(*to))
                }
                PathVerb::Close => out.close(),
            };
        }
        out
    }

    /// The path drawn in `view_box` coordinates, scaled uniformly to the largest size that fits `into` and centered there: a view box's `xMidYMid meet`. A view box with no area leaves nothing to scale from and returns the path unchanged.
    pub fn fitted(&self, view_box: Rect, into: Rect) -> Self {
        if view_box.width <= 0.0 || view_box.height <= 0.0 {
            return self.clone();
        }
        let scale = (into.width / view_box.width).min(into.height / view_box.height);
        let dx = into.x + (into.width - view_box.width * scale) / 2.0 - view_box.x * scale;
        let dy = into.y + (into.height - view_box.height * scale) / 2.0 - view_box.y * scale;
        self.refit(scale, dx, dy)
    }

    /// A closed polygon through `points` (first point is the start; the path is closed back to it).
    pub fn polygon(points: &[Point]) -> Self {
        let mut path = Self::new();
        let Some((first, rest)) = points.split_first() else {
            return path;
        };
        path = path.move_to(*first);
        for p in rest {
            path = path.line_to(*p);
        }
        path.close()
    }

    /// Whether filling the path under `rule` covers `point`. A subpath left open is filled as if closed, as every renderer fills it; curves are followed as short straight runs, so a point within a fraction of a pixel of a curve may land on either side.
    pub fn contains(&self, point: Point, rule: FillRule) -> bool {
        let mut winding = 0i32;
        let mut cross = |from: Point, to: Point| {
            if (from.y <= point.y) == (to.y <= point.y) {
                return;
            }
            let x = from.x + (point.y - from.y) / (to.y - from.y) * (to.x - from.x);
            if x > point.x {
                winding += if to.y > from.y { 1 } else { -1 };
            }
        };
        let mut start = Point::new(0.0, 0.0);
        let mut at = start;
        for verb in &self.verbs {
            match *verb {
                PathVerb::MoveTo(to) => {
                    cross(at, start);
                    start = to;
                    at = to;
                }
                PathVerb::LineTo(to) => {
                    cross(at, to);
                    at = to;
                }
                PathVerb::QuadTo { ctrl, to } => {
                    let from = at;
                    for step in 1..=CURVE_STEPS {
                        let t = step as f32 / CURVE_STEPS as f32;
                        let u = 1.0 - t;
                        let next = Point::new(
                            u * u * from.x + 2.0 * u * t * ctrl.x + t * t * to.x,
                            u * u * from.y + 2.0 * u * t * ctrl.y + t * t * to.y,
                        );
                        cross(at, next);
                        at = next;
                    }
                }
                PathVerb::CubicTo { ctrl1, ctrl2, to } => {
                    let from = at;
                    for step in 1..=CURVE_STEPS {
                        let t = step as f32 / CURVE_STEPS as f32;
                        let u = 1.0 - t;
                        let point_at = |p0: f32, p1: f32, p2: f32, p3: f32| {
                            u * u * u * p0
                                + 3.0 * u * u * t * p1
                                + 3.0 * u * t * t * p2
                                + t * t * t * p3
                        };
                        let next = Point::new(
                            point_at(from.x, ctrl1.x, ctrl2.x, to.x),
                            point_at(from.y, ctrl1.y, ctrl2.y, to.y),
                        );
                        cross(at, next);
                        at = next;
                    }
                }
                PathVerb::Close => {
                    cross(at, start);
                    at = start;
                }
            }
        }
        cross(at, start);
        match rule {
            FillRule::Winding => winding != 0,
            FillRule::EvenOdd => winding % 2 != 0,
        }
    }

    /// Whether a stroke of the path has anywhere to join: two segments that meet, or a curve, which is stroked as many.
    pub(crate) fn turns(&self) -> bool {
        let drawn = |verb: &PathVerb| !matches!(verb, PathVerb::MoveTo(_));
        let meet = |pair: &[PathVerb]| drawn(&pair[0]) && drawn(&pair[1]);
        let curved = |verb| matches!(verb, &PathVerb::QuadTo { .. } | &PathVerb::CubicTo { .. });
        self.verbs.windows(2).any(meet) || self.verbs.iter().any(curved)
    }

    /// The box around every point the path visits or is bent towards, `None` when it has no geometry. A curve counts by its control points, so the box can be larger than the curve it holds.
    pub fn bounds(&self) -> Option<Rect> {
        *self.bounds_cache.get_or_init(|| {
            let mut min_x = f32::INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            let mut has_geometry = false;

            for verb in &self.verbs {
                match verb {
                    PathVerb::MoveTo(p) | PathVerb::LineTo(p) => {
                        min_x = min_x.min(p.x);
                        min_y = min_y.min(p.y);
                        max_x = max_x.max(p.x);
                        max_y = max_y.max(p.y);
                        has_geometry = true;
                    }
                    PathVerb::QuadTo { ctrl, to } => {
                        // Bézier curves are bounded by their control polygon (convex hull property).
                        for p in &[ctrl, to] {
                            min_x = min_x.min(p.x);
                            min_y = min_y.min(p.y);
                            max_x = max_x.max(p.x);
                            max_y = max_y.max(p.y);
                        }
                        has_geometry = true;
                    }
                    PathVerb::CubicTo { ctrl1, ctrl2, to } => {
                        for p in &[ctrl1, ctrl2, to] {
                            min_x = min_x.min(p.x);
                            min_y = min_y.min(p.y);
                            max_x = max_x.max(p.x);
                            max_y = max_y.max(p.y);
                        }
                        has_geometry = true;
                    }
                    PathVerb::Close => {}
                }
            }

            if has_geometry {
                Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
            } else {
                None
            }
        })
    }
}

fn hash_points(hasher: &mut Xxh3, tag: u8, points: &[Point]) {
    hasher.update(&[tag]);
    for p in points {
        hasher.update(&canonical_bits(p.x).to_le_bytes());
        hasher.update(&canonical_bits(p.y).to_le_bytes());
    }
}

fn canonical_bits(value: f32) -> u32 {
    if value == 0.0 { 0 } else { value.to_bits() }
}

#[cfg(test)]
#[path = "path.test.rs"]
mod tests;

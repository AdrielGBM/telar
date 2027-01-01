//! Boxes, borders, lines and paths, in the characters a terminal has for them.

use geometry_core::{Point, Rect};
use renderer_core::{
    Border, BorderKind, Color, FillRule, PathData, PathStyle, PathVerb, RectStyle, Stroke,
};

use super::geom::{cell_center, mapped, sample};
use super::{CellRect, Painter};
use crate::cell::{Attrs, Grapheme};

/// Which way a border line leaves a cell. A cell's set of directions is what picks its character, so corners, edges, junctions and a one-cell-wide box all fall out of the same table.
mod side {
    pub const UP: u8 = 1 << 0;
    pub const DOWN: u8 = 1 << 1;
    pub const LEFT: u8 = 1 << 2;
    pub const RIGHT: u8 = 1 << 3;
}

/// The box-drawing characters for one weight of line. Unicode has no rounded heavy corners, so the heavy set uses square ones and a rounded heavy border simply reads as square.
struct BoxChars {
    horizontal: char,
    vertical: char,
    top_left: char,
    top_right: char,
    bottom_left: char,
    bottom_right: char,
    tee_down: char,
    tee_up: char,
    tee_right: char,
    tee_left: char,
    cross: char,
}

const LIGHT: BoxChars = BoxChars {
    horizontal: '─',
    vertical: '│',
    top_left: '┌',
    top_right: '┐',
    bottom_left: '└',
    bottom_right: '┘',
    tee_down: '┬',
    tee_up: '┴',
    tee_right: '├',
    tee_left: '┤',
    cross: '┼',
};

const ROUND: BoxChars = BoxChars {
    horizontal: '─',
    vertical: '│',
    top_left: '╭',
    top_right: '╮',
    bottom_left: '╰',
    bottom_right: '╯',
    tee_down: '┬',
    tee_up: '┴',
    tee_right: '├',
    tee_left: '┤',
    cross: '┼',
};

const HEAVY: BoxChars = BoxChars {
    horizontal: '━',
    vertical: '┃',
    top_left: '┏',
    top_right: '┓',
    bottom_left: '┗',
    bottom_right: '┛',
    tee_down: '┳',
    tee_up: '┻',
    tee_right: '┣',
    tee_left: '┫',
    cross: '╋',
};

impl BoxChars {
    fn of(self_mask: u8, chars: &BoxChars) -> Option<char> {
        use side::*;
        Some(match self_mask {
            m if m == RIGHT | DOWN => chars.top_left,
            m if m == LEFT | DOWN => chars.top_right,
            m if m == RIGHT | UP => chars.bottom_left,
            m if m == LEFT | UP => chars.bottom_right,
            m if m == LEFT | RIGHT | DOWN => chars.tee_down,
            m if m == LEFT | RIGHT | UP => chars.tee_up,
            m if m == UP | DOWN | RIGHT => chars.tee_right,
            m if m == UP | DOWN | LEFT => chars.tee_left,
            m if m == UP | DOWN | LEFT | RIGHT => chars.cross,
            m if m & (LEFT | RIGHT) != 0 && m & (UP | DOWN) == 0 => chars.horizontal,
            m if m & (UP | DOWN) != 0 && m & (LEFT | RIGHT) == 0 => chars.vertical,
            _ => return None,
        })
    }
}

/// Whether a cell center falls inside a rounded rectangle, which is how a fill decides whether it claims a corner cell.
///
/// A terminal has no sub-cell coverage, so a corner is not softened: a cell is in the shape or it is not, and the question is asked at its center — the same point the gradient sampler already asks for a cell's color. Under about a cell of radius this changes nothing, which is why a square box and a lightly rounded one still fill identically; a pill or a circle is where it starts to tell, and where a fill that ignored the radius drew a plain rectangle.
fn in_rounded_rect(p: Point, r: Rect, radius: renderer_core::BorderRadius, scale: f32) -> bool {
    if p.x < r.x || p.x > r.x + r.width || p.y < r.y || p.y > r.y + r.height {
        return false;
    }
    // No radius may exceed half the shorter side, or opposite corners would overlap and the shape would fold through itself.
    let limit = r.width.min(r.height) / 2.0;
    let corner = |v: f32| (v * scale).clamp(0.0, limit);
    let (tl, tr, br, bl) = (
        corner(radius.top_left),
        corner(radius.top_right),
        corner(radius.bottom_right),
        corner(radius.bottom_left),
    );
    let inside = |cx: f32, cy: f32, rad: f32| (p.x - cx).hypot(p.y - cy) <= rad;
    if p.x < r.x + tl && p.y < r.y + tl {
        return inside(r.x + tl, r.y + tl, tl);
    }
    if p.x > r.x + r.width - tr && p.y < r.y + tr {
        return inside(r.x + r.width - tr, r.y + tr, tr);
    }
    if p.x > r.x + r.width - br && p.y > r.y + r.height - br {
        return inside(r.x + r.width - br, r.y + r.height - br, br);
    }
    if p.x < r.x + bl && p.y > r.y + r.height - bl {
        return inside(r.x + bl, r.y + r.height - bl, bl);
    }
    true
}

impl Painter<'_> {
    pub(crate) fn rect(&mut self, rect: Rect, style: &RectStyle) {
        let cells = self.cells_of(rect);
        if cells.is_empty() {
            self.hairline(rect, style);
            return;
        }
        // The shadow is dropped rather than approximated. A terminal has no sub-cell falloff, so the only thing to draw is a hard band of color offset from the box — which reads as a second box.
        if let Some(fill) = &style.fill {
            let paint = mapped(fill, self.grid_matrix());
            let shape = (!style.radius.is_zero())
                .then(|| renderer_core::transform_clip_rect(self.grid_matrix(), rect));
            for row in cells.row0..cells.row1 {
                for col in cells.col0..cells.col1 {
                    let p = cell_center(col, row, self.cell);
                    if let Some(shape) = shape
                        && !in_rounded_rect(p, shape, style.radius, self.scale())
                    {
                        continue;
                    }
                    self.fill_cell(col, row, sample(&paint, p.x, p.y));
                }
            }
        }
        if let Some(border) = style.border.filter(Border::paints) {
            let paint = mapped(&border.paint, self.grid_matrix());
            if !self.mark(cells, style, &paint) {
                self.border(cells, &border, &paint, style.radius);
            }
        }
    }

    /// A bordered box with no room inside it is a mark, not a frame. Returns whether it drew one.
    ///
    /// A checkbox, a radio and a switch's knob are each a box a cell or two across. Framing one leaves nothing between the frame and itself — the border characters *are* the entire control, and `+|` is what a two-column box with four borders comes to. A terminal has characters for exactly this, and which one is right falls out of the box's own style rather than out of knowing what widget it belongs to: a radius of half its shorter side is a circle and anything less is a square, and a fill is what makes it "on".
    fn mark(&mut self, cells: CellRect, style: &RectStyle, paint: &renderer_core::Paint) -> bool {
        if cells.rows() > 1 || cells.cols() > 2 {
            return false;
        }
        // The pill test, as every rasterizer asks it: a radius of half the shorter side is a circle. Asking it of the cell instead made a checkbox's small corner rounding read as round, so a checkbox and a radio drew the same glyph.
        let shorter =
            (cells.cols() as f32 * self.cell.width()).min(cells.rows() as f32 * self.cell.height());
        let round = style.radius.top_left * self.scale() * 2.0 >= shorter;
        let glyph = if round { '\u{25cb}' } else { '\u{25a1}' };
        // Always the outline, never a filled variant: the fill was already laid into this cell's background by `rect`, so "on" reads the way it does on every other backend — by the color behind the mark — and a fill that merely gives the control a surface is not mistaken for one that means checked.
        let p = cell_center(cells.col0, cells.row0, self.cell);
        let color = sample(paint, p.x, p.y);
        self.put_glyph(
            cells.col0,
            cells.row0,
            Grapheme::from(glyph),
            color,
            Attrs::NONE,
        );
        true
    }

    fn border(
        &mut self,
        cells: CellRect,
        border: &Border,
        paint: &renderer_core::Paint,
        radius: renderer_core::BorderRadius,
    ) {
        let widths = border.widths;
        if cells.rows() == 1 && widths[2] > 0.0 && widths[1] <= 0.0 && widths[3] <= 0.0 {
            self.underline(cells, paint);
            return;
        }
        // A border's weight is categorical here: a hairline and a two-pixel rule are both one cell of line, so the only distinction a terminal can carry is light versus heavy. The keyboard's ring is heavy however thin it is, so it is told from the frame it takes the place of without its color.
        let thickest = widths.iter().copied().fold(0.0f32, f32::max) * self.scale();
        let heavy = border.kind == BorderKind::FocusRing || thickest >= self.cell.width() * 0.5;
        let chars = if heavy {
            &HEAVY
        } else if radius.is_zero() {
            &LIGHT
        } else {
            &ROUND
        };

        let mut mask = vec![0u8; cells.cols() as usize * cells.rows() as usize];
        let idx = |col: i32, row: i32| {
            (row - cells.row0) as usize * cells.cols() as usize + (col - cells.col0) as usize
        };
        let last_col = cells.col1 - 1;
        let last_row = cells.row1 - 1;

        let horizontal = |mask: &mut Vec<u8>, row: i32| {
            for col in cells.col0..cells.col1 {
                let mut m = 0;
                if col > cells.col0 || cells.col0 == last_col {
                    m |= side::LEFT;
                }
                if col < last_col || cells.col0 == last_col {
                    m |= side::RIGHT;
                }
                mask[idx(col, row)] |= m;
            }
        };
        // A box one row tall has no row to put a rule on that is not also its content's row. Drawing one there gives `+--text--+`, a frame struck through the very thing it frames — so a single-row box keeps its uprights and drops its rules, which is what `| text |` is.
        let single_row = last_row == cells.row0;
        if widths[0] > 0.0 && !single_row {
            horizontal(&mut mask, cells.row0);
        }
        if widths[2] > 0.0 && !single_row {
            horizontal(&mut mask, last_row);
        }

        let vertical = |mask: &mut Vec<u8>, col: i32| {
            for row in cells.row0..cells.row1 {
                let mut m = 0;
                if row > cells.row0 || cells.row0 == last_row {
                    m |= side::UP;
                }
                if row < last_row || cells.row0 == last_row {
                    m |= side::DOWN;
                }
                mask[idx(col, row)] |= m;
            }
        };
        if widths[3] > 0.0 {
            vertical(&mut mask, cells.col0);
        }
        if widths[1] > 0.0 && last_col != cells.col0 {
            vertical(&mut mask, last_col);
        } else if widths[1] > 0.0 {
            vertical(&mut mask, cells.col0);
        }

        for row in cells.row0..cells.row1 {
            for col in cells.col0..cells.col1 {
                let Some(ch) = BoxChars::of(mask[idx(col, row)], chars) else {
                    continue;
                };
                let p = cell_center(col, row, self.cell);
                let color = sample(paint, p.x, p.y);
                self.put_glyph(col, row, Grapheme::from(ch), color, Attrs::NONE);
            }
        }
    }

    /// The rule under a box one row tall, which has no row below its content to stand on: a line under each of its cells, and under the text in them whether it is drawn before or after.
    fn underline(&mut self, cells: CellRect, paint: &renderer_core::Paint) {
        for col in cells.col0..cells.col1 {
            let p = cell_center(col, cells.row0, self.cell);
            let color = sample(paint, p.x, p.y);
            self.rule_under(col, cells.row0, color);
        }
    }

    pub(crate) fn line(&mut self, p1: Point, p2: Point, style: &Stroke) {
        let paint = mapped(&style.paint, self.grid_matrix());
        let t = self.grid_matrix();
        let a = t.apply(p1);
        let b = t.apply(p2);
        let color = sample(&paint, (a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
        let within = Drawn::over([a, b].iter(), self.cell.width(), self.cell.height());
        self.stroke_segment(within.place(a), within.place(b), color, Run::of(style));
    }

    /// One straight run, walked in cells. The character says which way the run is heading, which is as much direction as a cell can carry.
    fn stroke_segment(&mut self, from: (i32, i32), to: (i32, i32), color: Color, run: Run) {
        let (dc, dr) = (to.0 - from.0, to.1 - from.1);
        let ch = run.char(dc, dr);
        for (col, row) in cells_between(from, to) {
            if !self.clipped_in(col, row) {
                continue;
            }
            self.put_glyph(col, row, Grapheme::from(ch), color, Attrs::NONE);
        }
    }

    pub(crate) fn path(&mut self, data: &PathData, style: &PathStyle) {
        let t = self.grid_matrix();
        let mut polygons: Vec<Vec<Point>> = Vec::new();
        flatten(data, &t, self.scale(), &mut polygons);
        if polygons.is_empty() {
            return;
        }
        if let Some(fill) = &style.fill {
            let paint = mapped(fill, self.grid_matrix());
            self.fill_polygons(&polygons, &paint, style.fill_rule);
        }
        if let Some(stroke) = &style.stroke {
            let paint = mapped(&stroke.paint, self.grid_matrix());
            let (width, height) = (self.cell.width(), self.cell.height());
            let within = Drawn::over(polygons.iter().flatten(), width, height);
            if stroke.dash.is_none() && within.is_an_icon() {
                self.dot_strokes(&polygons, &paint);
                return;
            }
            let run = Run::of(stroke);
            for polygon in &polygons {
                for pair in polygon.windows(2) {
                    let mid =
                        Point::new((pair[0].x + pair[1].x) * 0.5, (pair[0].y + pair[1].y) * 0.5);
                    let color = sample(&paint, mid.x, mid.y);
                    let (from, to) = (within.place(pair[0]), within.place(pair[1]));
                    self.stroke_segment(from, to, color, run);
                }
            }
        }
    }

    /// The strokes of an icon in the dots a cell is divided into, two across and four down, each joining those the strokes before it put in the same cell.
    fn dot_strokes(&mut self, polygons: &[Vec<Point>], paint: &renderer_core::Paint) {
        let (across, down) = (self.cell.width() / 2.0, self.cell.height() / 4.0);
        let within = Drawn::over(polygons.iter().flatten(), across, down);
        for pair in polygons.iter().flat_map(|polygon| polygon.windows(2)) {
            let (a, b) = (pair[0], pair[1]);
            let color = sample(paint, (a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
            for (x, y) in cells_between(within.place(a), within.place(b)) {
                let (col, row) = (x.div_euclid(2), y.div_euclid(4));
                if !self.clipped_in(col, row) {
                    continue;
                }
                let dot = DOTS[y.rem_euclid(4) as usize][x.rem_euclid(2) as usize];
                let dots = self.dots_at(col, row) | dot;
                let glyph = char::from_u32(NO_DOTS + u32::from(dots)).expect("a pattern of dots");
                self.put_glyph(col, row, Grapheme::from(glyph), color, Attrs::NONE);
            }
        }
    }

    /// The dots already in a cell, none where it holds anything else.
    fn dots_at(&self, col: i32, row: i32) -> u8 {
        let cell = match (u16::try_from(col), u16::try_from(row)) {
            (Ok(col), Ok(row)) => self.buf.get(col, row),
            _ => None,
        };
        let glyph = cell.and_then(|cell| cell.glyph.as_str().chars().next());
        glyph
            .and_then(|glyph| u8::try_from(u32::from(glyph).checked_sub(NO_DOTS)?).ok())
            .unwrap_or(0)
    }

    /// Scanline fill at cell resolution: a cell belongs to the shape when the shape covers its center.
    fn fill_polygons(
        &mut self,
        polygons: &[Vec<Point>],
        paint: &renderer_core::Paint,
        rule: FillRule,
    ) {
        let mut min = Point::new(f32::INFINITY, f32::INFINITY);
        let mut max = Point::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
        for polygon in polygons {
            for p in polygon {
                min = Point::new(min.x.min(p.x), min.y.min(p.y));
                max = Point::new(max.x.max(p.x), max.y.max(p.y));
            }
        }
        if !min.x.is_finite() || !max.x.is_finite() {
            return;
        }
        let bounds = self.cells_of_window(Rect::new(
            min.x,
            min.y,
            (max.x - min.x).max(0.0),
            (max.y - min.y).max(0.0),
        ));
        let mut crossings: Vec<(f32, i32)> = Vec::new();
        for row in bounds.row0..bounds.row1 {
            let y = cell_center(0, row, self.cell).y;
            crossings.clear();
            for polygon in polygons {
                for pair in polygon.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    if (a.y <= y) == (b.y <= y) {
                        continue;
                    }
                    let k = (y - a.y) / (b.y - a.y);
                    crossings.push((a.x + (b.x - a.x) * k, if b.y > a.y { 1 } else { -1 }));
                }
            }
            if crossings.is_empty() {
                continue;
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            for col in bounds.col0..bounds.col1 {
                let x = cell_center(col, 0, self.cell).x;
                let inside = match rule {
                    FillRule::EvenOdd => {
                        crossings.iter().filter(|(cx, _)| *cx <= x).count() % 2 == 1
                    }
                    FillRule::Winding => {
                        crossings
                            .iter()
                            .filter(|(cx, _)| *cx <= x)
                            .map(|(_, dir)| *dir)
                            .sum::<i32>()
                            != 0
                    }
                };
                if !inside || !self.clipped_in(col, row) {
                    continue;
                }
                let p = cell_center(col, row, self.cell);
                let color = sample(paint, p.x, p.y);
                self.blend_bg(col, row, color);
            }
        }
    }

    /// Cells for a rect already in window space — the path pipeline maps its own points, so it must not be mapped a second time.
    fn cells_of_window(&self, rect: Rect) -> CellRect {
        CellRect::of(rect, self.cell).intersect(CellRect {
            col0: 0,
            row0: 0,
            col1: self.buf.cols() as i32,
            row1: self.buf.rows() as i32,
        })
    }
}

/// Flattens a path's curves into polylines in window space. The tolerance is a fraction of a cell, since a curve smoother than one cell is indistinguishable from a straight line here.
fn flatten(
    data: &PathData,
    transform: &geometry_core::Transform,
    scale: f32,
    out: &mut Vec<Vec<Point>>,
) {
    let steps_for = |len: f32| ((len * scale / 4.0).ceil() as usize).clamp(1, 24);
    let mut current: Vec<Point> = Vec::new();
    let mut start = Point::new(0.0, 0.0);
    let mut at = start;
    for verb in data.verbs() {
        match verb {
            PathVerb::MoveTo(p) => {
                if current.len() > 1 {
                    out.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
                start = *p;
                at = *p;
                current.push(transform.apply(*p));
            }
            PathVerb::LineTo(p) => {
                at = *p;
                current.push(transform.apply(*p));
            }
            PathVerb::QuadTo { ctrl, to } => {
                let n = steps_for(
                    (ctrl.x - at.x).hypot(ctrl.y - at.y) + (to.x - ctrl.x).hypot(to.y - ctrl.y),
                );
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    current.push(transform.apply(quad(at, *ctrl, *to, t)));
                }
                at = *to;
            }
            PathVerb::CubicTo { ctrl1, ctrl2, to } => {
                let n = steps_for(
                    (ctrl1.x - at.x).hypot(ctrl1.y - at.y)
                        + (ctrl2.x - ctrl1.x).hypot(ctrl2.y - ctrl1.y)
                        + (to.x - ctrl2.x).hypot(to.y - ctrl2.y),
                );
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    current.push(transform.apply(cubic(at, *ctrl1, *ctrl2, *to, t)));
                }
                at = *to;
            }
            PathVerb::Close => {
                current.push(transform.apply(start));
                at = start;
                if current.len() > 1 {
                    out.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
                current.push(transform.apply(start));
            }
        }
    }
    if current.len() > 1 {
        out.push(current);
    }
}

fn quad(a: Point, c: Point, b: Point, t: f32) -> Point {
    let u = 1.0 - t;
    Point::new(
        u * u * a.x + 2.0 * u * t * c.x + t * t * b.x,
        u * u * a.y + 2.0 * u * t * c.y + t * t * b.y,
    )
}

fn cubic(a: Point, c1: Point, c2: Point, b: Point, t: f32) -> Point {
    let u = 1.0 - t;
    let (u2, t2) = (u * u, t * t);
    Point::new(
        u2 * u * a.x + 3.0 * u2 * t * c1.x + 3.0 * u * t2 * c2.x + t2 * t * b.x,
        u2 * u * a.y + 3.0 * u2 * t * c1.y + 3.0 * u * t2 * c2.y + t2 * t * b.y,
    )
}

/// The character of the cell none of whose dots is drawn, the first of the 256 patterns.
const NO_DOTS: u32 = 0x2800;
/// What each dot of a cell adds to that character, by its row and its column.
const DOTS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// The cells of a straight run between two of them, both included.
fn cells_between(from: (i32, i32), to: (i32, i32)) -> impl Iterator<Item = (i32, i32)> {
    let (dc, dr) = (to.0 - from.0, to.1 - from.1);
    let steps = dc.abs().max(dr.abs());
    (0..=steps).map(move |i| {
        let k = i as f32 / steps.max(1) as f32;
        (
            from.0 + (dc as f32 * k).round() as i32,
            from.1 + (dr as f32 * k).round() as i32,
        )
    })
}

/// Where a drawing falls on a grid of steps `across` by `down`: the steps it begins in and those it ends in, along each axis.
struct Drawn {
    across: f32,
    down: f32,
    first: (i32, i32),
    last: (i32, i32),
}

impl Drawn {
    fn over<'a>(points: impl Iterator<Item = &'a Point>, across: f32, down: f32) -> Self {
        let mut from = Point::new(f32::INFINITY, f32::INFINITY);
        let mut to = Point::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
        for point in points {
            from = Point::new(from.x.min(point.x), from.y.min(point.y));
            to = Point::new(to.x.max(point.x), to.y.max(point.y));
        }
        let first = (step_of(from.x, across), step_of(from.y, down));
        let last = |to: f32, step: f32, first: i32| ((to / step).ceil() as i32 - 1).max(first);
        Self {
            across,
            down,
            first,
            last: (last(to.x, across, first.0), last(to.y, down, first.1)),
        }
    }

    /// The step `point` is in. One where the drawing ends and a step begins stays in the step before, so nothing is drawn past the box a drawing fills; the edges of a box itself are rounded instead ([`CellRect::of`]).
    fn place(&self, point: Point) -> (i32, i32) {
        (
            step_of(point.x, self.across).min(self.last.0),
            step_of(point.y, self.down).min(self.last.1),
        )
    }

    /// Whether it takes so few cells that the characters for a line's heading would tell no icon from another.
    fn is_an_icon(&self) -> bool {
        const COLS: i32 = 4;
        const ROWS: i32 = 2;
        self.last.0 - self.first.0 < COLS && self.last.1 - self.first.1 < ROWS
    }
}

fn step_of(at: f32, step: f32) -> i32 {
    (at / step).floor() as i32
}

/// The character for a run heading `(dc, dr)` cells. A run within 30° of an axis reads as that axis; the rest are the two diagonals.
/// How a stroke reads in cells. A cell is far coarser than any dash pattern, so a dashed stroke is drawn in the dashed line characters rather than cut into dashes: dotted when it draws less than it skips, dashed otherwise. Unicode has no dashed diagonals, so a slanted run stays solid.
#[derive(Clone, Copy)]
enum Run {
    Solid,
    Dashed,
    Dotted,
}

impl Run {
    fn of(stroke: &Stroke) -> Self {
        let Some(dash) = stroke.dash else {
            return Run::Solid;
        };
        let drawn: f32 = dash.lengths().iter().step_by(2).sum();
        if drawn * 2.0 < dash.period() {
            Run::Dotted
        } else {
            Run::Dashed
        }
    }

    fn char(self, dc: i32, dr: i32) -> char {
        let (horizontal, vertical) = match self {
            Run::Solid => ('─', '│'),
            Run::Dashed => ('╌', '╎'),
            Run::Dotted => ('┈', '┊'),
        };
        match (dc.abs(), dr.abs()) {
            (0, 0) => '·',
            (c, r) if r * 2 <= c => horizontal,
            (c, r) if c * 2 <= r => vertical,
            _ if (dc > 0) == (dr > 0) => '╲',
            _ => '╱',
        }
    }
}

impl Painter<'_> {
    /// A rect thinner than a cell, drawn as the line it is.
    ///
    /// Rounding both edges to the same column is the right answer for a box — it is what makes neighbors tile — but it erases everything a UI draws at hairline width: a text caret, a one-pixel divider, a separator between rows. Those are not boxes that happen to be small; they are lines, and a terminal has characters for lines.
    fn hairline(&mut self, rect: Rect, style: &RectStyle) {
        let Some(fill) = &style.fill else {
            return;
        };
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let mapped_rect = renderer_core::transform_clip_rect(self.grid_matrix(), rect);
        let full = CellRect::of(mapped_rect, self.cell);
        // One cell in whichever axis collapsed, keeping the other as it laid out.
        let cells = CellRect {
            col0: full.col0,
            row0: full.row0,
            col1: full.col1.max(full.col0 + 1),
            row1: full.row1.max(full.row0 + 1),
        };
        let glyph = match (full.cols() == 0, full.rows() == 0) {
            (true, true) => '·',
            (true, false) => '│',
            (false, true) => '─',
            (false, false) => return,
        };
        let paint = mapped(fill, self.grid_matrix());
        for row in cells.row0..cells.row1 {
            for col in cells.col0..cells.col1 {
                if !self.clipped_in(col, row) {
                    continue;
                }
                let p = cell_center(col, row, self.cell);
                let color = sample(&paint, p.x, p.y);
                self.put_glyph(col, row, Grapheme::from(glyph), color, Attrs::NONE);
            }
        }
    }
}

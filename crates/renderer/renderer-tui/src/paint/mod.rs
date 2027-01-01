//! Reading a composed frame of draw commands into a cell grid.

mod geom;
mod image;
mod shape;
mod text;

use geometry_core::{CellSize, Rect, Transform};
use renderer_core::{Color, Destination, DrawCommand, DrawState};

pub use geom::CellRect;

use crate::buffer::CellBuffer;
use crate::cell::Attrs;
use crate::color::Rgb;
use crate::metrics::CellMetrics;
use crate::wrap::WrappedLine;

/// How much of a cell a fill has to claim before the glyph beneath it is gone.
///
/// Strictly more than half, so the paint has to contribute more to the cell than whatever was under it. That leaves a scrim — half-alpha by definition — dimming the page it covers instead of erasing it, which is the one case where seeing through is the whole point.
const FILL_HIDES_GLYPH_ABOVE: f32 = 0.5;

/// Paints a command list into a cell grid, in whatever a terminal can express of it.
pub struct Painter<'a> {
    pub(crate) buf: &'a mut CellBuffer,
    pub(crate) cell: CellSize,
    pub(crate) metrics: CellMetrics,
    state: DrawState,
    /// The composed opacity of the enclosing layers. Always non-empty; `1.0` at the bottom.
    opacity: Vec<f32>,
    /// What the terminal can hold, which decides how far an alpha can be trusted. See [`crate::ColorDepth::compress_alpha`].
    pub(crate) depth: crate::ColorDepth,
    /// Reused across every paragraph in a frame, so wrapping allocates once per process rather than per text.
    pub(crate) lines: Vec<WrappedLine>,
    // The link each open element puts its glyphs in, innermost last; `0` for none.
    links: Vec<u16>,
}

impl<'a> Painter<'a> {
    /// A painter that draws into `buf` at `cell` logical pixels per cell, quantizing to `depth`.
    pub fn new(buf: &'a mut CellBuffer, cell: CellSize, depth: crate::ColorDepth) -> Self {
        Self {
            buf,
            cell,
            metrics: CellMetrics::new(cell),
            state: DrawState::new(),
            opacity: vec![1.0],
            depth,
            lines: Vec::new(),
            links: Vec::new(),
        }
    }

    /// Draws `commands` in order, compositing each over what is already in the grid.
    pub fn paint(&mut self, commands: &[DrawCommand]) {
        // A mask source is never shown, and a terminal has no alpha to show its content through: the content is drawn whole and the source not at all.
        let mut in_source = 0usize;
        for command in commands {
            if in_source > 0 {
                match command {
                    DrawCommand::PushLayer { .. } => in_source += 1,
                    DrawCommand::PopLayer => in_source -= 1,
                    _ => {}
                }
                continue;
            }
            if let DrawCommand::PushLayer {
                mask: renderer_core::LayerMask::Source,
                ..
            } = command
            {
                in_source = 1;
                continue;
            }
            self.one(command);
        }
    }

    fn one(&mut self, command: &DrawCommand) {
        match command {
            DrawCommand::PushMatrix { transform } => self.state.push_matrix(*transform),
            DrawCommand::PopMatrix => self.state.pop_matrix(),
            DrawCommand::PushClip { rect, .. } => {
                // The radius is dropped: a cell is either inside the clip or outside it, and there is no sub-cell coverage in which a rounded corner could mean anything.
                let mapped = renderer_core::transform_clip_rect(self.grid_matrix(), *rect);
                self.state.push_clip(mapped);
            }
            DrawCommand::PopClip => {
                self.state.pop_clip();
            }
            DrawCommand::PushLayer { opacity, .. } => {
                // `backdrop_blur` and `blend` have no terminal expression and are dropped rather than approximated: a wrong blur or blend reads as a rendering fault, an absent one as a plainer surface.
                let composed = self.alpha() * opacity.clamp(0.0, 1.0);
                self.opacity.push(composed);
            }
            DrawCommand::PopLayer => {
                if self.opacity.len() > 1 {
                    self.opacity.pop();
                }
            }
            DrawCommand::Rect { rect, style } => self.rect(*rect, style),
            DrawCommand::Text {
                text,
                spans,
                rect,
                style,
            } => self.text(text, spans.as_deref(), *rect, style),
            DrawCommand::Line { p1, p2, style } => self.line(*p1, *p2, style),
            DrawCommand::Path { data, style } => self.path(data, style),
            // A tile or a nine-slice is drawn stretched: a cell is a few source pixels at best, and a pattern repeating inside one reads as noise rather than as a texture.
            DrawCommand::Image {
                data, rect, raster, ..
            } => self.image(data, *rect, *raster),
            // Structure, for a backend whose output is a document. The commands inside are already where they belong; all a terminal takes from it is which glyphs an external link covers, which it marks with OSC 8.
            DrawCommand::PushElement { element } => {
                let link = match element
                    .semantics
                    .role
                    .link()
                    .and_then(|link| link.destination.as_ref())
                {
                    Some(Destination::External(uri)) => self.buf.link_id(uri.as_str()),
                    _ => self.link(),
                };
                self.links.push(link);
            }
            DrawCommand::PopElement => {
                self.links.pop();
            }
            DrawCommand::PushSurface { .. } | DrawCommand::PopSurface => {}
        }
    }

    /// The cumulative matrix with its translation put on the cell grid.
    ///
    /// The last line of defense for the invariant the layout grid sets up: a box that is a whole number of cells only *stays* one if whatever moves it is a whole number of cells too. Snapped sizes cover what layout builds and a snapped scroll offset covers the wheel, but a matrix can come from anywhere — an easing transition, a drag, a transform an app wrote by hand — and half a cell of translation reintroduces exactly the position-dependent rounding the rest of this exists to remove.
    ///
    /// The translation only. Scale and rotation change what a cell *means* rather than where it is, and a terminal has no answer for either that rounding could improve.
    pub(crate) fn grid_matrix(&self) -> Transform {
        let grid = geometry_core::LayoutGrid::from(self.cell);
        let m = self.state.cumulative_matrix;
        Transform {
            e: grid.snap_pos_x(m.e),
            f: grid.snap_pos_y(m.f),
            ..m
        }
    }

    pub(crate) fn scale(&self) -> f32 {
        self.state.cumulative_matrix.scale()
    }

    fn link(&self) -> u16 {
        self.links.last().copied().unwrap_or(0)
    }

    pub(crate) fn alpha(&self) -> f32 {
        *self.opacity.last().unwrap_or(&1.0)
    }

    /// The cells a logical rect covers, cut to the active clip and to the buffer.
    pub(crate) fn cells_of(&self, rect: Rect) -> CellRect {
        let mapped = renderer_core::transform_clip_rect(self.grid_matrix(), rect);
        let mut r = CellRect::of(mapped, self.cell);
        if let Some(clip) = self.state.current_clip() {
            r = r.intersect(CellRect::of(clip, self.cell));
        }
        r.intersect(CellRect {
            col0: 0,
            row0: 0,
            col1: self.buf.cols() as i32,
            row1: self.buf.rows() as i32,
        })
    }

    /// Whether a cell is inside the active clip. Used by painters that walk cells one at a time rather than by rectangle — a path scanline, a line.
    pub(crate) fn clipped_in(&self, col: i32, row: i32) -> bool {
        let Some(clip) = self.state.current_clip() else {
            return col >= 0
                && row >= 0
                && col < self.buf.cols() as i32
                && row < self.buf.rows() as i32;
        };
        let c = CellRect::of(clip, self.cell).intersect(CellRect {
            col0: 0,
            row0: 0,
            col1: self.buf.cols() as i32,
            row1: self.buf.rows() as i32,
        });
        col >= c.col0 && col < c.col1 && row >= c.row0 && row < c.row1
    }

    /// Composites `color` into a cell's background, faded by the enclosing layers.
    /// A fill covering one whole cell: the background blends, and the glyph under it goes if the paint is solid enough that any other backend would have hidden it.
    ///
    /// A raster backend needs no such rule — an opaque fill covers the pixels a letter was drawn from, a translucent one blends with them. A cell holds one glyph and has no partial coverage, so painting a panel over a paragraph left the paragraph legible *through* it, and a modal, a menu and a tooltip each read as though the page behind were still in front.
    pub(crate) fn fill_cell(&mut self, col: i32, row: i32, color: Color) {
        let color = self.faded(color);
        if color.a <= 0.0 {
            return;
        }
        let (Ok(c), Ok(r)) = (u16::try_from(col), u16::try_from(row)) else {
            return;
        };
        let Some(cell) = self.buf.get_mut(c, r) else {
            return;
        };
        cell.bg = cell.bg.under(color);
        if color.a > FILL_HIDES_GLYPH_ABOVE {
            let bg = cell.bg;
            // Through `put` rather than by assigning the glyph: clearing the head of a double-width grapheme has to clear its tail as well, or the tail outlives it as an orphan the diff will never revisit.
            self.buf
                .put(c, r, crate::cell::Grapheme::SPACE, bg, Attrs::NONE);
        }
    }

    pub(crate) fn blend_bg(&mut self, col: i32, row: i32, color: Color) {
        let color = self.faded(color);
        if color.a <= 0.0 {
            return;
        }
        let (Ok(col), Ok(row)) = (u16::try_from(col), u16::try_from(row)) else {
            return;
        };
        if let Some(cell) = self.buf.get_mut(col, row) {
            cell.bg = cell.bg.under(color);
        }
    }

    /// Draws a line under a cell: of `color` where it is blank, and of its text's own where it holds any, since a cell has one color for both.
    pub(crate) fn rule_under(&mut self, col: i32, row: i32, color: Color) {
        let (Ok(c), Ok(r)) = (u16::try_from(col), u16::try_from(row)) else {
            return;
        };
        match self.buf.get_mut(c, r) {
            Some(cell) if cell.glyph != crate::cell::Grapheme::SPACE => {
                cell.attrs = cell.attrs | Attrs::UNDERLINE;
            }
            _ => {
                self.put_glyph(
                    col,
                    row,
                    crate::cell::Grapheme::SPACE,
                    color,
                    Attrs::UNDERLINE,
                );
            }
        }
    }

    /// Writes a glyph, taking its foreground from `color` and leaving the background as it is, and the line under the cell where a rule drew one on it while it was blank.
    pub(crate) fn put_glyph(
        &mut self,
        col: i32,
        row: i32,
        glyph: crate::cell::Grapheme,
        color: Color,
        attrs: Attrs,
    ) -> u16 {
        let color = self.faded(color);
        let (Ok(c), Ok(r)) = (u16::try_from(col), u16::try_from(row)) else {
            return 1;
        };
        let under = self.buf.get(c, r);
        let bg = under.map(|cell| cell.bg).unwrap_or(Rgb::BLACK);
        let ruled = under.is_some_and(|cell| {
            cell.glyph == crate::cell::Grapheme::SPACE && cell.attrs.contains(Attrs::UNDERLINE)
        });
        let attrs = match ruled {
            true => attrs | Attrs::UNDERLINE,
            false => attrs,
        };
        let width = self.buf.put(c, r, glyph, bg.under(color), attrs);
        let link = self.link();
        if let Some(cell) = self.buf.get_mut(c, r) {
            cell.link = link;
        }
        width
    }

    /// A color as this surface will actually show it: the enclosing layers applied, then the palette's own floor. Both are alpha, and both have to be settled before anything blends — see [`ColorDepth::compress_alpha`].
    fn faded(&self, color: Color) -> Color {
        let layered = color.a * self.alpha();
        let shown = self.depth.compress_alpha(layered);
        if shown == color.a {
            color
        } else {
            color.with_alpha(shown)
        }
    }
}

#[cfg(test)]
#[path = "paint.test.rs"]
mod tests;

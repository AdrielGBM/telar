//! The clip and matrix stacks a backend carries while replaying commands.

use geometry_core::{Point, Rect, Transform};

use crate::DrawCommand;

/// Maps clip rect `r` (in the currently-active transform's local space) to window space — the axis-aligned bounds of its four mapped corners. Widgets emit clip rects in their own local space, but the renderer clips in window space, so a clip must be mapped through the active cumulative matrix (scroll/layout translations) to compose correctly.
pub fn transform_clip_rect(m: Transform, r: Rect) -> Rect {
    let corners = [
        Point::new(r.x, r.y),
        Point::new(r.x + r.width, r.y),
        Point::new(r.x, r.y + r.height),
        Point::new(r.x + r.width, r.y + r.height),
    ];
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for Point { x, y } in corners.map(|corner| m.apply(corner)) {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    Rect {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
}

/// What a frame is drawn on, in the units its commands are in, which are `scale` device pixels each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// How wide it is.
    pub width: f32,
    /// How tall it is.
    pub height: f32,
    /// How many device pixels a unit takes.
    pub scale: f32,
}

impl Surface {
    /// The whole device pixels `rect` touches that are on the surface, `None` when there are none: a clip cuts by whole pixels, so this is what one shows.
    pub fn pixels_under(self, rect: Rect) -> Option<Rect> {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return None;
        }
        let down = |at: f32| (at * self.scale).floor() / self.scale;
        let up = |at: f32| (at * self.scale).ceil() / self.scale;
        let (x, y) = (down(rect.x).max(0.0), down(rect.y).max(0.0));
        let right = up(rect.x + rect.width).min(self.width);
        let bottom = up(rect.y + rect.height).min(self.height);
        (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
    }
}

/// Flat draw state tracking clips and transforms. Note: `PushLayer` and `PopLayer` commands are intentionally not tracked here; layers are managed outside this struct by the caller.
pub struct DrawState {
    surface: Option<Surface>,
    clip_stack: Vec<Rect>,
    transform_stack: Vec<Transform>,
    /// The product of every matrix pushed and not yet popped, identity when none is.
    pub cumulative_matrix: Transform,
}

impl DrawState {
    /// A state with no clip and an identity matrix, over no surface: its clips are kept exactly as they are pushed.
    pub fn new() -> Self {
        Self {
            surface: None,
            clip_stack: Vec::with_capacity(16),
            transform_stack: Vec::with_capacity(16),
            cumulative_matrix: Transform::IDENTITY,
        }
    }

    /// Pushes `rect` as a clip, intersected with whatever is already clipping, and returns the effective scissor: over a surface, the whole pixels of it the clip shows.
    ///
    /// A child clip that does *not* meet its parent clips away to nothing, and that case is worth spelling out because getting it wrong is invisible in every test that does not scroll: `intersect` answers `None` for two rects that do not overlap, and falling back to `rect` there hands the child its **own** box as the scissor — outside everything that contains it. A widget that emits a clip of its own (an image does, for a `Cover` overflow or a corner radius) therefore escaped the scroll area it lived in the moment it scrolled out of view: it went on being drawn at its true position, outside the panel, sliding as the content scrolled, and only looked right once its own box fell back inside the viewport. Nothing *without* a clip of its own could show the bug, which is why the text and boxes beside it in the same list were always clipped correctly.
    #[inline]
    pub fn push_clip(&mut self, rect: Rect) -> Rect {
        // At the parent's origin rather than the child's: an empty clip has no position worth keeping, and a backend that cannot express one — wgpu rejects an empty scissor, so it rounds up to 1×1 — then draws that pixel somewhere it was already allowed to, instead of leaving a stray dot outside the panel.
        let shown = match self.surface {
            Some(surface) => surface.pixels_under(rect),
            None => Some(rect),
        };
        let effective = match self.clip_stack.last() {
            Some(&current) => shown
                .and_then(|rect| current.intersect(rect))
                .unwrap_or_else(|| Rect::new(current.x, current.y, 0.0, 0.0)),
            None => shown.unwrap_or_default(),
        };
        self.clip_stack.push(effective);
        effective
    }

    /// Pops the innermost clip and returns the clip now in force, `None` when none remains.
    #[inline]
    pub fn pop_clip(&mut self) -> Option<Rect> {
        self.clip_stack.pop();
        self.clip_stack.last().copied()
    }

    /// The effective clip in force, `None` when no clip is pushed.
    #[inline]
    pub fn current_clip(&self) -> Option<Rect> {
        self.clip_stack.last().copied()
    }

    /// Composes `transform` onto the current matrix until the matching [`pop_matrix`](Self::pop_matrix).
    #[inline]
    pub fn push_matrix(&mut self, transform: Transform) {
        self.transform_stack.push(self.cumulative_matrix);
        // Compose cumulative ∘ transform: `a.then(b)` yields `b ∘ a`, so `transform.then(cumulative)` maps a local point through `transform` first, then the accumulated parent chain.
        self.cumulative_matrix = transform.then(self.cumulative_matrix);
    }

    /// Restores the matrix from before the matching [`push_matrix`](Self::push_matrix); does nothing when none is pushed.
    #[inline]
    pub fn pop_matrix(&mut self) {
        if let Some(prev) = self.transform_stack.pop() {
            self.cumulative_matrix = prev;
        }
    }

    /// Maps the point `(x, y)` through the current matrix.
    #[inline]
    pub fn apply_point(&self, x: f32, y: f32) -> (f32, f32) {
        let p = self.cumulative_matrix.apply(Point::new(x, y));
        (p.x, p.y)
    }

    /// Drops every clip and matrix, back to the state of a new frame, drawn over `surface`.
    pub fn reset(&mut self, surface: Option<Surface>) {
        self.surface = surface;
        self.clip_stack.clear();
        self.transform_stack.clear();
        self.cumulative_matrix = Transform::IDENTITY;
    }
}

impl Default for DrawState {
    fn default() -> Self {
        Self::new()
    }
}

/// Iterates `cmds` calling `f(cmd, cumulative_matrix)` for every command. PushMatrix/PopMatrix update the matrix before the callback; all other commands see the matrix that was active when they were emitted.
pub fn for_each_with_matrix<F>(cmds: &[DrawCommand], mut f: F)
where
    F: FnMut(&DrawCommand, Transform),
{
    let mut state = DrawState::new();
    for cmd in cmds {
        match cmd {
            DrawCommand::PushMatrix { transform } => state.push_matrix(*transform),
            DrawCommand::PopMatrix => state.pop_matrix(),
            _ => {}
        }
        f(cmd, state.cumulative_matrix);
    }
}

#[cfg(test)]
#[path = "draw_state.test.rs"]
mod tests;

//! The terminal as a window.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use platform_core::Window;

/// The terminal's size and redraw state, shared with whatever holds a clone of the window.
struct Inner {
    cols: AtomicU32,
    rows: AtomicU32,
    cell_width: f32,
    cell_height: f32,
    redraw: AtomicBool,
}

/// A terminal, presented as a window whose size is expressed in the logical pixels layout works in.
///
/// The exchange rate is the cell size the renderer was built with: an 80×24 terminal at the default 8×16 is a 640×384 window. Nothing above this learns that a cell exists, which is what lets the same widget tree lay out here and on a desktop.
#[derive(Clone)]
pub struct TuiWindow {
    inner: Arc<Inner>,
}

impl TuiWindow {
    /// A window of `cols` by `rows` cells, each standing for `cell_width` by `cell_height` logical pixels.
    pub fn new(cols: u16, rows: u16, cell_width: f32, cell_height: f32) -> Self {
        Self {
            inner: Arc::new(Inner {
                cols: AtomicU32::new(cols as u32),
                rows: AtomicU32::new(rows as u32),
                cell_width,
                cell_height,
                redraw: AtomicBool::new(true),
            }),
        }
    }

    /// Resizes to `cols` by `rows` cells and asks for a redraw.
    pub fn set_grid(&self, cols: u16, rows: u16) {
        self.inner.cols.store(cols as u32, Ordering::Relaxed);
        self.inner.rows.store(rows as u32, Ordering::Relaxed);
        self.inner.redraw.store(true, Ordering::Relaxed);
    }

    /// The size in cells, as `(columns, rows)`.
    pub fn grid(&self) -> (u16, u16) {
        (
            self.inner.cols.load(Ordering::Relaxed) as u16,
            self.inner.rows.load(Ordering::Relaxed) as u16,
        )
    }

    /// The logical pixels one cell stands for, as `(width, height)`.
    pub fn cell(&self) -> (f32, f32) {
        (self.inner.cell_width, self.inner.cell_height)
    }

    /// Whether a redraw was asked for since this was last called, clearing the request.
    pub fn take_redraw_request(&self) -> bool {
        self.inner.redraw.swap(false, Ordering::Relaxed)
    }
}

impl Window for TuiWindow {
    fn redraw_waker(&self) -> Option<std::sync::Arc<dyn Fn() + Send + Sync>> {
        Some(platform_core::window_waker(self))
    }

    fn width(&self) -> u32 {
        (self.inner.cols.load(Ordering::Relaxed) as f32 * self.inner.cell_width).round() as u32
    }

    fn height(&self) -> u32 {
        (self.inner.rows.load(Ordering::Relaxed) as f32 * self.inner.cell_height).round() as u32
    }

    fn request_redraw(&self) {
        self.inner.redraw.store(true, Ordering::Relaxed);
    }

    fn now(&self) -> std::time::Instant {
        std::time::Instant::now()
    }

    fn wall_now(&self) -> std::time::SystemTime {
        std::time::SystemTime::now()
    }

    /// One, always. A cell is the smallest thing a terminal can address, and the window already reports its size in the units layout uses — there is no second grid underneath to scale into.
    fn scale_factor(&self) -> f64 {
        1.0
    }

    fn set_title(&self, title: &str) {
        use std::io::Write;
        let mut out = std::io::stdout();
        let _ = out.write_all(title_sequence(title).as_bytes());
        let _ = out.flush();
    }
}

/// The escape that names the terminal's window `title`. OSC 0 rather than OSC 2: it sets the icon name too, which is the tab label in terminals that tell the two apart, and one that understands neither ignores the sequence rather than printing it.
pub(crate) fn title_sequence(title: &str) -> String {
    // A control character in the title would end the sequence early and run the rest as terminal input.
    let printable: String = title.chars().filter(|c| !c.is_control()).collect();
    format!("\x1b]0;{printable}\x07")
}

#[cfg(test)]
#[path = "window.test.rs"]
mod tests;

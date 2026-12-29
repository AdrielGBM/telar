//! The arithmetic every resize drag in the catalog shares: the size a drag took hold of, how far the pointer has traveled since the press, and where the drag shuts what it resizes.

use telar::{Binding, OwnerCell, Point, Reactive, Rect, Size, drag_start, untrack};

/// How far from a corner where two resizing edges meet a press still takes hold of both, along each edge, so a corner is easier to catch than the edges either side of it.
pub(crate) const CORNER_REACH: f32 = 12.0;

#[derive(Clone, Copy)]
pub(crate) struct Grab {
    pub(crate) from: Size,
    /// Where the drag was pressed, in the coordinates of [`rect`](Self::rect).
    pub(crate) origin: Point,
    /// Where the handle was laid out when the drag took hold.
    pub(crate) rect: Rect,
}

impl Grab {
    pub(crate) fn travel(&self, pointer: Point) -> (f32, f32) {
        (pointer.x - self.origin.x, pointer.y - self.origin.y)
    }
}

/// The grab a resize drag holds from its first report to its end. It is latched rather than measured on every move because the handle, and the size it was measured against, move under the gesture.
#[derive(Clone, Copy)]
pub(crate) struct Latch(OwnerCell<Option<Grab>>);

impl Latch {
    pub(crate) fn new() -> Self {
        Self(OwnerCell::new(None))
    }

    /// The grab of the drag reporting `local` inside a handle laid out at `rect`, and where the pointer is in the coordinates `rect` is in. The first report takes hold from `from()` and the press point, which a drag past its threshold reports apart from the pointer.
    pub(crate) fn hold(
        &self,
        rect: Rect,
        local: (f32, f32),
        from: impl FnOnce() -> Size,
    ) -> (Grab, Point) {
        let pointer = Point::new(rect.x + local.0, rect.y + local.1);
        let grab = self.0.get().unwrap_or_else(|| {
            let (x, y) = drag_start().map_or(local, |start| start.at);
            let held = Grab {
                from: from(),
                origin: Point::new(rect.x + x, rect.y + y),
                rect,
            };
            self.0.update(|grab| *grab = Some(held));
            held
        });
        (grab, pointer)
    }

    pub(crate) fn release(&self) {
        self.0.update(|grab| *grab = None);
    }
}

/// What shuts as the edge resizing it is taken past halfway from its least open size down to what stays of it shut, and opens again as the edge comes back: a pane of a split, or content whose [`resize_handle`](crate::resize_handle) folds it.
#[derive(Clone, Copy)]
pub(crate) struct Folding {
    collapsed: Binding<bool>,
    /// How much of it stays while it is shut.
    collapsed_size: Reactive<f32>,
    before: OwnerCell<Option<bool>>,
}

impl Folding {
    pub(crate) fn new(collapsed: Binding<bool>, collapsed_size: Reactive<f32>) -> Self {
        Self {
            collapsed,
            collapsed_size,
            before: OwnerCell::new(None),
        }
    }

    /// Whether a drag to `raw` shuts what opens at `least` or more.
    pub(crate) fn shuts(&self, raw: f32, least: f32) -> bool {
        let stays = untrack(|| self.collapsed_size());
        least > stays && raw < (least + stays) / 2.0
    }

    /// How much of it stays while it is shut, read reactively.
    pub(crate) fn collapsed_size(&self) -> f32 {
        self.collapsed_size.get().max(0.0)
    }

    /// Whether it is shut, read reactively.
    pub(crate) fn is_shut(&self) -> bool {
        self.collapsed.get()
    }

    /// [`is_shut`](Self::is_shut) without subscribing the caller.
    pub(crate) fn is_shut_now(&self) -> bool {
        self.collapsed.peek()
    }

    pub(crate) fn open(&self) {
        self.collapsed.set_if_changed(false);
    }

    pub(crate) fn shut(&self) {
        self.collapsed.set_if_changed(true);
    }

    pub(crate) fn toggle(&self) {
        self.collapsed.set(!self.collapsed.peek());
    }

    /// Remembers whether it was shut as a drag takes hold, for [`cancelled`](Self::cancelled).
    pub(crate) fn took_hold(&self) {
        let shut = self.collapsed.peek();
        self.before.update(|before| *before = Some(shut));
    }

    pub(crate) fn let_go(&self) {
        self.before.update(|before| *before = None);
    }

    /// Puts it back as it was when the drag being called off took hold.
    pub(crate) fn cancelled(&self) {
        if let Some(was) = self.before.get() {
            self.let_go();
            self.collapsed.set_if_changed(was);
        }
    }
}

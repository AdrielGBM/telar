//! Keeps the control that holds the keyboard in view while the views it scrolls in lose room around it, as they do when the on-screen keyboard comes up, the device turns or the window is made smaller.

use std::cell::RefCell;

use geometry_core::{Insets, Rect};
use platform_core::FocusId;

use crate::focus;
use crate::scroll_area::ScrollViewport;

/// How far past an edge of the view a box may reach and still be in view, so that layout rounding does not decide it.
const PAST_EDGE: f32 = 0.5;

/// A view the focused control scrolls in, as it was last laid out.
#[derive(Clone)]
struct Laid {
    viewport: ScrollViewport,
    view: Rect,
    margin: Insets,
}

impl Laid {
    /// The part of the content it shows, in the content's own coordinates, as far as it is scrolled now.
    fn shown(&self) -> Rect {
        let (x, y) = self.viewport.peek_offset();
        Rect::new(
            x + self.margin.left,
            y + self.margin.top,
            (self.view.width - self.margin.left - self.margin.right).max(0.0),
            (self.view.height - self.margin.top - self.margin.bottom).max(0.0),
        )
    }

    fn shows(&self, held: Rect) -> bool {
        let shown = self.shown();
        held.x >= shown.x - PAST_EDGE
            && held.y >= shown.y - PAST_EDGE
            && held.x + held.width <= shown.x + shown.width + PAST_EDGE
            && held.y + held.height <= shown.y + shown.height + PAST_EDGE
    }

    fn holds(&self, held: Rect) -> bool {
        let shown = self.shown();
        held.width <= shown.width && held.height <= shown.height
    }

    fn is_same_view_as(&self, before: &Self) -> bool {
        self.viewport.area() == before.viewport.area() && before.viewport.is_alive()
    }

    fn has_less_room_than(&self, before: &Self) -> bool {
        let (now, before) = (self.shown(), before.shown());
        now.width < before.width - PAST_EDGE || now.height < before.height - PAST_EDGE
    }

    /// `held`, a part of its content, where the content around the view is laid out.
    fn around(&self, held: Rect) -> Rect {
        let (x, y) = self.viewport.peek_offset();
        Rect::new(
            self.view.x + held.x - x,
            self.view.y + held.y - y,
            held.width,
            held.height,
        )
    }
}

/// The focused control and every view it scrolls in, nearest first.
#[derive(Clone)]
struct Held {
    id: FocusId,
    control: Rect,
    views: Vec<Laid>,
}

impl Held {
    /// Read reactively: whoever reads it runs again as focus moves and as the control or a view around it is laid out elsewhere.
    fn read() -> Option<Self> {
        let id = focus::current()?;
        let node = focus::use_node_of(id)?;
        let control = match focus::words_of(id) {
            Some(words) => words,
            None => layout_reactive::layout_signal(node)?.get(),
        };
        let views = crate::scroll_viewports_of(node)
            .into_iter()
            .map(|viewport| Laid {
                view: viewport.rect().get(),
                margin: viewport.arrival_margin(),
                viewport,
            })
            .collect();
        Some(Self { id, control, views })
    }

    fn caret(&self) -> Option<Rect> {
        let caret = focus::caret_in(self.id)?;
        Some(Rect::new(
            self.control.x + caret.x,
            self.control.y + caret.y,
            caret.width,
            caret.height,
        ))
    }

    /// What has to stay in view: the control, or only its caret where a view is too small for the whole of it.
    fn part(&self) -> Option<Rect> {
        match self.views.iter().all(|view| view.holds(self.control)) {
            true => Some(self.control),
            false => self.caret(),
        }
    }

    fn is_shown(&self) -> bool {
        let Some(mut held) = self.part() else {
            return false;
        };
        self.views.iter().all(|view| {
            let shows = view.shows(held);
            held = view.around(held);
            shows
        })
    }

    fn lost_room_since(&self, before: &Self) -> bool {
        self.id == before.id
            && self.views.len() == before.views.len()
            && self
                .views
                .iter()
                .zip(&before.views)
                .all(|(now, before)| now.is_same_view_as(before))
            && self
                .views
                .iter()
                .zip(&before.views)
                .any(|(now, before)| now.has_less_room_than(before))
    }

    fn bring_into_view(&self) {
        let Some(mut held) = self.part() else {
            return;
        };
        for view in &self.views {
            view.viewport.reveal_rect(held, 0.0);
            held = view.around(held);
        }
    }
}

/// Follows the focused control for as long as the surface lives, and scrolls it back into view each time the room around it shrinks over it. A control the person had scrolled out of view stays where they left it.
pub(crate) fn follow() {
    let last: RefCell<Option<Held>> = RefCell::new(None);
    reactive_core::effect(move || {
        let now = Held::read();
        let before = last.replace(now.clone());
        let (Some(now), Some(before)) = (now, before) else {
            return;
        };
        let covered = reactive_core::untrack(|| {
            now.lost_room_since(&before) && before.is_shown() && !now.is_shown()
        });
        if covered {
            reactive_core::after_settle(move || reactive_core::untrack(|| now.bring_into_view()));
        }
    });
}

#[cfg(test)]
#[path = "focus_in_view.test.rs"]
mod tests;

//! Who is looking at the application, put together from what the window system says of each of its windows.

use std::collections::HashMap;
use std::hash::Hash;

use platform_core::AppAttention;
use winit::event::WindowEvent;

#[derive(Default)]
struct Seen {
    is_focused: bool,
    is_covered: bool,
    is_minimized: bool,
}

/// What each window of the process was last said to be. Asked once per turn of the loop, after its events: the window that loses the keyboard to another of the same application hears of it first.
pub(crate) struct AttentionTracker<Id> {
    windows: HashMap<Id, Seen>,
    /// Whether any window was told of its focus yet: until then nothing says nobody is there.
    has_heard: bool,
    settled: AppAttention,
}

impl<Id> Default for AttentionTracker<Id> {
    fn default() -> Self {
        Self {
            windows: HashMap::new(),
            has_heard: false,
            settled: AppAttention::Focused,
        }
    }
}

impl<Id: Eq + Hash> AttentionTracker<Id> {
    pub(crate) fn hear(&mut self, window: Id, event: &WindowEvent) {
        let seen = self.windows.entry(window).or_default();
        match event {
            WindowEvent::Focused(is_focused) => {
                seen.is_focused = *is_focused;
                self.has_heard = true;
            }
            WindowEvent::Occluded(is_covered) => seen.is_covered = *is_covered,
            // A minimized window is one of no size, where the window system does not call it covered.
            WindowEvent::Resized(size) => seen.is_minimized = size.width == 0 || size.height == 0,
            _ => {}
        }
    }

    pub(crate) fn forget(&mut self, window: &Id) {
        self.windows.remove(window);
    }

    /// Who looks at the application as of the last turn that ended.
    pub(crate) fn settled(&self) -> AppAttention {
        self.settled
    }

    /// Ends the turn, and answers who looks at the application now when that changed.
    pub(crate) fn settle(&mut self) -> Option<AppAttention> {
        let now = self.now();
        (std::mem::replace(&mut self.settled, now) != now).then_some(now)
    }

    fn now(&self) -> AppAttention {
        // Between one window and the next nothing is known, and an application on its way out is told of that instead.
        if self.windows.is_empty() {
            return self.settled;
        }
        let mut windows = self.windows.values();
        if windows
            .clone()
            .all(|seen| (seen.is_covered || seen.is_minimized) && !seen.is_focused)
        {
            return AppAttention::Hidden;
        }
        match !self.has_heard || windows.any(|seen| seen.is_focused) {
            true => AppAttention::Focused,
            false => AppAttention::Visible,
        }
    }
}

#[cfg(test)]
#[path = "attention.test.rs"]
mod tests;

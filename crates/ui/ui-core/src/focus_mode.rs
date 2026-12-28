//! How a tree takes the keyboard and lets it go.

use platform_core::{Event, Key, KeyPress, NamedKey, PointerButton};
use ui_tree::EventResult;

use crate::{commands, focus};

/// How a tree takes the keyboard and lets it go: a [`WindowRoot`](crate::WindowRoot) and a [`SurfaceCanvas`](crate::SurfaceCanvas) apply [`Standalone`](Self::Standalone), a [`NestedCanvas`](crate::NestedCanvas) [`Nested`](Self::Nested), to every event that reaches the tree past its overlays.
///
/// Both modes let the keyboard go when a primary press lands on nothing focusable: focus is only ever *taken*, by a press on a focusable or by Tab, so without this a field clicked away from keeps the caret, eats the keys and tells an application asking [`text_entry_focused`](crate::focus::text_entry_focused) that somebody is still typing.
///
/// Both also hand the surface's text selection ([`crate::text_selection`]) what the tree leaves: a primary press that lands on no selectable text lets it go, a finger's as it lifts where it landed, and a key nothing took may copy, stretch or widen it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusMode {
    /// The tree holds a keyboard of its own, as a window's does: Tab with nothing focused moves to the first focusable, or Shift+Tab to the last, unless the tree takes the key itself.
    Standalone,
    /// The tree is one focus stop of a tree around it, which carries the keyboard in and out through [`arrive`](crate::NestedCanvas::arrive) and [`tab`](crate::NestedCanvas::tab): Tab with nothing focused is the tree around's to move.
    Nested,
}

impl FocusMode {
    /// Hands `event` to the tree through `dispatch`, applying this mode's rules on the way: a key press the tree leaves runs the command bound to it, if any.
    pub(crate) fn dispatch(
        self,
        event: &Event,
        dispatch: impl FnOnce(&Event) -> EventResult,
    ) -> EventResult {
        focus::deliver(event, || {
            self.route(event, |event| match (dispatch(event), event) {
                (EventResult::Ignored, Event::KeyPressed(press)) if commands::answers(press) => {
                    EventResult::Handled
                }
                (answer, _) => answer,
            })
        })
    }

    fn route(self, event: &Event, dispatch: impl FnOnce(&Event) -> EventResult) -> EventResult {
        // Before the press goes down the tree, so whatever is pressed takes focus back on the way through and only a press with nothing focusable under it leaves the keyboard unheld.
        if let Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source,
            ..
        } = event
        {
            let at = (*x as f32, *y as f32);
            focus::blur_from_pointer(at.0, at.1);
            return crate::text_selection::pressing(source, at, || dispatch(event));
        }
        crate::text_selection::tap(event);
        match event {
            // Tab is answered by the box that holds focus, which leaves the first one: with nothing focused the key reaches nobody. Asked last, so a control that wants Tab for itself has already taken it.
            Event::KeyPressed(KeyPress {
                key: Key::Named(NamedKey::Tab),
                modifiers,
                ..
            }) if self == Self::Standalone && focus::current().is_none() => {
                if dispatch(event) != EventResult::Handled {
                    focus::step_toward(modifiers.is_shift);
                }
                EventResult::Handled
            }
            // Asked last, so the focused control answers a copy or a Shift+arrow of its own first.
            Event::KeyPressed(press) => match dispatch(event) {
                EventResult::Ignored => crate::text_selection::key(press),
                handled => handled,
            },
            _ => dispatch(event),
        }
    }
}

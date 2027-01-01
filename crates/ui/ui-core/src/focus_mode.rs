//! How a tree takes the keyboard and lets it go.

use platform_core::{Event, Key, KeyPress, NamedKey, PointerButton};
use ui_tree::EventResult;

use crate::commands::{self, PressOutcome, Telling};
use crate::focus;

/// How a tree takes the keyboard and lets it go: a [`WindowRoot`](crate::WindowRoot) and a [`SurfaceCanvas`](crate::SurfaceCanvas) apply [`Standalone`](Self::Standalone), a [`NestedCanvas`](crate::NestedCanvas) [`Nested`](Self::Nested), to every event that reaches the tree past its overlays, and a [`FixedLayer`](crate::FixedLayer), which stands over the page and is part of it, to what the pointer does on its own boxes ([`point`]).
///
/// Both modes let the keyboard go when a primary press lands on nothing focusable, a finger's as it lifts where it landed, so one that scrolls keeps it: focus is only ever *taken*, by a press on a focusable or by Tab, so without this a field clicked away from keeps the caret, eats the keys and tells an application asking [`text_entry_focused`](crate::focus::text_entry_focused) that somebody is still typing.
///
/// Both also hand the surface's text selection ([`crate::text_selection`]) what the tree leaves: a primary press that lands on no selectable text lets it go, a finger's as it lifts where it landed, and a key nothing took may copy, stretch or widen it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusMode {
    /// The tree holds a keyboard of its own, as a window's does: Tab moves focus on, or Shift+Tab back, unless what holds it takes the key itself, and to the first focusable, or the last, where nothing does.
    Standalone,
    /// The tree is one focus stop of a tree around it, which carries the keyboard in and out through [`arrive`](crate::NestedCanvas::arrive) and [`tab`](crate::NestedCanvas::tab): a Tab nothing takes is the tree around's to move.
    Nested,
}

impl FocusMode {
    /// Hands `event` to the tree through `dispatch`, applying this mode's rules on the way: a key press the tree leaves runs the command bound to it, if any.
    pub(crate) fn dispatch(
        self,
        event: &Event,
        dispatch: impl FnOnce(&Event) -> EventResult,
    ) -> EventResult {
        let telling = Telling::of(event);
        focus::deliver(event, || {
            self.route(event, &telling, |event| match (dispatch(event), event) {
                (EventResult::Ignored, Event::KeyPressed(press))
                    if commands::answers(press, &telling) =>
                {
                    EventResult::Handled
                }
                (EventResult::Handled, _) => {
                    telling.taken();
                    EventResult::Handled
                }
                (answer, _) => answer,
            })
        })
    }

    fn route(
        self,
        event: &Event,
        telling: &Telling,
        dispatch: impl FnOnce(&Event) -> EventResult,
    ) -> EventResult {
        match event {
            // Moved from here alone, so no control that takes the keyboard can hold it: one that wants Tab for itself has already taken it.
            Event::KeyPressed(KeyPress {
                key: Key::Named(NamedKey::Tab),
                modifiers,
                ..
            }) if self == Self::Standalone => {
                if dispatch(event) != EventResult::Handled {
                    telling.ended(|| PressOutcome::MovedFocus);
                    focus::step_toward(modifiers.is_shift);
                }
                EventResult::Handled
            }
            // Asked last, so the focused control answers a copy or a Shift+arrow of its own first.
            Event::KeyPressed(press) => match dispatch(event) {
                EventResult::Ignored => {
                    let answer = crate::text_selection::key(press);
                    if answer == EventResult::Handled {
                        telling.ended(|| PressOutcome::SelectedText);
                    }
                    answer
                }
                handled => handled,
            },
            _ => point(event, dispatch),
        }
    }
}

/// Hands `event` to what it lands on through `dispatch`. A primary press lets go of the keyboard and of the selected text where it lands on nothing that holds them, a finger's as it lifts where it landed.
pub(crate) fn point(event: &Event, dispatch: impl FnOnce(&Event) -> EventResult) -> EventResult {
    let Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source,
        ..
    } = event
    else {
        focus::follow_tap(event);
        crate::text_selection::tap(event);
        return dispatch(event);
    };
    let at = (*x as f32, *y as f32);
    // Before the press goes down the tree, so whatever is pressed takes focus back on the way through and only a press with nothing focusable under it leaves the keyboard unheld.
    focus::press_landed(source, at);
    crate::text_selection::pressing(source, at, || dispatch(event))
}

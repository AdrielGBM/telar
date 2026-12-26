//! A press away from what a layer holds: what it asks the layer to do, and the press itself, followed from where it lands until it is let go.

use platform_core::{Event, PointerButton, PointerSource, TAP_SLOP};

use crate::KeptHandler;

/// What a press on a dismissable overlay away from what it holds does. Escape and Back ask it to close whichever this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressAway {
    /// Asks it to close the moment the button goes down, as a menu does on every desktop, so one press shuts it wherever the hand goes next. Over a [modeless](crate::Modality::Modeless) overlay the press still reaches what it lands on, unless that is the control the overlay was opened from, whose own press closes it.
    DismissesOnPress,
    /// Asks it to close once a press that began away from what it holds is let go away from it too: a dialog, a drawer, a popover. A press slid onto what it holds is taken back, one that began inside and strayed out, as a selection dragged past a field's end does, closes nothing, and neither does a finger that scrolls. Over a [modeless](crate::Modality::Modeless) overlay the press still reaches what it lands on, as for [`DismissesOnPress`](Self::DismissesOnPress).
    DismissesOnRelease,
    /// Does nothing to the overlay, which stays until Escape, Back or what it holds closes it: a dialog that asks for an answer, whose backdrop holds the press, or a [modeless](crate::Modality::Modeless) panel, under which the press reaches the page.
    Holds,
}

/// A press that began away from what a layer holds, not let go yet.
#[derive(Clone, Copy)]
pub(crate) struct AwayPress {
    pub(crate) button: PointerButton,
    /// Where a finger landed: one that travels past the slop scrolls, where a mouse may wander before it is let go.
    finger_from: Option<(f32, f32)>,
}

impl AwayPress {
    /// The press `event` begins, by the primary button or the secondary one.
    pub(crate) fn begun_by(event: &Event) -> Option<Self> {
        let Event::PointerPressed {
            x,
            y,
            button: button @ (PointerButton::Primary | PointerButton::Secondary),
            source,
            ..
        } = event
        else {
            return None;
        };
        Some(Self {
            button: *button,
            finger_from: matches!(source, PointerSource::Touch { .. })
                .then_some((*x as f32, *y as f32)),
        })
    }

    /// Whether it is still a press with the pointer at `(x, y)`.
    pub(crate) fn holds_at(&self, (x, y): (f32, f32)) -> bool {
        self.finger_from
            .is_none_or(|(from_x, from_y)| (x - from_x).hypot(y - from_y) <= TAP_SLOP)
    }
}

/// What a box does for a press on it that nothing it holds takes.
pub(crate) struct AwayGesture {
    press_away: PressAway,
    dismiss: KeptHandler,
    press: Option<AwayPress>,
}

impl AwayGesture {
    pub(crate) fn new(press_away: PressAway, dismiss: KeptHandler) -> Self {
        Self {
            press_away,
            dismiss,
            press: None,
        }
    }

    /// Whether a press of `button` is one it answers.
    pub(crate) fn arms(&self, button: &PointerButton) -> bool {
        self.press_away != PressAway::Holds
            && matches!(button, PointerButton::Primary | PointerButton::Secondary)
    }

    /// `event` pressed the box away from what it holds. Answers whether the press is its.
    pub(crate) fn pressed(&mut self, event: &Event) -> bool {
        match (self.press_away, AwayPress::begun_by(event)) {
            (PressAway::DismissesOnPress, Some(_)) => {
                self.dismiss.run();
                true
            }
            (PressAway::DismissesOnRelease, press @ Some(_)) => {
                self.press = press;
                true
            }
            (PressAway::Holds, _) | (_, None) => false,
        }
    }

    pub(crate) fn moved(&mut self, at: (f32, f32)) {
        self.press = self.press.filter(|press| press.holds_at(at));
    }

    /// `button` was let go, `away` from what the box holds or not. Answers whether that ended a press of its.
    pub(crate) fn released(&mut self, button: &PointerButton, away: bool) -> bool {
        let ended = self.press.take_if(|press| press.button == *button);
        if ended.is_some() && away {
            self.dismiss.run();
        }
        ended.is_some()
    }

    pub(crate) fn cancel(&mut self) {
        self.press = None;
    }
}

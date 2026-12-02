//! [`ControlCardContext`]: the membership a [`control_card`](crate::control_card) gives the control it holds, through which the control tells the card what to draw and reads what the card says of it.

use telar::{FocusId, Membership, Reactive, RwSignal, Tone, on_cleanup, signal};

/// The membership a [`control_card`](crate::control_card) gives the control it holds: a [`radio`](crate::radio), a [`checkbox`](crate::checkbox) or a [`switch`](crate::switch), which finds it with [`use_membership`](telar::use_membership) as it builds.
///
/// - **Held.** The control says whether it is chosen, whether it is unavailable and the tone it is marked in with [`holds`](Self::holds), which the card's frame is drawn from, and writes the id it holds focus by into [`focus`](Self::focus): the card draws the control's focus ring round itself, so the control draws none, and a press anywhere on the card is a press on the control.
/// - **Described.** [`description`](Self::description) is what the card says under the control's label, which the control is described by.
/// - **Aligned.** The control says where its label's words begin with [`label_starts_at`](Self::label_starts_at), so the description lines up with them rather than with its box.
#[derive(Clone)]
pub struct ControlCardContext {
    description: Reactive<Option<String>>,
    focus: RwSignal<Option<FocusId>>,
    held: RwSignal<Option<Held>>,
    label_start: RwSignal<Option<Reactive<f32>>>,
}

#[derive(Clone)]
struct Held {
    chosen: Reactive<bool>,
    disabled: Reactive<bool>,
    tone: Reactive<Tone>,
}

impl Membership for ControlCardContext {}

impl ControlCardContext {
    /// The membership for a card that says `description` of its control, read as it changes.
    pub fn new(description: Reactive<Option<String>>) -> Self {
        Self {
            description,
            focus: signal(None),
            held: signal(None),
            label_start: signal(None),
        }
    }

    /// What the card says of the control, under its label, or `None` while it says nothing.
    pub fn description(&self) -> Option<String> {
        self.description.get()
    }

    /// The signal the control writes the id it holds focus by into, through which the card rings it and passes it a press.
    pub fn focus(&self) -> RwSignal<Option<FocusId>> {
        self.focus
    }

    /// Says whether the control is `chosen` and `disabled` now, and the `tone` it is marked in, each read as it changes. Said by a control being built, and withdrawn when that control is cleaned up.
    pub fn holds(
        &self,
        chosen: impl Fn() -> bool + 'static,
        disabled: impl Fn() -> bool + 'static,
        tone: Reactive<Tone>,
    ) {
        self.held.set(Some(Held {
            chosen: Reactive::of(chosen),
            disabled: Reactive::of(disabled),
            tone,
        }));
        let held = self.held;
        on_cleanup(move || held.set(None));
    }

    /// Whether the control is chosen now: a radio chosen, a checkbox or a switch on.
    pub fn chosen(&self) -> bool {
        self.held
            .with(|held| held.as_ref().is_some_and(|held| held.chosen.get()))
    }

    /// Whether the control is unavailable now.
    pub fn disabled(&self) -> bool {
        self.held
            .with(|held| held.as_ref().is_some_and(|held| held.disabled.get()))
    }

    /// The tone the control is marked in, the accent while no control said one.
    pub fn tone(&self) -> Tone {
        self.held.with(|held| {
            held.as_ref()
                .map(|held| held.tone.get())
                .unwrap_or_default()
        })
    }

    /// Says where the words of the control's label begin, along the line from the control's start edge, read as it changes. Said by a control being built, and withdrawn when it is cleaned up.
    pub fn label_starts_at(&self, start: impl Fn() -> f32 + 'static) {
        self.label_start.set(Some(Reactive::of(start)));
        let label_start = self.label_start;
        on_cleanup(move || label_start.set(None));
    }

    /// Where the description begins from the control's start edge: where the control's label's words do, or `0` for a control that said nothing.
    pub fn label_start(&self) -> f32 {
        self.label_start.get().map_or(0.0, |start| start.get())
    }
}

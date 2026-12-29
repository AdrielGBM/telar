//! [`FormContext`]: the membership a [`form`](crate::form) gives what it holds, through which each field and group enrolls, a submit button or an Enter submits, and each learns when to show what is wrong with it.

use std::cell::Cell;
use std::rc::Rc;

use telar::focus::{self, FocusId};
use telar::{
    Handler, Membership, NodeId, Reactive, RwSignal, effect, signal, untrack, use_membership,
};

use crate::shared::claims::Claims;

/// The membership a [`form`](crate::form) gives the fields, groups and controls it holds, which each finds with [`use_membership`] as it builds.
///
/// - **Enrolled.** Each [`field`](crate::field) and [`field_group`](crate::field_group) inside it enrolls with whether anything is wrong with it now, and the box it stands in.
/// - **Submitted.** [`submit`](Self::submit), which a `button` with `submit` and Enter in a control typed on one line run, runs the form's `on_submit` only while nothing enrolled is wrong. Otherwise it runs nothing, every error shows, and focus moves to the first control in Tab order whose field or group is wrong.
/// - **Shown.** What is wrong with a field or a group inside it shows once the person has left it, or once they tried to submit. A submit that ran starts the form over: nothing shows again until they leave a field or try once more, but for what was sent and is refused, which shows as it arrives while the field still holds it. Outside a form, a field shows what is wrong at once.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from a control holds nothing the form enrolls.
#[derive(Clone, Copy, Membership)]
pub struct FormContext {
    entries: Claims<Entry>,
    attempted: RwSignal<bool>,
    held: HeldValues,
    on_submit: Option<Handler>,
}

#[derive(Clone, Copy)]
struct Entry {
    wrong: Reactive<bool>,
    node: RwSignal<Option<NodeId>>,
    left: RwSignal<bool>,
    held: HeldValues,
    sent: RwSignal<Option<SentValues>>,
}

impl FormContext {
    /// The membership for a form that runs `on_submit`, where it has one, when it is submitted with nothing wrong.
    pub fn new(on_submit: Option<Handler>) -> Self {
        Self {
            entries: Claims::new(),
            attempted: signal(false),
            held: HeldValues::new(),
            on_submit,
        }
    }

    /// Submits the form: runs its `on_submit` while nothing enrolled in it is wrong, and starts it over. Otherwise shows every error and moves focus to the first control in Tab order that stands in a field or group that is wrong.
    pub fn submit(&self) {
        if self
            .entries
            .peek()
            .iter()
            .any(|(_, entry)| entry.wrong.get())
        {
            self.reveal();
            return;
        }
        self.start_over();
        self.mark_sent();
        if let Some(on_submit) = self.on_submit {
            on_submit.run();
        }
    }

    /// Whether anything enrolled is wrong now, shown or not.
    pub(crate) fn wrong(&self) -> bool {
        self.entries
            .with(|entries| entries.iter().any(|(_, entry)| entry.wrong.get()))
    }

    /// Whether anything enrolled shows what is wrong with it now.
    pub(crate) fn shows_wrong(&self) -> bool {
        let attempted = self.attempted.get();
        self.entries.with(|entries| {
            entries
                .iter()
                .any(|(_, entry)| (attempted || entry.left.get()) && entry.wrong.get())
        })
    }

    /// Shows every error, as a submit that finds something wrong does, and moves focus to the first control in Tab order that stands in a field or group that is wrong.
    pub(crate) fn reveal(&self) {
        self.attempted.set(true);
        let boxes: Vec<NodeId> = self
            .entries
            .peek()
            .iter()
            .filter(|(_, entry)| entry.wrong.get())
            .filter_map(|(_, entry)| entry.node.peek())
            .collect();
        if let Some(first) = first_in_tab_order(&boxes) {
            focus::pass_to(first);
        }
    }

    /// Shows no error again, as a submit that ran does: none shows until the person leaves a field or tries once more.
    pub(crate) fn start_over(&self) {
        self.attempted.set(false);
        for (_, entry) in &self.entries.peek() {
            entry.left.set(false);
            entry.sent.set(None);
        }
    }

    /// Takes what every field and group holds now as sent, so what refuses it shows as it arrives.
    fn mark_sent(&self) {
        for (_, entry) in &self.entries.peek() {
            entry.sent.set(Some(entry.held.sent()));
        }
    }

    /// What every control in the form holds.
    pub(crate) fn held(&self) -> HeldValues {
        self.held
    }

    /// Whether the person tried to submit the form since it last ran its `on_submit`.
    pub fn attempted(&self) -> bool {
        self.attempted.get()
    }
}

/// What the controls of a field, a group or a form hold, each told by the control as it is built, so what was sent can be told from what the person or the caller put there since.
#[derive(Clone, Copy)]
pub(crate) struct HeldValues(Claims<HeldValue>);

/// Takes what a control holds now, and answers whether it still holds it.
type HeldValue = Rc<dyn Fn() -> Rc<dyn Fn() -> bool>>;

/// Whether what a field held when it was sent is still what it holds.
type SentValues = Rc<dyn Fn() -> bool>;

impl HeldValues {
    pub(crate) fn new() -> Self {
        Self(Claims::new())
    }

    /// Counts in what a control being built holds, read as it changes, until that control is cleaned up.
    pub(crate) fn hold<T: PartialEq + 'static>(&self, value: Handler<fn() -> T>) {
        self.0.claim(Rc::new(move || {
            let sent = untrack(|| value.run());
            Rc::new(move || value.run() == sent)
        }));
    }

    fn sent(&self) -> SentValues {
        let values = self.0;
        let sent: Vec<(usize, SentValues)> = values
            .peek()
            .iter()
            .map(|(id, taken)| (*id, taken()))
            .collect();
        Rc::new(move || {
            values.with(|values| {
                values
                    .iter()
                    .map(|(id, _)| id)
                    .eq(sent.iter().map(|(id, _)| id))
            }) && sent.iter().all(|(_, still)| still())
        })
    }
}

fn first_in_tab_order(boxes: &[NodeId]) -> Option<FocusId> {
    let inside: Vec<FocusId> = boxes
        .iter()
        .flat_map(|node| focus::controls_within(*node))
        .collect();
    focus::tab_order()
        .into_iter()
        .map(|stop| stop.id)
        .find(|id| inside.contains(id))
        .or_else(|| inside.first().copied())
}

/// When what is wrong with a field or a group shows. Inside a form, once the person has left the box it stands in, once they tried to submit the form, or once what they sent is refused while it is still there; outside one, always, since nothing waits on a submit to say it.
#[derive(Clone, Copy)]
pub(crate) enum ErrorsShown {
    Always,
    InForm {
        left: RwSignal<bool>,
        form: FormContext,
    },
}

impl ErrorsShown {
    /// Inside a form, follows focus leaving `node`, the box the field or group stands in, and enrolls `wrong` with the form, and what its controls hold, `held`, until the caller is cleaned up.
    pub(crate) fn follow(
        node: RwSignal<Option<NodeId>>,
        held: HeldValues,
        wrong: impl Fn() -> bool + 'static,
    ) -> Self {
        match use_membership::<FormContext>() {
            Some(form) => Self::follow_in(form, node, held, wrong),
            None => Self::Always,
        }
    }

    /// [`follow`](Self::follow) inside `form`, whichever form is around the caller: a step enrolls its own errors with the form it gives what it holds.
    pub(crate) fn follow_in(
        form: FormContext,
        node: RwSignal<Option<NodeId>>,
        held: HeldValues,
        wrong: impl Fn() -> bool + 'static,
    ) -> Self {
        let left = signal(false);
        let focused = Cell::new(false);
        effect(move || {
            let Some(at) = node.get() else {
                return;
            };
            let holds = focus::holds_focus_within(at);
            if focused.replace(holds) && !holds {
                left.set(true);
            }
        });
        let wrong = Reactive::of(wrong);
        let sent: RwSignal<Option<SentValues>> = signal(None);
        effect(move || {
            let Some(still_held) = sent.get() else {
                return;
            };
            if !still_held() {
                sent.set(None);
            } else if wrong.get() {
                sent.set(None);
                left.set(true);
            }
        });
        form.entries.claim(Entry {
            wrong,
            node,
            left,
            held,
            sent,
        });
        Self::InForm { left, form }
    }

    /// Whether what is wrong shows now.
    pub(crate) fn get(&self) -> bool {
        match self {
            Self::Always => true,
            Self::InForm { left, form } => left.get() || form.attempted(),
        }
    }
}

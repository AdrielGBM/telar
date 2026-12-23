//! [`FormContext`]: the membership a [`form`](crate::form) gives what it holds, through which each field and group enrolls, a submit button or an Enter submits, and each learns when to show what is wrong with it.

use std::cell::Cell;
use std::rc::Rc;

use telar::focus::{self, FocusId};
use telar::{Handler, Membership, NodeId, RwSignal, effect, on_cleanup, signal, use_membership};

/// The membership a [`form`](crate::form) gives the fields, groups and controls it holds, which each finds with [`use_membership`] as it builds.
///
/// - **Enrolled.** Each [`field`](crate::field) and [`field_group`](crate::field_group) inside it enrolls with whether anything is wrong with it now, and the box it stands in.
/// - **Submitted.** [`submit`](Self::submit), which a `button` with `submit` and Enter in a one-line text input run, runs the form's `on_submit` only while nothing enrolled is wrong. Otherwise it runs nothing, every error shows, and focus moves to the first control in Tab order whose field or group is wrong.
/// - **Shown.** What is wrong with a field or a group inside it shows once the person has left it, or once they tried to submit. A submit that ran starts the form over: nothing shows again until they leave a field or try once more. Outside a form, a field shows what is wrong at once.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from a control holds nothing the form enrolls.
#[derive(Clone, Membership)]
pub struct FormContext {
    entries: RwSignal<Vec<(usize, Entry)>>,
    next_entry: Rc<Cell<usize>>,
    attempted: RwSignal<bool>,
    on_submit: Option<Handler>,
}

#[derive(Clone)]
struct Entry {
    wrong: Rc<dyn Fn() -> bool>,
    node: RwSignal<Option<NodeId>>,
    left: RwSignal<bool>,
}

impl FormContext {
    /// The membership for a form that runs `on_submit`, where it has one, when it is submitted with nothing wrong.
    pub fn new(on_submit: Option<Handler>) -> Self {
        Self {
            entries: signal(Vec::new()),
            next_entry: Rc::default(),
            attempted: signal(false),
            on_submit,
        }
    }

    /// Submits the form: runs its `on_submit` while nothing enrolled in it is wrong, and starts it over. Otherwise shows every error and moves focus to the first control in Tab order that stands in a field or group that is wrong.
    pub fn submit(&self) {
        if self.entries.peek().iter().any(|(_, entry)| (entry.wrong)()) {
            self.reveal();
            return;
        }
        self.start_over();
        if let Some(on_submit) = &self.on_submit {
            on_submit.run();
        }
    }

    /// Whether anything enrolled is wrong now, shown or not.
    pub(crate) fn wrong(&self) -> bool {
        self.entries
            .with(|entries| entries.iter().any(|(_, entry)| (entry.wrong)()))
    }

    /// Whether anything enrolled shows what is wrong with it now.
    pub(crate) fn shows_wrong(&self) -> bool {
        let attempted = self.attempted.get();
        self.entries.with(|entries| {
            entries
                .iter()
                .any(|(_, entry)| (attempted || entry.left.get()) && (entry.wrong)())
        })
    }

    /// Shows every error, as a submit that finds something wrong does, and moves focus to the first control in Tab order that stands in a field or group that is wrong.
    pub(crate) fn reveal(&self) {
        self.attempted.set(true);
        let boxes: Vec<NodeId> = self
            .entries
            .peek()
            .iter()
            .filter(|(_, entry)| (entry.wrong)())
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
        }
    }

    /// Whether the person tried to submit the form since it last ran its `on_submit`.
    pub fn attempted(&self) -> bool {
        self.attempted.get()
    }

    fn enroll(&self, entry: Entry) {
        let id = self.next_entry.get();
        self.next_entry.set(id + 1);
        self.entries.update(|entries| entries.push((id, entry)));
        let entries = self.entries;
        on_cleanup(move || entries.update(|entries| entries.retain(|(at, _)| *at != id)));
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

/// When what is wrong with a field or a group shows. Inside a form, once the person has left the box it stands in, or once they tried to submit the form; outside one, always, since nothing waits on a submit to say it.
#[derive(Clone)]
pub(crate) enum ErrorsShown {
    Always,
    InForm {
        left: RwSignal<bool>,
        form: FormContext,
    },
}

impl ErrorsShown {
    /// Inside a form, follows focus leaving `node`, the box the field or group stands in, and enrolls `wrong` with the form until the caller is cleaned up.
    pub(crate) fn follow(
        node: RwSignal<Option<NodeId>>,
        wrong: impl Fn() -> bool + 'static,
    ) -> Self {
        match use_membership::<FormContext>() {
            Some(form) => Self::follow_in(form, node, wrong),
            None => Self::Always,
        }
    }

    /// [`follow`](Self::follow) inside `form`, whichever form is around the caller: a step enrolls its own errors with the form it gives what it holds.
    pub(crate) fn follow_in(
        form: FormContext,
        node: RwSignal<Option<NodeId>>,
        wrong: impl Fn() -> bool + 'static,
    ) -> Self {
        let left = signal(false);
        let held = Cell::new(false);
        effect(move || {
            let Some(at) = node.get() else {
                return;
            };
            let holds = focus::holds_focus_within(at);
            if held.replace(holds) && !holds {
                left.set(true);
            }
        });
        form.enroll(Entry {
            wrong: Rc::new(wrong),
            node,
            left,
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

//! Kept apart from `ui-tree`'s overlay registry, which follows build order, while Escape, Back and Enter must reach the dismissible overlay the user opened last.
//!
//! Per surface, like the overlays it closes: Escape pressed in one window, or in the tree around a nested surface, must not close a dialog open somewhere else.

use std::cell::Cell;
use std::rc::Rc;

use layout_core::NodeId;
use reactive_core::{RwSignal, Transaction, effect, on_cleanup, signal};

use crate::KeptHandler;
use crate::surface_context::HomeSurface;

/// What a person did that asks an overlay to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseCause {
    /// Pressed Escape where the overlay hears it.
    Escape,
    /// Went back: the platform's back button or gesture, or a Back the application draws.
    Back,
    /// Pressed away from what the overlay holds.
    PressAway,
    /// Pressed the Close the overlay draws.
    CloseButton,
    /// Swiped the overlay away over the edge it stands on.
    Swipe,
    /// Pressed the control the overlay was opened from.
    Trigger,
}

/// A person asking an overlay to close, by [what they did](CloseCause), handed to whoever may keep it open: it closes once they heard of it, unless one of them [holds](Self::hold) it.
#[derive(Clone, Debug)]
pub struct CloseRequest {
    cause: CloseCause,
    held: Rc<Cell<bool>>,
}

impl CloseRequest {
    /// What an overlay hands its handler as a person asks it to close by `cause`, and then reads [`is_held`](Self::is_held) from.
    pub fn new(cause: CloseCause) -> Self {
        Self {
            cause,
            held: Rc::default(),
        }
    }

    /// What the person did that asks for it.
    pub fn cause(&self) -> CloseCause {
        self.cause
    }

    /// Keeps the overlay open, where it stands, as if nothing had asked. Said while the handler runs: once that returned, the overlay has closed.
    pub fn hold(&self) {
        self.held.set(true);
    }

    /// Whether the overlay is kept open.
    pub fn is_held(&self) -> bool {
        self.held.get()
    }
}

/// Identifies one registration, so a closing overlay can withdraw exactly its own entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DismissId(u64);

struct Entry {
    id: DismissId,
    /// The box the overlay is declared in; while it or an ancestor is out of layout flow the entry is skipped.
    within: Option<NodeId>,
    heard: Heard,
    dismiss: KeptHandler<fn(CloseRequest)>,
    /// Whether its handler is running now, which looks for what else to close under it rather than at it again.
    asked: bool,
    enter: OnEnter,
}

/// Where the keyboard has to be for Escape, Back and Enter to reach an entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Heard {
    /// Anywhere on its surface: an overlay that holds the surface while it is up.
    Anywhere,
    /// On a control inside this box: a layer that leaves the page usable and names no control it was opened from, which leaves a key pressed on the page to the page.
    FromInside(NodeId),
    /// On a control inside `layer` or on `opener`, the control it was opened from: a layer that leaves the page usable, drawn over the page, which its opener speaks for while a key pressed anywhere else on the page is the page's.
    FromInsideOrOpener { layer: NodeId, opener: NodeId },
}

impl Heard {
    /// The same hearing for a layer opened from `opener`, which the opener now speaks for too.
    pub(crate) fn opened_from(self, opener: NodeId) -> Self {
        match self {
            Self::Anywhere => Self::Anywhere,
            Self::FromInside(layer) | Self::FromInsideOrOpener { layer, .. } => {
                Self::FromInsideOrOpener { layer, opener }
            }
        }
    }

    fn by(self, holds_within: impl Fn(NodeId) -> bool) -> bool {
        match self {
            Self::Anywhere => true,
            Self::FromInside(layer) => holds_within(layer),
            Self::FromInsideOrOpener { layer, opener } => {
                holds_within(layer) || holds_within(opener)
            }
        }
    }
}

/// What Enter does with an entry while it is the topmost one shown.
enum OnEnter {
    /// Closes it through this handler.
    Confirms(KeptHandler),
    /// Goes on to the tree: the overlay is what Enter is about, and it takes no confirmation.
    Stops,
    /// Looks past it to the entry under it: a hint, which Enter is never about.
    PassesOver,
}

struct Stack {
    entries: Vec<Entry>,
    // Mirrors the stack's length reactively, so a Back control can style itself on whether it would still close something.
    depth: RwSignal<usize>,
}

reactive_core::surface_local! {
    /// Per-surface dismiss stack: Escape, Back and Enter answer to the overlays of the surface they were pressed in.
    slot STACK: Stack = Stack { entries: Vec::new(), depth: signal(0) };
    access with_stack, with_stack_ref;
    context DismissContext;
}

reactive_core::dropless_thread_local! {
    // Per thread rather than per surface, so an id names one registration wherever it is withdrawn from.
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

// Called after every mutation, outside the stack's borrow: writing the signal can flush effects that read it.
fn publish_depth() {
    let (depth, mirror) = with_stack_ref(|s| (s.entries.len(), s.depth));
    // A registration dropped with the arenas of a runtime being reset reaches here after the mirror's storage went with them.
    if mirror.is_alive() {
        mirror.set(depth);
    }
}

fn push(
    within: Option<NodeId>,
    heard: Heard,
    dismiss: KeptHandler<fn(CloseRequest)>,
    enter: OnEnter,
) -> DismissId {
    let id = NEXT_ID.with(|n| {
        n.set(n.get() + 1);
        DismissId(n.get())
    });
    with_stack(|s| {
        s.entries.push(Entry {
            id,
            within,
            heard,
            dismiss,
            asked: false,
            enter,
        })
    });
    publish_depth();
    id
}

/// Withdraws a registration from the active surface's stack, whether or not it is still the top. A no-op for an id already withdrawn.
pub(crate) fn unregister_dismiss(id: DismissId) {
    with_stack(|s| s.entries.retain(|e| e.id != id));
    publish_depth();
}

/// A registration withdrawn when dropped, held by the effect that registers on open so disposing the overlay's owner while it is open withdraws the entry with the effect's closure.
pub struct DismissRegistration {
    id: DismissId,
    home: HomeSurface,
}

impl DismissRegistration {
    /// Registers an open overlay as the new top of the active surface's dismiss stack: `dismiss` closes it, or [holds](CloseRequest::hold) it open, which keeps its place on the stack.
    #[track_caller]
    pub fn new(dismiss: impl Into<KeptHandler<fn(CloseRequest)>>) -> Self {
        Self::registered(push(None, Heard::Anywhere, dismiss.into(), OnEnter::Stops))
    }

    /// A registration for an overlay declared in the box `within`: Escape and Back skip it while that box or any ancestor is out of layout flow, as inside a parked [`Movable`](crate::Movable), and reach it again once it is shown.
    #[track_caller]
    pub fn within(within: NodeId, dismiss: impl Into<KeptHandler<fn(CloseRequest)>>) -> Self {
        Self::heard_within(within, Heard::Anywhere, dismiss)
    }

    /// [`within`](Self::within) for an overlay Escape, Back and Enter reach only while the keyboard is where `heard` says.
    #[track_caller]
    pub(crate) fn heard_within(
        within: NodeId,
        heard: Heard,
        dismiss: impl Into<KeptHandler<fn(CloseRequest)>>,
    ) -> Self {
        Self::registered(push(Some(within), heard, dismiss.into(), OnEnter::Stops))
    }

    /// A registration for a hint shown on the box `within`, such as a tooltip: Escape and Back put it away as they do any overlay, and skip it while the box is hidden as [`within`](Self::within) says, but Enter looks past it to the overlay under it, since a hint is never what Enter is about.
    #[track_caller]
    pub fn hint_within(within: NodeId, dismiss: impl Into<KeptHandler<fn(CloseRequest)>>) -> Self {
        Self::registered(push(
            Some(within),
            Heard::Anywhere,
            dismiss.into(),
            OnEnter::PassesOver,
        ))
    }

    /// A registration Enter can close too, through `confirm`, while it is the top. See [`confirm_top`].
    #[track_caller]
    pub fn confirmable(
        dismiss: impl Into<KeptHandler<fn(CloseRequest)>>,
        confirm: impl Into<KeptHandler>,
    ) -> Self {
        Self::registered(push(
            None,
            Heard::Anywhere,
            dismiss.into(),
            OnEnter::Confirms(confirm.into()),
        ))
    }

    /// [`confirmable`](Self::confirmable) for an overlay declared in the box `within`; see [`within`](Self::within).
    #[track_caller]
    pub fn confirmable_within(
        within: NodeId,
        dismiss: impl Into<KeptHandler<fn(CloseRequest)>>,
        confirm: impl Into<KeptHandler>,
    ) -> Self {
        Self::registered(push(
            Some(within),
            Heard::Anywhere,
            dismiss.into(),
            OnEnter::Confirms(confirm.into()),
        ))
    }

    fn from_parts(
        within: Option<NodeId>,
        dismiss: KeptHandler<fn(CloseRequest)>,
        confirm: KeptHandler,
    ) -> Self {
        Self::registered(push(
            within,
            Heard::Anywhere,
            dismiss,
            OnEnter::Confirms(confirm),
        ))
    }

    fn registered(id: DismissId) -> Self {
        Self {
            id,
            home: HomeSurface::here(),
        }
    }

    /// Moves the registration to an overlay now declared in `within` and heard where `heard` says, keeping its place on the stack: an overlay whose owner changed is still the one opened when it was.
    pub(crate) fn hear_within(&self, within: NodeId, heard: Heard) {
        self.home.with_entered(|| {
            with_stack(|s| {
                if let Some(entry) = s.entries.iter_mut().find(|e| e.id == self.id) {
                    entry.within = Some(within);
                    entry.heard = heard;
                }
            })
        });
    }
}

impl Drop for DismissRegistration {
    fn drop(&mut self) {
        self.home.with_entered(|| {
            unregister_dismiss(self.id);
        });
    }
}

/// The topmost entry `reaches` stops at that is not inside a hidden box and hears the keyboard where it is.
fn effective_top(reaches: impl Fn(&Entry) -> bool) -> Option<DismissId> {
    let placed: Vec<(DismissId, Option<NodeId>, Heard)> = with_stack_ref(|s| {
        s.entries
            .iter()
            .filter(|e| reaches(e))
            .map(|e| (e.id, e.within, e.heard))
            .collect()
    });
    placed
        .into_iter()
        .rev()
        .find(|(_, within, heard)| {
            !within.is_some_and(crate::input_region::peek_hidden)
                && heard.by(crate::focus::holds_within)
        })
        .map(|(id, ..)| id)
}

fn take(id: DismissId) -> Option<Entry> {
    with_stack(|s| {
        let at = s.entries.iter().position(|e| e.id == id)?;
        Some(s.entries.remove(at))
    })
}

/// Marks the entry `id` as asked and hands back what closes it, or marks it as asked no more where `asked` is false.
fn mark_asked(id: DismissId, asked: bool) -> Option<KeptHandler<fn(CloseRequest)>> {
    with_stack(|s| {
        let entry = s.entries.iter_mut().find(|e| e.id == id)?;
        entry.asked = asked;
        Some(entry.dismiss.clone())
    })
}

/// Asks the topmost open overlay of the active surface that is shown and hears the keyboard where it is to close, for `cause`, reporting whether there was one: whoever [holds](CloseRequest::hold) it open answered the person all the same. An overlay inside a hidden box stays registered, and is reachable again when the box is shown.
///
/// The entry stays while its handler runs, so one held keeps its place under whatever the handler opened to ask about it.
pub fn dismiss_top(cause: CloseCause) -> bool {
    let Some(id) = effective_top(|e| !e.asked) else {
        return false;
    };
    // Release the borrow before calling out: the handler writes signals whose flush re-enters this stack.
    let Some(dismiss) = mark_asked(id, true) else {
        return false;
    };
    let request = CloseRequest::new(cause);
    dismiss.run(request.clone());
    match request.is_held() {
        true => drop(mark_asked(id, false)),
        false => unregister_dismiss(id),
    }
    true
}

/// Confirms the topmost shown overlay, past any hint over it, when it takes a confirmation, reporting whether it did; a top with none answers `false` and the key goes on to the tree.
pub fn confirm_top() -> bool {
    let top = effective_top(|e| !matches!(e.enter, OnEnter::PassesOver));
    let takes_confirm = top.is_some_and(|id| {
        with_stack_ref(|s| {
            s.entries
                .iter()
                .any(|e| e.id == id && matches!(e.enter, OnEnter::Confirms(_)))
        })
    });
    let Some(Entry {
        enter: OnEnter::Confirms(confirm),
        ..
    }) = top.filter(|_| takes_confirm).and_then(take)
    else {
        return false;
    };
    publish_depth();
    confirm.run();
    true
}

/// Reactive read of how many dismissible overlays are open, shown and in hearing of the keyboard on the active surface — for styling an affordance on whether a dismissal would do anything.
pub fn use_dismiss_depth() -> usize {
    with_stack_ref(|s| s.depth).get();
    shown_depth(
        crate::input_region::use_hidden,
        crate::focus::use_holds_within,
    )
}

/// Non-subscribing read of how many dismissible overlays are open, shown and in hearing of the keyboard on the active surface.
pub fn peek_dismiss_depth() -> usize {
    shown_depth(crate::input_region::peek_hidden, crate::focus::holds_within)
}

fn shown_depth(hidden: impl Fn(NodeId) -> bool, holds_within: impl Fn(NodeId) -> bool) -> usize {
    let placed: Vec<(Option<NodeId>, Heard)> =
        with_stack_ref(|s| s.entries.iter().map(|e| (e.within, e.heard)).collect());
    placed
        .into_iter()
        .filter(|(within, heard)| !within.is_some_and(&hidden) && heard.by(&holds_within))
        .count()
}

/// Puts an overlay that edits a value on the dismiss stack with the one commit convention every popover shares: opening begins `transaction`, Escape/Back reverts and closes, and every other way of closing (Enter, an outside click, a Done button) closes and commits, which with nothing changed is heard as a [revert](Transaction::on_revert); joining a `transaction` already open elsewhere instead leaves closing to decide nothing. Call it under the owner the overlay lives in, in place of [`DismissRegistration`].
pub fn dismiss_with_transaction<T: Clone + PartialEq + 'static>(
    open: RwSignal<bool>,
    transaction: Transaction<T>,
) {
    dismiss_with_transaction_in(None, open, transaction)
}

/// [`dismiss_with_transaction`] for an overlay declared in the box `within`; see [`DismissRegistration::within`].
pub fn dismiss_with_transaction_within<T: Clone + PartialEq + 'static>(
    within: NodeId,
    open: RwSignal<bool>,
    transaction: Transaction<T>,
) {
    dismiss_with_transaction_in(Some(within), open, transaction)
}

fn dismiss_with_transaction_in<T: Clone + PartialEq + 'static>(
    within: Option<NodeId>,
    open: RwSignal<bool>,
    transaction: Transaction<T>,
) {
    let holding = Rc::new(Cell::new(false));
    {
        let holding = holding.clone();
        on_cleanup(move || {
            if holding.replace(false) {
                let _ = transaction.revert();
            }
        });
    }
    let cancel = {
        let holding = holding.clone();
        KeptHandler::from(move |_: CloseRequest| {
            if holding.replace(false) {
                let _ = transaction.revert();
            }
            open.set(false);
        })
    };
    let confirm = KeptHandler::from(move || open.set(false));
    let registered: Cell<Option<DismissRegistration>> = Cell::new(None);
    effect(move || {
        if open.get() {
            let held = registered.take().unwrap_or_else(|| {
                holding.set(transaction.begin().is_ok());
                DismissRegistration::from_parts(within, cancel.clone(), confirm.clone())
            });
            registered.set(Some(held));
        } else if let Some(held) = registered.take() {
            drop(held);
            if holding.replace(false) {
                let _ = transaction.commit();
            }
        }
    });
}

#[cfg(test)]
#[path = "dismiss.test.rs"]
mod tests;

//! [`TriggerContext`]: the membership an overlay gives the control in its `trigger` slot, which opens the overlay when pressed and tells a reader what it opens.

use std::cell::Cell;
use std::rc::Rc;

use telar::focus::{self, FocusId};
use telar::{ConsumedKeys, HasPopup, Key, Membership, RwSignal, effect, signal};

/// The membership a [`menu`](crate::menu) or a [`popover`](crate::popover) gives the control in its `trigger` slot, a [`button`](crate::button), which finds it with [`use_membership`](telar::use_membership) as it builds and claims it with [`claim`](Self::claim).
///
/// - **Opens.** A press on the control opens the overlay, and another shuts it ([`press`](Self::press)).
/// - **Heard.** A reader hears the control as one that opens what the overlay is, expanded while it is open, and pointing at the overlay once it is built.
/// - **Keys.** The control hands the overlay the keys it is sent ([`key`](Self::key)) and keeps the ones the overlay asks for ([`consumes`](Self::consumes)), so a menu opens on the downward arrow.
/// - **Marked.** [`caret`](Self::caret) says whether the control draws the mark that says it drops something under it.
#[derive(Clone)]
pub struct TriggerContext(Rc<Opener>);

type Keys = Rc<dyn Fn(&Key, bool) -> bool>;

struct Opener {
    open: RwSignal<bool>,
    popup: HasPopup,
    controls: RwSignal<Option<FocusId>>,
    held: Cell<Option<RwSignal<Option<FocusId>>>>,
    keys: Option<Keys>,
    consumes: Option<Rc<dyn Fn() -> ConsumedKeys>>,
    caret: bool,
}

impl Membership for TriggerContext {}

impl TriggerContext {
    /// The membership for a dialog that shows while `open` holds: a press opens and shuts it, and the keys are what a button keeps.
    pub(crate) fn dialog(open: RwSignal<bool>) -> Self {
        Self(Rc::new(Opener {
            open,
            popup: HasPopup::Dialog,
            controls: signal(None),
            held: Cell::new(None),
            keys: None,
            consumes: None,
            caret: false,
        }))
    }

    /// The membership for a menu that shows while `open` holds, dropped under the control, which draws the mark that says so: it answers `keys` through the control, told whether the control holds focus, since keys reach every control that listens, and the control keeps what `consumes` reads.
    pub(crate) fn menu(
        open: RwSignal<bool>,
        keys: impl Fn(&Key, bool) -> bool + 'static,
        consumes: impl Fn() -> ConsumedKeys + 'static,
    ) -> Self {
        Self(Rc::new(Opener {
            open,
            popup: HasPopup::Menu,
            controls: signal(None),
            held: Cell::new(None),
            keys: Some(Rc::new(keys)),
            consumes: Some(Rc::new(consumes)),
            caret: true,
        }))
    }

    /// The signal the overlay writes the id of what it shows into, once it is built, which a reader is pointed at from the control.
    pub(crate) fn controls(&self) -> RwSignal<Option<FocusId>> {
        self.0.controls
    }

    /// Makes the control whose focus id is written into `held` the one that opens the overlay, followed to a new id when it is built again. Said by a control being built.
    pub fn claim(&self, held: RwSignal<Option<FocusId>>) {
        self.0.held.set(Some(held));
        let (popup, open, controls) = (self.0.popup, self.0.open, self.0.controls);
        effect(move || {
            let Some(id) = held.get() else {
                return;
            };
            focus::set_has_popup(id, popup);
            focus::set_expanded(id, move || open.get());
            focus::set_controls(id, move || controls.get());
        });
    }

    /// Opens the overlay, or shuts it while it is open: what a press on the control does.
    pub fn press(&self) {
        self.0.open.update(|open| *open = !*open);
    }

    /// Hands `key` to the overlay: whether it took it.
    pub fn key(&self, key: &Key) -> bool {
        let Some(keys) = &self.0.keys else {
            return false;
        };
        let focused = self
            .0
            .held
            .get()
            .and_then(|held| held.peek())
            .is_some_and(focus::is_focused);
        keys(key, focused)
    }

    /// The keys the control keeps while it holds focus, `None` while the overlay leaves them to what the control is.
    pub fn consumes(&self) -> Option<ConsumedKeys> {
        self.0.consumes.as_ref().map(|keys| keys())
    }

    /// Whether the control draws the mark that says it drops something under it.
    pub fn caret(&self) -> bool {
        self.0.caret
    }
}

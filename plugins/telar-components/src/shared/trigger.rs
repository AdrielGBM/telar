//! [`TriggerContext`]: the membership a component gives the control in its `trigger` slot, which opens and shuts what the component shows when pressed and tells a reader what it opens.

use std::cell::Cell;
use std::rc::Rc;

use telar::focus::{self, FocusId};
use telar::{ConsumedKeys, HasPopup, Key, Membership, Reactive, RwSignal, effect, signal};

/// The membership a [`menu`](crate::menu), a [`popover`](crate::popover) or a [`collapsible`](crate::collapsible) gives the control in its `trigger` slot, a [`button`](crate::button), which finds it with [`use_membership`](telar::use_membership) as it builds and claims it with [`claim`](Self::claim).
///
/// - **Opens.** A press on the control opens what the component shows, a menu, a panel or what a collapsible holds, and another shuts it ([`press`](Self::press)).
/// - **Heard.** A reader hears the control as expanded while it is open and pointing at what it shows; one that opens an overlay also says what the overlay is.
/// - **Disabled.** The control is unavailable while the component says so ([`disabled`](Self::disabled)), whatever it says itself.
/// - **Keys.** The control hands the overlay the keys it is sent ([`key`](Self::key)) and keeps the ones the overlay asks for ([`consumes`](Self::consumes)), so a menu opens on the downward arrow.
/// - **Marked.** [`caret`](Self::caret) says whether the control draws the mark that says it drops something under it.
#[derive(Clone)]
pub struct TriggerContext(Rc<Opener>);

type Keys = Rc<dyn Fn(&Key, bool) -> bool>;

struct Opener {
    open: RwSignal<bool>,
    popup: Option<HasPopup>,
    disabled: Reactive<bool>,
    controls: RwSignal<Option<FocusId>>,
    held: Cell<Option<RwSignal<Option<FocusId>>>>,
    keys: Option<Keys>,
    consumes: Option<Rc<dyn Fn() -> ConsumedKeys>>,
    caret: bool,
}

impl Opener {
    /// What opens while `open` holds, said to a reader as `popup`, or as nothing but expanded or not where it is `None`: no keys of its own, no caret.
    fn plain(open: RwSignal<bool>, popup: Option<HasPopup>, disabled: Reactive<bool>) -> Self {
        Self {
            open,
            popup,
            disabled,
            controls: signal(None),
            held: Cell::new(None),
            keys: None,
            consumes: None,
            caret: false,
        }
    }
}

impl Membership for TriggerContext {}

impl TriggerContext {
    /// The membership for a dialog that shows while `open` holds: a press opens and shuts it, and the keys are what a button keeps.
    pub(crate) fn dialog(open: RwSignal<bool>) -> Self {
        Self(Rc::new(Opener::plain(
            open,
            Some(HasPopup::Dialog),
            Reactive::default(),
        )))
    }

    /// The membership for a menu that shows while `open` holds, dropped under the control, which draws the mark that says so: it answers `keys` through the control, told whether the control holds focus, since keys reach every control that listens, and the control keeps what `consumes` reads.
    pub(crate) fn menu(
        open: RwSignal<bool>,
        keys: impl Fn(&Key, bool) -> bool + 'static,
        consumes: impl Fn() -> ConsumedKeys + 'static,
    ) -> Self {
        Self(Rc::new(Opener {
            keys: Some(Rc::new(keys)),
            consumes: Some(Rc::new(consumes)),
            caret: true,
            ..Opener::plain(open, Some(HasPopup::Menu), Reactive::default())
        }))
    }

    /// The membership for content shown in place while `open` holds, which pushes what follows it: a press shows and hides it, and the control is unavailable while `disabled` reads true.
    pub(crate) fn disclosure(open: RwSignal<bool>, disabled: Reactive<bool>) -> Self {
        Self(Rc::new(Opener::plain(open, None, disabled)))
    }

    /// The signal the component writes the id of what it shows into, once it is built, which a reader is pointed at from the control while it is open.
    pub(crate) fn controls(&self) -> RwSignal<Option<FocusId>> {
        self.0.controls
    }

    /// Makes the control whose focus id is written into `held` the one that opens what the component shows, followed to a new id when it is built again. Said by a control being built.
    pub fn claim(&self, held: RwSignal<Option<FocusId>>) {
        self.0.held.set(Some(held));
        let (popup, open, controls) = (self.0.popup, self.0.open, self.0.controls);
        effect(move || {
            let Some(id) = held.get() else {
                return;
            };
            if let Some(popup) = popup {
                focus::set_has_popup(id, popup);
            }
            focus::set_expanded(id, move || open.get());
            focus::set_controls(id, move || open.get().then(|| controls.get()).flatten());
        });
    }

    /// Opens what the component shows, or shuts it while it is open: what a press on the control does.
    pub fn press(&self) {
        self.0.open.update(|open| *open = !*open);
    }

    /// Whether what the component shows is open now, for a control that draws which way it points.
    pub fn is_open(&self) -> bool {
        self.0.open.get()
    }

    /// Whether the component makes the control unavailable now: it takes no press, is passed over by Tab, is announced as disabled, and draws muted, in addition to while it says so itself.
    pub fn disabled(&self) -> bool {
        self.0.disabled.get()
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

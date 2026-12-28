//! [`TriggerMember`]: how a control joins the component whose `trigger` slot it stands in, and the [`TriggerContext`] that component builds the slot with.

use std::rc::Rc;

use telar::focus::{self, FocusId, Role};
use telar::{
    Binding, Children, CloseCause, CloseRequest, ConsumedKeys, ControlSize, Handler, HasPopup, Key,
    Membership, Reactive, RwSignal, Template, effect, signal, use_membership,
};

use super::disclosure_chevron::{DisclosureChevronProps, disclosure_chevron, open_mark_or};
use super::{Mark, MarkBeside, drawn_mark};

/// The membership a [`menu`](crate::menu), a [`popover`](crate::popover), a [`dialog`](crate::dialog), a [`drawer`](crate::drawer), a [`command_menu`](crate::command_menu), a [`collapsible`](crate::collapsible) or a [`navigation_menu_item`](crate::navigation_menu_item) builds its `trigger` slot with, which a control there joins through [`TriggerMember`] alone.
#[derive(Clone, Membership)]
pub(crate) struct TriggerContext(Rc<Opener>);

type Keys = Rc<dyn Fn(&Key) -> bool>;

struct Opener {
    open: Reactive<bool>,
    toggle: Rc<dyn Fn()>,
    popup: Option<HasPopup>,
    disabled: Reactive<bool>,
    controls: RwSignal<Option<FocusId>>,
    keys: Option<Keys>,
    consumes: Option<Rc<dyn Fn() -> ConsumedKeys>>,
    mark: Marked,
    in_bar: bool,
    /// Whether a mouse opens it as its button goes down, and goes on into it to choose where it is let go.
    pressed_into: bool,
    claimed: RwSignal<Option<FocusId>>,
}

/// The mark a control in the trigger draws to say what it opens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Marked {
    /// No mark: what it opens is an overlay that does not drop under it.
    Nothing,
    /// The caret, pointing down at what drops under it.
    Caret,
    /// The disclosure chevron, pointing at what it shows in place.
    Chevron,
}

impl Opener {
    /// What opens while `open` holds, which a press flips, said to a reader as `popup`, or as nothing but expanded or not where it is `None`: no keys of its own, drawing `mark`.
    fn plain(
        open: Binding<bool>,
        popup: Option<HasPopup>,
        disabled: Reactive<bool>,
        mark: Marked,
    ) -> Self {
        let shown = open;
        Self {
            open: Reactive::of(move || shown.get()),
            toggle: Rc::new(move || open.update(|open| *open = !*open)),
            popup,
            disabled,
            controls: signal(None),
            keys: None,
            consumes: None,
            mark,
            in_bar: false,
            pressed_into: false,
            claimed: signal(None),
        }
    }
}

impl TriggerContext {
    /// The membership for a dialog that shows while `open` holds: a press opens it, or asks `close` to shut it, and the keys are what the control keeps.
    pub(crate) fn dialog(open: RwSignal<bool>, close: Handler<fn(CloseRequest)>) -> Self {
        Self(Rc::new(Opener {
            toggle: Rc::new(move || match open.peek() {
                true => close.run(CloseRequest::new(CloseCause::Trigger)),
                false => open.set(true),
            }),
            ..Opener::plain(
                open.into(),
                Some(HasPopup::Dialog),
                Reactive::default(),
                Marked::Nothing,
            )
        }))
    }

    /// The membership for a menu that shows while `open` holds, dropped under the control, which draws the mark that says so: it answers `keys` through the control while the control holds focus, and the control keeps what `consumes` reads, which `keys` is offered.
    pub(crate) fn menu(
        open: impl Into<Binding<bool>>,
        keys: impl Fn(&Key) -> bool + 'static,
        consumes: impl Fn() -> ConsumedKeys + 'static,
    ) -> Self {
        Self(Rc::new(Opener {
            keys: Some(Rc::new(keys)),
            consumes: Some(Rc::new(consumes)),
            pressed_into: true,
            ..Opener::plain(
                open.into(),
                Some(HasPopup::Menu),
                Reactive::default(),
                Marked::Caret,
            )
        }))
    }

    /// The membership for a menu of a [`menubar`](crate::menubar), as [`menu`](Self::menu) holds one: the control is heard as one of the bar's menu items rather than as what it is, draws no caret, since every item of a bar opens a menu, and is drawn held while the menu shows, so the bar says whose menu is open.
    pub(crate) fn bar_menu(
        open: impl Into<Binding<bool>>,
        keys: impl Fn(&Key) -> bool + 'static,
        consumes: impl Fn() -> ConsumedKeys + 'static,
    ) -> Self {
        Self(Rc::new(Opener {
            keys: Some(Rc::new(keys)),
            consumes: Some(Rc::new(consumes)),
            in_bar: true,
            pressed_into: true,
            ..Opener::plain(
                open.into(),
                Some(HasPopup::Menu),
                Reactive::default(),
                Marked::Nothing,
            )
        }))
    }

    /// The membership for content shown in place while `open` holds, which pushes what follows it: a press shows and hides it, and the control is unavailable while `disabled` reads true.
    pub(crate) fn disclosure(open: Binding<bool>, disabled: Reactive<bool>) -> Self {
        Self(Rc::new(Opener::plain(
            open,
            None,
            disabled,
            Marked::Chevron,
        )))
    }

    /// The membership for a panel shown apart from the control while `shown` reads true, which the pointer resting on the control opens too, as a navigation menu's item's: a press runs `press` rather than flipping a state, the control answers `keys` while it holds focus and keeps what `consumes` reads, draws the disclosure chevron, and is unavailable while `disabled` reads true; a reader hears it expanded or not, with no popup said.
    pub(crate) fn panel(
        shown: Reactive<bool>,
        press: impl Fn() + 'static,
        keys: impl Fn(&Key) -> bool + 'static,
        consumes: impl Fn() -> ConsumedKeys + 'static,
        disabled: Reactive<bool>,
    ) -> Self {
        Self(Rc::new(Opener {
            open: shown,
            toggle: Rc::new(press),
            popup: None,
            disabled,
            controls: signal(None),
            keys: Some(Rc::new(keys)),
            consumes: Some(Rc::new(consumes)),
            mark: Marked::Chevron,
            in_bar: false,
            pressed_into: false,
            claimed: signal(None),
        }))
    }

    /// The signal the component writes the id of what it shows into, once it is built, which a reader is pointed at from the control while it is open.
    pub(crate) fn controls(&self) -> RwSignal<Option<FocusId>> {
        self.0.controls
    }

    /// The focus id of the control that claimed the slot, once it is built, the last one built where several claim it: what a bar of menus moves its cursor to.
    pub(crate) fn claimed(&self) -> RwSignal<Option<FocusId>> {
        self.0.claimed
    }
}

/// What a control reads of the component whose `trigger` slot it stands in, found once with [`find`](Self::find) as it builds: every control that can open what a component shows, first-party or a plugin's own, joins it through this alone.
///
/// - **Claimed.** The control whose focus id is written into the signal handed to [`claim`](Self::claim) becomes one that opens what the component shows, followed to a new id when it is built again; every control that claims it opens the same thing, as each row of a list in the slot does.
/// - **Opens.** A press on the control opens what the component shows, a menu, a panel, a dialog or what a collapsible holds, and another shuts it ([`press`](Self::press)); a mouse opens a menu as its button goes down, and letting go over a row chooses it; [`is_open`](Self::is_open) says which way a mark it draws points.
/// - **Heard.** A reader hears the control as expanded while it is open and pointing at what it shows; one that opens an overlay also says what the overlay is. In a menu bar the control is heard as one of its menu items ([`role`](Self::role)) and drawn held while its menu shows ([`held`](Self::held)).
/// - **Disabled.** The control is unavailable while the component says so, in addition to while it says so itself ([`disabled`](Self::disabled)).
/// - **Keys.** A control that holds focus of its own hands what the component shows the keys it is sent ([`on_key`](Self::on_key)) and keeps the ones it asks for ([`consumes`](Self::consumes)), so a menu opens on the downward arrow.
/// - **Marked.** The control draws what [`mark`](Self::mark) builds after what it holds: the mark that says it drops something under it or shows something in place, or what its caller hands it in an `open_mark` slot of its own.
/// - **Holding.** What the control holds in slots of its own, an icon before its words or a remove button in a tag's `action`, is built through [`slot`](Self::slot), outside the trigger: a control set there opens nothing and draws no mark of the trigger's, and its press is its own alone.
///
/// Outside a `trigger` slot it reads as a control standing alone: it [`opens`](Self::opens) nothing, a claim and a press do nothing, it is disabled only by itself, never open, and has no keys and no mark of a trigger. Content shown in an overlay is built where no trigger is in force, so a button among a menu's rows opens nothing of the menu's.
#[derive(Clone)]
pub struct TriggerMember(Option<TriggerContext>);

impl TriggerMember {
    /// The `trigger` slot the control being built stands in, if any.
    pub fn find() -> Self {
        Self(use_membership::<TriggerContext>())
    }

    /// Whether the control stands in a `trigger` slot, which makes it a control that opens what the component shows, even one that is otherwise words alone, as a tag is.
    pub fn opens(&self) -> bool {
        self.0.is_some()
    }

    /// Makes the control whose focus id is written into `held` one that opens what the component shows, said to a reader from it, followed to a new id when it is built again. Nothing outside a `trigger` slot.
    pub fn claim(&self, held: RwSignal<Option<FocusId>>) {
        let Some(TriggerContext(opener)) = &self.0 else {
            return;
        };
        let (popup, open, controls, claimed, pressed_into) = (
            opener.popup,
            opener.open,
            opener.controls,
            opener.claimed,
            opener.pressed_into,
        );
        effect(move || {
            let Some(id) = held.get() else {
                return;
            };
            if claimed.peek() != Some(id) {
                claimed.set(Some(id));
            }
            if let Some(popup) = popup {
                focus::set_has_popup(id, popup);
            }
            if pressed_into {
                focus::set_pressed_as_it_goes_down(id);
            }
            let expanded = open;
            focus::set_expanded(id, move || expanded.get());
            let shown = open;
            focus::set_controls(id, move || shown.get().then(|| controls.get()).flatten());
        });
    }

    /// Opens what the component shows, or shuts it while it is open: what a press on the control does, beside what it does of its own. Nothing outside a `trigger` slot.
    pub fn press(&self) {
        if let Some(TriggerContext(opener)) = &self.0 {
            (opener.toggle)();
        }
    }

    /// Whether what the component shows is open now, for a control that draws which way it points; never outside a `trigger` slot.
    pub fn is_open(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|TriggerContext(opener)| opener.open.get())
    }

    /// Reads whether the control is unavailable now: while `own` reads true, or while the component makes its trigger so, as a disabled collapsible does. Unavailable, it takes no press, is passed over by Tab, is announced as disabled, and draws muted.
    pub fn disabled(&self, own: Reactive<bool>) -> impl Fn() -> bool + Clone + 'static {
        let opener = self.0.clone();
        move || {
            own.get()
                || opener
                    .as_ref()
                    .is_some_and(|TriggerContext(opener)| opener.disabled.get())
        }
    }

    /// What hears the keys pressed while the control holds focus, for its `on_key:`: hands each to what the component shows and answers whether it took it. `None` where the component takes no keys from its trigger, as everywhere but a menu's.
    pub fn on_key(&self) -> Option<impl Fn(&Key) -> bool + Clone + 'static> {
        let TriggerContext(opener) = self.0.as_ref()?;
        let keys = Rc::clone(opener.keys.as_ref()?);
        Some(move |key: &Key| keys(key))
    }

    /// Reads the keys the control keeps while it holds focus, for its `consumes_keys:`: `None` while the component leaves them to what the control is, as everywhere but a menu's trigger.
    pub fn consumes(&self) -> impl Fn() -> Option<ConsumedKeys> + Clone + 'static {
        let consumes = self
            .0
            .as_ref()
            .and_then(|TriggerContext(opener)| opener.consumes.clone());
        move || consumes.as_ref().map(|keys| keys())
    }

    /// What the control is announced as, `own` being what it is otherwise: a menu item where it opens a menu of a [`menubar`](crate::menubar), whose items are the menu items of the bar, and `own` everywhere else.
    pub fn role(&self, own: Role) -> Role {
        match self
            .0
            .as_ref()
            .is_some_and(|TriggerContext(opener)| opener.in_bar)
        {
            true => Role::MenuItem,
            false => own,
        }
    }

    /// Whether the control is drawn held now, as a ghost toggle that is on: while the menu it opens from a [`menubar`](crate::menubar) shows, so the bar marks whose menu is open; never elsewhere. Read reactively.
    pub fn held(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|TriggerContext(opener)| opener.in_bar && opener.open.get())
    }

    /// Whether the control shows and hides what it opens in place, pushing what follows, as in a collapsible's trigger.
    pub fn discloses(&self) -> bool {
        self.marked() == Some(Marked::Chevron)
    }

    /// The mark the control draws after what it holds to say it opens something, as large as an icon of `size` `beside` its words: a caret where that drops under it, as a menu does, the [`disclosure_chevron`](crate::disclosure_chevron) where it shows in place, and none where it is an overlay that does neither.
    ///
    /// `open_mark`, the control's slot of that name, stands in its place wherever the control opens anything, built from whether it is open now, in the mark's ink and on the control's first line; handed and building nothing, as [`Template::empty`] does, it leaves the mark out. Nothing at all outside a `trigger` slot. What it holds is hidden from readers, who hear whether the control is expanded, and is no part of the trigger, as [`slot`](Self::slot) says.
    pub fn mark(
        &self,
        open_mark: Template<Reactive<bool>>,
        size: ControlSize,
        beside: MarkBeside,
    ) -> Children {
        let Some(marked) = self.marked() else {
            return Children::default();
        };
        let open = {
            let opener = self.clone();
            Reactive::of(move || opener.is_open())
        };
        let own = match marked {
            Marked::Nothing => Children::default(),
            Marked::Caret => Children::one(move || {
                drawn_mark(size, beside, || Mark::ChevronDown, |text| text.color)
            }),
            Marked::Chevron => Children::one(move || {
                let chevron = DisclosureChevronProps::props().open(open).size(size);
                disclosure_chevron(chevron.beside(beside).build())
            }),
        };
        open_mark_or(open_mark, open, marked == Marked::Chevron, own)
    }

    /// What a control in a `trigger` slot holds in `content`, one of its own slots, built where the trigger is not in force, so a control the caller sets there is no second control that opens what the component shows. The same recipe outside a `trigger` slot.
    pub fn slot(content: &Children) -> Children {
        content.without_membership::<TriggerContext>()
    }

    fn marked(&self) -> Option<Marked> {
        self.0.as_ref().map(|TriggerContext(opener)| opener.mark)
    }
}

#[cfg(test)]
#[path = "trigger.test.rs"]
mod tests;

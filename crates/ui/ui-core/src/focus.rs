//! Keyboard focus: which widget receives key events. A base primitive with no styling of its own — a focusable widget (e.g. [`crate::Input`]) requests focus on tap and consults it in `on_event`/`view`.
//!
//! Key events are broadcast to every widget (see `dispatch_container_event`), so focus is *self-filtering*: a widget handles a key only when [`is_key_target`] holds for its id — there is no central router. Focus is a reactive signal, so a widget that reads [`current`]/[`is_focused`] inside its `view()` re-renders when focus moves (e.g. to show or hide its caret). State is per-surface (each surface owns its own focus via [`FocusContext`], activated by the runner), so focus never crosses windows; preserving focus across a hot-reload dylib swap is out of scope.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use layout_core::NodeId;
use platform_core::{
    ActionSupport, Axis, Chord, ConsumedKeys, Event, FocusBoundary, Key, KeyPress,
    KeyboardConvention, ModifiersState, NamedKey, PointerSource, TAP_SLOP, TabLeaves, Toggled,
    Value, keyboard_convention,
};
use reactive_core::{RwSignal, effect, memo, signal};
use renderer_core::Focusable;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};

use crate::box_signals::{self, BoxSignals};
use crate::roster::Roster;
use ui_tree::EventResult;

use crate::{KeptHandler, PressedBy};

/// Allocated with [`next_id`].
pub use platform_core::FocusId;

/// What kind of widget a focusable is, as far as the keyboard is concerned.
///
/// The distinction exists for one question: whether the keys arriving now are *text*. Key events are broadcast, so an app-level shortcut handler and a focused field see the same press, and without this the `3` typed into a dimension field also fires the app's `3` shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusKind {
    /// Takes keys as commands: a button, a tab, a slider.
    Widget,
    /// Takes keys as text: a field, an editor.
    TextEntry,
}

/// What a focusable *is*, for the reader that has to say it out loud — a separate question from [`FocusKind`], which asks what the widget does with a key.
///
/// Defined in `platform-core` because it is the vocabulary the UI and the platform share, the same way [`Key`] is. Re-exported here because this is where it is *authored*: a widget declares its role at the moment it declares itself focusable, and the two are one call.
pub use platform_core::{HasPopup, Role, SetPosition, SortDirection};

/// A cheap, `Copy` handle to a focusable widget's identity, so a caller that has moved the widget into a container (and no longer holds a reference to it) can still drive its focus — e.g. autofocus a hosted editor when its tab activates. Obtain one from the widget (see [`crate::Input::focus_handle`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusHandle(FocusId);

impl FocusHandle {
    /// Gives focus to the handle's widget.
    pub fn request(self) {
        request(self.0);
    }

    /// Removes focus from the handle's widget, only if it currently holds it.
    pub fn release(self) {
        release(self.0);
    }

    /// Whether the handle's widget currently holds focus.
    pub fn is_focused(self) -> bool {
        is_focused(self.0)
    }
}

/// Wraps a raw [`FocusId`] in a [`FocusHandle`]. A focusable widget hands out a handle to its own id.
pub fn handle(id: FocusId) -> FocusHandle {
    FocusHandle(id)
}

/// Identifies one registered `Scope`, so a closing overlay can withdraw exactly its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ScopeId(u64);

/// A region of the tree whose focusables are only reachable while it is showing.
///
/// Declared by whatever can hide content without taking it out of the tree, such as a styled container that is not showing. It names a *node*, not a set of ids, and that is the whole trick: an overlay's children are built before the overlay that will host them, so it never learns which focusables are its own. Ancestry answers instead.
struct Scope {
    node: NodeId,
    showing: Rc<dyn Fn() -> bool>,
    walked: Walked,
    reason: ScopeReason,
    /// The control the scope's content belongs to, which a reader is still told about while the scope holds focus inside itself.
    owner: Option<NodeId>,
}

/// Where Tab walks the stops of a scope while it shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Walked {
    /// Where the scope is declared, among the stops around it: a region of the page, or a hint drawn over it.
    InPlace,
    /// Inside the scope alone, which holds Tab there and puts everything behind it out of reach: a modal.
    Trapped,
    /// After every stop of the page, where the document holds a layer drawn over it, Tab walking out of it into the page and back: a layer that leaves the page usable.
    AfterPage,
    /// Right after the stops of the control it was [opened from](set_scope_owner), before whatever follows that control, as a disclosure's content follows its button: a layer holding what that control discloses. [After the page](Self::AfterPage) while it names none.
    AfterOwner,
}

/// Why a scope's focusables are out of reach, which the keyboard does not care about and a screen reader does.
///
/// Tab treats the two the same — neither is a stop — but they are opposite things to say out loud. A control inside a closed dialog is *not there*; a disabled one is there and unavailable, and a reader that omitted it would leave the user wondering where the button went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScopeReason {
    /// The scope's content is not shown, such as a closed dialog: the controls are not there.
    NotShowing,
    /// The scope's content is shown but unavailable: the controls are there and disabled.
    Disabled,
}

/// One entry in the tab order.
struct Entry {
    id: FocusId,
    /// The widget's layout node, which is what makes reachability answerable. `None` for a focus id that belongs to no widget (the dismiss stack takes one as a token).
    node: Option<NodeId>,
    role: Role,
    stop: Stop,
    /// For a control [presented](register_presented) by another, how its owner moves its cursor onto it: what asking to focus it does, since it never holds focus itself.
    reach: Option<KeptHandler>,
    /// What the control does when it is asked to act rather than pressed or keyed. See [`perform`].
    actions: Actions,
    /// For a scroll area, whether its content can scroll now: it is a stop only then, and only while no stop inside it is reachable. See [`register_scroller`].
    scrolls: Option<Rc<dyn Fn() -> bool>>,
    /// A checked state, for the controls that have one. A closure and not a flag, for the same reason "reachable" is one: a checkbox toggles without being rebuilt, and a reader asking a moment later has to get the answer that is true then.
    toggled: Option<Rc<dyn Fn() -> Toggled>>,
    value: Option<Rc<dyn Fn() -> Option<Value>>>,
    help: Help,
    orientation: Option<Rc<dyn Fn() -> Option<Axis>>>,
    outline: Outline,
    active_descendant: Option<Rc<dyn Fn() -> Option<FocusId>>>,
    controls: Option<Rc<dyn Fn() -> Option<FocusId>>>,
    described_by: Option<Rc<dyn Fn() -> Option<NodeId>>>,
    /// The keys the widget says it keeps in place of its role's, for the state it is in. See [`declare_keys`].
    declared: Option<DeclaredKeys>,
    /// What answers for this entry's keyboard while it holds focus. See [`delegate_keyboard`].
    keyboard: Option<Rc<dyn Keyboard>>,
    /// Where a widget that takes text has its caret, for the input method composing into it. See [`crate::peek_ime_target`].
    ime_target: Option<ImeTargetSource>,
    /// Where the caret and the selection of a field are, in the characters it shows. See [`set_text_selection`].
    text_selection: Option<Rc<dyn Fn() -> TextSelection>>,
    /// Where the lines of a field's text begin as it is laid out. See [`set_line_starts`].
    line_starts: Option<Rc<dyn Fn() -> Vec<usize>>>,
    /// Where it stands among the words of the paragraph on `node`, for a link there, which has no box of its own. See [`register_among_words`].
    among_words: Option<Rc<dyn AmongWords>>,
}

/// Where a link among a paragraph's words is, asked of the paragraph as it stands now. See [`register_among_words`].
pub(crate) trait AmongWords {
    /// Which of the paragraph's links it is.
    fn nth(&self) -> usize;

    /// How many boxes are set among the words before it.
    fn boxes_before(&self) -> usize;

    /// Its index among the paragraph's spans, as a document names it.
    fn run(&self) -> u32;

    /// Where its words are drawn, a rect for each line they are broken over, in the space the paragraph is laid out in.
    fn rects(&self) -> Vec<Rect>;
}

/// The one of a group's controls that is its stop, which every control of the group asks for and which the group goes over all of them to answer.
#[derive(Clone)]
pub(crate) struct GroupStop {
    /// Works it out as things stand now.
    pub(crate) now: Rc<dyn Fn() -> Option<FocusId>>,
    /// The same read reactively, worked out once for every control that follows it.
    pub(crate) followed: Rc<dyn Fn() -> Option<FocusId>>,
}

/// How a reading of whether controls are stops asks the groups they are in.
enum Asking {
    /// Now, for an order taken at the moment it is asked for, each group once.
    Now(RefCell<Vec<(GroupStop, Option<FocusId>)>>),
    /// Following each group, for a control that says of itself whether it is a stop.
    Followed,
}

impl Asking {
    fn now() -> Self {
        Self::Now(RefCell::default())
    }

    fn stop_of(&self, group: &GroupStop) -> Option<FocusId> {
        let answers = match self {
            Self::Now(answers) => answers,
            Self::Followed => return (group.followed)(),
        };
        let is_it = |(asked, _): &&(GroupStop, _)| Rc::ptr_eq(&asked.now, &group.now);
        let answered = answers.borrow().iter().find(is_it).map(|&(_, stop)| stop);
        answered.unwrap_or_else(|| {
            let stop = (group.now)();
            answers.borrow_mut().push((group.clone(), stop));
            stop
        })
    }
}

/// Whether Tab stops at an entry, and whether the entry may hold focus at all.
#[derive(Clone)]
enum Stop {
    Always,
    /// A control driven some other way that still has to be announced: the rows of a menu answer to arrow keys, and putting each one in the tab order would make Tab walk a list the user opened precisely so as not to. It never holds focus.
    Never,
    /// A part of the control it is built inside, reached by that control: see [`ReachedBy::Control`]. It never holds focus.
    Part,
    /// A control that holds focus whenever it is given it and is a stop only while `is_stop` reads true: one of several panels of a control of which only the one holding its keyboard is a stop.
    While(Rc<dyn Fn() -> bool>),
    /// A control that holds focus whenever it is given it and is a stop only while it is the one its group answers: an item of a [`RovingGroup`](crate::RovingGroup), so the group is one stop however many items it has.
    Among(GroupStop),
    /// A box that holds focus when it is given it and is never a stop: a dialog holding nothing to start on, which takes the keyboard itself as it opens. See [`register_given`].
    Given,
}

impl Stop {
    fn holds_focus(&self) -> bool {
        !matches!(self, Self::Never | Self::Part)
    }

    fn is_stop(&self, id: FocusId, asking: &Asking) -> bool {
        match self {
            Self::Always => true,
            Self::Never | Self::Part | Self::Given => false,
            Self::While(is_stop) => is_stop(),
            Self::Among(group) => asking.stop_of(group) == Some(id),
        }
    }

    /// Whether the entry is ever a stop, as a scroll area asks of what sits inside it.
    fn may_stop(&self) -> bool {
        !matches!(self, Self::Never | Self::Part | Self::Given)
    }
}

/// How a control that is no Tab stop of its own is reached, as [`register_presented`] registers one.
#[derive(Clone)]
pub enum ReachedBy {
    /// The cursor of the owner that presents it, as a toolbar's item or a tree's row: the handler moves that cursor onto the control, and is what a reader moving to it runs.
    Owner(KeptHandler),
    /// The control it is a part of, as a text input's clear button or a number input's step buttons: that control does from the keyboard what the part does, so nothing moves to the part, and a reader presses it where it is.
    Control,
}

impl<F: Fn() + 'static> From<F> for ReachedBy {
    fn from(reach: F) -> Self {
        Self::Owner(KeptHandler::from(reach))
    }
}

pub(crate) type ImeTargetSource = Rc<dyn Fn() -> Option<platform_core::ImeTarget>>;

/// What a reader's [`AccessAction`] asks of a control, and an activation key its own key handler left alone asks too. See [`perform`].
pub use platform_core::{AccessAction, TextSelection};

/// Which way an [`AccessAction::Increment`] or [`AccessAction::Decrement`] moves a value control. See [`set_stepping`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Moves the value toward its maximum.
    Increment,
    /// Moves the value toward its minimum.
    Decrement,
}

type Assign = Rc<dyn Fn(&Value) -> bool>;

/// The handlers a control registered for the actions it answers; an action with none does nothing.
#[derive(Clone, Default)]
struct Actions {
    activate: Option<Rc<dyn Fn(PressedBy) -> bool>>,
    step: Option<Rc<dyn Fn(Step) -> bool>>,
    assign: Option<Assign>,
    select: Option<Rc<dyn Fn(TextSelection) -> bool>>,
}

impl Actions {
    fn support(&self) -> ActionSupport {
        ActionSupport {
            step: self.step.is_some(),
            set_value: self.assign.is_some(),
            set_selection: self.select.is_some(),
        }
    }
}

/// Per-surface keyboard-focus state: the id allocator, the focused-widget signal, and the tab order.
struct FocusState {
    next_id: FocusId,
    next_scope: u64,
    focused: RwSignal<Option<FocusId>>,
    // A signal, not a plain flag: Tab onto the widget just clicked moves this without moving `focused`, and a ring that missed it would be stale exactly when the keyboard took over.
    pointer_focus: RwSignal<bool>,
    // How many times a press gave focus. See [`keyboard_asks`].
    keyboard_asks: RwSignal<u32>,
    // What held focus as the pointer press under way began. See [`press_began`].
    before_press: Option<Option<FocusId>>,
    // A finger down on nothing that wants the keyboard, which may be tapping or about to scroll. See [`press_landed`].
    tapping_away: Option<TappingAway>,
    // Whether the focus held here only shows, the keyboard being in the tree around. See [`only_show`].
    only_shown: RwSignal<bool>,
    // In registration order; Tab walks it in document order (see `in_document_order`).
    order: Roster<FocusId, Entry>,
    // Regions that can hide their contents without unregistering them; consulted when stepping.
    scopes: Roster<ScopeId, Scope>,
    // The scopes on each box, which is how a box is asked about the scopes on its own ancestry alone.
    scopes_at: FxHashMap<NodeId, Vec<ScopeId>>,
    // The scopes that hold focus inside themselves while they show, in the order they registered.
    traps: Vec<ScopeId>,
    // The scopes of the layers drawn over the page, one for each overlay, in the order they registered.
    overlays: Vec<ScopeId>,
    // Whether each control asked about holds focus, as a signal of its own with the owner it lives in. See [`is_focused`].
    holding: FxHashMap<FocusId, (reactive_core::OwnerId, RwSignal<bool>)>,
    // The control the keyboard's cursor is shown on, and per control asked about a signal saying whether it is that one, with the owner it lives in. See [`show_cursor_on`].
    cursor_on: Option<FocusId>,
    cursor_marks: FxHashMap<FocusId, (reactive_core::OwnerId, RwSignal<bool>)>,
    // A generation per control whose node was tracked, bumped when it gains the node it registered without or leaves the order, with the owner it lives in. See [`use_node_of`].
    placed: FxHashMap<FocusId, (reactive_core::OwnerId, RwSignal<u64>)>,
    // Whether focus is at or inside each box asked about, as a signal of its own. See [`shows_focus_within`].
    within: BoxSignals<bool>,
    // The boxes in `within` whose signal says focus is inside them now: every one of them is on the focused control's lineage, as it was when focus reached it.
    inside: Vec<NodeId>,
    // A set rather than a field on each entry, because it is the minority and the only kind anyone asks about.
    text_entries: FxHashSet<FocusId>,
    starts: FxHashSet<NodeId>,
    autofocused: FxHashMap<NodeId, Rc<dyn Fn() -> bool>>,
    // The boxes entered from the control around them, each with what hands the keyboard back to it. See [`mark_entered`].
    entered: FxHashMap<NodeId, KeptHandler>,
    // The boxes whose controls act on what held the keyboard before them. See [`mark_aside`].
    aside: FxHashMap<NodeId, Aside>,
    // Bumped as a box is said to hold such controls or no longer to, so what looks for the modal they are in looks again.
    aside_revision: RwSignal<u64>,
    // The last control to hold the keyboard that does not act on another, while it stands: what the controls that do act on. See [`use_acted_on`].
    acted_on: RwSignal<Option<FocusId>>,
    // What `acted_on` was before the control it is now, for a layer that hands the keyboard in as it is built, before its box can be marked.
    acted_on_before: Option<FocusId>,
    // Bumped when a gate or an ownership link is registered, so the guard re-reads an ancestry it could not have subscribed to yet.
    reach: RwSignal<u64>,
    // Bumped when an entry joins or leaves the order, so a scroll area re-reads whether a stop inside it takes its own away.
    roster: RwSignal<u64>,
    // Bumped when a scope is registered or withdrawn, so a caller asking whether a modal layer is up hears of one built after it asked.
    layers: RwSignal<u64>,
    guard_installed: bool,
    // The control the keyboard was taken from as it could hold it no more, until anything holds it or lets it go: Tab goes on from there. See [`guard_focus`].
    stranded: Option<FocusId>,
    // The one request still waiting for its batch to settle, stamped so a request that lost to a later give, blur or request does not act when it is finally judged.
    deferred: Option<(u64, FocusId)>,
    requests: u64,
    // Who the key being dispatched belongs to, fixed as its dispatch starts. See [`is_key_target`].
    keystroke: Option<Option<FocusId>>,
    // What stepping past either end of the tab order does. See [`set_boundary`].
    boundary: FocusBoundary,
    departed: Option<Travel>,
    // The focusable the latest request was for, when a step made it, and which way that step went.
    arrival: Option<(FocusId, Travel)>,
}

/// Which way the keyboard moved through the tab order: Tab, or Shift+Tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Travel {
    Forward,
    Backward,
}

impl FocusState {
    fn new(boundary: FocusBoundary) -> Self {
        Self {
            next_id: FocusId(1),
            next_scope: 1,
            focused: signal(None),
            // True until a key is pressed: focus a layer hands in as the surface first draws, before anyone used the keyboard, shows no ring.
            pointer_focus: signal(true),
            keyboard_asks: signal(0),
            before_press: None,
            tapping_away: None,
            order: Roster::default(),
            scopes: Roster::default(),
            scopes_at: FxHashMap::default(),
            traps: Vec::new(),
            overlays: Vec::new(),
            holding: FxHashMap::default(),
            cursor_on: None,
            cursor_marks: FxHashMap::default(),
            placed: FxHashMap::default(),
            within: BoxSignals::default(),
            inside: Vec::new(),
            text_entries: FxHashSet::default(),
            starts: FxHashSet::default(),
            autofocused: FxHashMap::default(),
            entered: FxHashMap::default(),
            aside: FxHashMap::default(),
            aside_revision: signal(0),
            acted_on: signal(None),
            acted_on_before: None,
            reach: signal(0),
            roster: signal(0),
            layers: signal(0),
            guard_installed: false,
            stranded: None,
            only_shown: signal(false),
            deferred: None,
            requests: 0,
            keystroke: None,
            boundary,
            departed: None,
            arrival: None,
        }
    }

    fn entry(&self, id: FocusId) -> Option<&Entry> {
        self.order.get(id)
    }

    fn entry_mut(&mut self, id: FocusId) -> Option<&mut Entry> {
        self.order.get_mut(id)
    }

    fn withdraw_scope(&mut self, id: ScopeId) -> Option<Scope> {
        let scope = self.scopes.remove(id)?;
        if let Some(on_node) = self.scopes_at.get_mut(&scope.node) {
            on_node.retain(|at| *at != id);
            if on_node.is_empty() {
                self.scopes_at.remove(&scope.node);
            }
        }
        self.traps.retain(|at| *at != id);
        self.overlays.retain(|at| *at != id);
        Some(scope)
    }
}

reactive_core::surface_local! {
    /// Per-surface focus state. The runner activates each surface's [`FocusContext`] around its build/event/frame, so focus never crosses windows.
    slot FOCUS: FocusState = FocusState::new(FocusBoundary::Wrap);
    access with_focus, with_focus_ref;
    context FocusContext;
}

/// The active surface's focused-widget signal, cloned out of the slot so callers never hold the slot borrow across a `.set()` — its flush re-enters the slot when an effect reads [`current`].
fn focused_signal() -> RwSignal<Option<FocusId>> {
    with_focus_ref(|s| s.focused)
}

/// Allocates a fresh focus id for a focusable widget.
pub fn next_id() -> FocusId {
    with_focus(|s| {
        let id = s.next_id;
        s.next_id = FocusId(id.0 + 1);
        id
    })
}

/// The currently focused widget, or `None`. Reactive: reading this inside a `view()` re-renders the caller when focus changes.
pub fn current() -> Option<FocusId> {
    focused_signal().get()
}

/// Whether `id` currently holds focus. Reactive, like [`current`], but the caller runs again only when `id` gains or loses focus, not whenever focus moves between two other controls: what keeps a move of focus on a page of thousands of controls to the two it moved between.
pub fn is_focused(id: FocusId) -> bool {
    match holding(id) {
        Some(held) => held.get(),
        None => current() == Some(id),
    }
}

/// Leaves the control focused here showing it while the keyboard is in the tree around: it draws as it did and is where the keyboard lands on coming back, and a reader is told it is not focused. Until focus moves here, or [`take_keyboard`] says the keyboard came back.
pub(crate) fn only_show() {
    with_focus_ref(|s| s.only_shown).set_if_changed(focused_signal().peek().is_some());
}

/// Ends what [`only_show`] began: the control focused here holds the keyboard.
pub(crate) fn take_keyboard() {
    with_focus_ref(|s| s.only_shown).set_if_changed(false);
}

/// Whether the focus held here only shows, read without subscribing. See [`only_show`].
pub(crate) fn is_only_shown() -> bool {
    with_focus_ref(|s| s.only_shown).peek()
}

/// Whether `id` is what a reader is told the keyboard is on: [`is_focused`], unless that [only shows](only_show). Reactive, like it.
pub(crate) fn is_told_focused(id: FocusId) -> bool {
    is_focused(id) && !with_focus_ref(|s| s.only_shown).get()
}

/// Moves focus to `new`, telling the controls it leaves and reaches and whoever follows focus as a whole.
fn set_focused(new: Option<FocusId>) {
    let focused = focused_signal();
    let old = focused.peek();
    if old == new {
        return;
    }
    crate::pending_keys::end();
    let (left, reached) = with_focus_ref(|s| {
        let of = |id: Option<FocusId>| id.and_then(|id| s.holding.get(&id).map(|(_, held)| *held));
        (of(old), of(new))
    });
    let (acted_on, only_shown) = with_focus_ref(|s| (s.acted_on, s.only_shown));
    let acts_on = match new {
        Some(id) if acts_on_another(id) => acted_on.peek(),
        Some(id) => Some(id),
        None => acted_on.peek().filter(|kept| old != Some(*kept)),
    };
    if acts_on != acted_on.peek() {
        with_focus(|s| s.acted_on_before = acted_on.peek());
    }
    let lineage: Vec<NodeId> = new
        .and_then(node_of)
        .map(|node| crate::input_region::lineage(node).collect())
        .unwrap_or_default();
    let (vacated, entered) = with_focus(|s| {
        s.stranded = None;
        let (stays, vacated): (Vec<NodeId>, Vec<NodeId>) = std::mem::take(&mut s.inside)
            .into_iter()
            .partition(|node| lineage.contains(node));
        let entered: Vec<NodeId> = lineage
            .iter()
            .copied()
            .filter(|node| s.within.get(*node).is_some() && !stays.contains(node))
            .collect();
        s.inside = stays.into_iter().chain(entered.iter().copied()).collect();
        let signal_of = |node: &NodeId| s.within.get(*node);
        (
            vacated.iter().filter_map(signal_of).collect::<Vec<_>>(),
            entered.iter().filter_map(signal_of).collect::<Vec<_>>(),
        )
    });
    reactive_core::batch(|| {
        focused.set(new);
        only_shown.set_if_changed(false);
        acted_on.set_if_changed(acts_on);
        if let Some(left) = left {
            left.set(false);
        }
        if let Some(reached) = reached {
            reached.set(true);
        }
        for inside in vacated {
            inside.set(false);
        }
        for inside in entered {
            inside.set(true);
        }
    });
}

/// The signal saying whether focus is at or inside `node`, made the first time anyone asks.
fn within(node: NodeId) -> RwSignal<bool> {
    if let Some(inside) = with_focus_ref(|s| s.within.get(node)) {
        return inside;
    }
    let holds = focused_signal()
        .peek()
        .and_then(node_of)
        .is_some_and(|at| crate::input_region::is_inside(at, node));
    let made = box_signals::made_for(node, holds);
    let inside = made.signal;
    box_signals::dispose(with_focus(|s| {
        if holds && !s.inside.contains(&node) {
            s.inside.push(node);
        }
        s.within.keep(node, made)
    }));
    inside
}

/// Frees every signal [`within`] made, for a layout runtime being replaced: the next tree is handed the same box ids.
fn forget_within() {
    box_signals::dispose(with_focus(|s| {
        s.inside.clear();
        s.within.take_all()
    }));
}

/// The signal saying whether `id` holds focus, made the first time anyone asks and kept until `id` leaves the order; `None` for an id not in the order.
fn holding(id: FocusId) -> Option<RwSignal<bool>> {
    let (registered, held) =
        with_focus_ref(|s| (s.order.contains(id), s.holding.get(&id).copied()));
    if let Some((_, held)) = held {
        return Some(held);
    }
    if !registered {
        return None;
    }
    let holds = focused_signal().peek() == Some(id);
    // Owned apart from whoever asks first, which may be a view re-run and disposed long before `id` leaves.
    let scope = reactive_core::root_scope();
    let held = signal(holds);
    let owner = scope.id();
    drop(scope);
    with_focus(|s| s.holding.insert(id, (owner, held)));
    Some(held)
}

/// Whether the key being dispatched is `id`'s to handle: `id` held focus when the key arrived. Outside a key's dispatch, whether `id` holds focus now.
///
/// What a widget gates its keys on, rather than [`is_focused`]. Keys are offered to every widget in turn, so a handler that moves focus — `/` taking the caret to a search field — would otherwise hand the rest of that same keystroke to the widget it just focused, which then types the `/` it was summoned by.
pub fn is_key_target(id: FocusId) -> bool {
    key_target() == Some(id)
}

/// Who the key being dispatched belongs to, or who holds focus now outside a key's dispatch.
fn key_target() -> Option<FocusId> {
    with_focus_ref(|s| s.keystroke).unwrap_or_else(current)
}

/// The box of [`key_target`] and every box around it, innermost first, a layer being inside the box it is [owned by](set_scope_owner) wherever it was declared: the way a key climbs through the commands bound around the focus.
pub(crate) fn way_from_key_target() -> Vec<NodeId> {
    key_target()
        .and_then(node_of)
        .map(|node| way_up(node, crate::input_region::logical_parent))
        .unwrap_or_default()
}

/// The box `node` and every box around it as [`way_from_key_target`] climbs them, read reactively: the caller runs again when one of them is hung elsewhere or a layer is given another owner.
pub(crate) fn use_way_from(node: NodeId) -> Vec<NodeId> {
    with_focus_ref(|s| s.layers).get();
    way_up(node, crate::input_region::use_logical_parent)
}

fn way_up(node: NodeId, parent: fn(NodeId) -> Option<NodeId>) -> Vec<NodeId> {
    let mut way = vec![node];
    while let Some(up) = way
        .last()
        .and_then(|at| scope_owner_at(*at).or_else(|| parent(*at)))
        .filter(|up| !way.contains(up))
    {
        way.push(up);
    }
    way
}

/// The box the scope on `node` is owned by, while that box stands.
fn scope_owner_at(node: NodeId) -> Option<NodeId> {
    with_focus_ref(|s| {
        s.scopes_at
            .get(&node)?
            .iter()
            .find_map(|id| s.scopes.get(*id)?.owner)
    })
    .filter(|owner| crate::context::layout_signal(*owner).is_some())
}

/// Delivers `event` through `walk`, the outermost delivery fixing who a key belongs to ([`is_key_target`]) for as long as it lasts: through the layers over the surface, then through its tree and the commands bound on it.
pub(crate) fn deliver(event: &Event, walk: impl FnOnce() -> EventResult) -> EventResult {
    let keyed = matches!(
        event,
        Event::KeyPressed(_)
            | Event::KeyReleased { .. }
            | Event::Ime(_)
            | Event::SelectionMoved { .. }
            | Event::Paste { .. }
            | Event::Delete { .. }
    );
    let held = focused_signal().peek();
    let outermost = keyed
        && with_focus(|s| match s.keystroke {
            Some(_) => false,
            None => {
                s.keystroke = Some(held);
                true
            }
        });
    if !outermost {
        return walk();
    }
    let _guard = KeystrokeGuard;
    walk()
}

struct KeystrokeGuard;

/// Says the pointer took over from the keyboard without moving focus: focus shows no ring from then on, until the next key brings it back.
///
/// Every press says so, with any button and by a mouse or a finger alike, wherever it lands, on a control, on a layer drawn over the page or on nothing, as [`dispatch_overlays`](crate::dispatch_overlays) has each one say before anything hears it: a tap on a row of a list that holds focus, which moves only the list's cursor, hides the ring as a tap on a control does, and focus [passed on](pass_to) from there, as a menu a press opens takes it and a pick in it hands it back, shows none either. A list moving its cursor under the pointer says so too: a ring left on the row the keyboard was on while the pointer walks the others says the keyboard is somewhere it is not.
pub fn pointer_took_over() {
    set_pointer_focus(true);
}

/// Says the keyboard took over from the pointer: focus shows its ring from then on, as `:focus-visible` does after a keystroke, until the next press takes it away.
///
/// Every key pressed says so, wherever it goes, to the control that holds focus, to a command or to a layer it closes, as [`dispatch_overlays`](crate::dispatch_overlays) has each one say before anything hears it: a menu opened with a press and closed with Escape, or picked from with Enter, gives focus back with its ring.
///
/// A modifier or a lock key pressed alone does not: Shift held for Shift+click, Control for Control+click or for a shortcut, or Caps Lock, says nothing about where focus goes, and the key it is held with says so itself. Shift, Control, Alt and Meta reach a surface only as [`Event::ModifiersChanged`], never as a key, so the lock key is the one left to tell apart here.
pub(crate) fn keyboard_took_over(key: &Key) {
    if !is_modifier_or_lock(key) {
        set_pointer_focus(false);
    }
}

pub(crate) fn is_modifier_or_lock(key: &Key) -> bool {
    matches!(key, Key::Named(NamedKey::CapsLock))
}

impl Drop for KeystrokeGuard {
    fn drop(&mut self) {
        with_focus(|s| s.keystroke = None);
    }
}

// The three commands below `peek` the signal they write: an effect may well issue one ("focus the selected row's field"), and a reactive read would subscribe it to the focus it sets, taking focus straight back on the next change anywhere. Same rule as `ScrollViewport::reveal`.

/// Gives focus to `id`: a no-op if it already holds it, or if it cannot hold it now, being disabled or in a subtree that takes no input, though one disabled or hidden when asked is judged again once its batch settles.
///
/// A [presented](register_presented) control never holds focus: asking for one moves its owner's cursor onto it instead, and leaves focus with the owner.
pub fn request(id: FocusId) {
    take(id, false);
}

/// [`request`] for focus a *tap* is giving, which is the one case that should not draw a focus ring.
///
/// The distinction CSS spent years arriving at as `:focus-visible`. A ring on every click is noise — the user already knows where they clicked — and the ring drawn anyway is why so many stylesheets turn outlines off altogether, taking the keyboard's only cue with them. Focus taken any other way (Tab, or an application focusing something itself) shows it.
///
/// It asks for the on-screen keyboard even for the control that already holds focus, since the person may have put the keyboard away ([`ImeTarget::asks`](platform_core::ImeTarget::asks)).
pub fn request_from_pointer(id: FocusId) {
    take_as_pressed(id);
    ask_for_keyboard();
}

/// [`request_from_pointer`] for a press that may yet turn out to scroll or to select, which asks for the on-screen keyboard only once it is let go as a tap.
pub(crate) fn take_as_pressed(id: FocusId) {
    take(id, true);
}

/// Said of every press that gives focus rather than only of one on the control that holds it: a finger lifted on a field's frame takes focus from the field before the frame hands it back.
fn ask_for_keyboard() {
    let asks = with_focus_ref(|s| s.keyboard_asks);
    asks.set(asks.peek().wrapping_add(1));
}

/// Reactive: how many times a press gave focus, to a control that held it already or not. See [`ImeTarget::asks`](platform_core::ImeTarget::asks).
pub(crate) fn keyboard_asks() -> u32 {
    with_focus_ref(|s| s.keyboard_asks).get()
}

/// [`request`] for focus moved on from where it is, the way it is held there: showing its ring only if the focus it takes over does, which follows the last press or key, as a menu hands the keyboard from one of its panels to the next whether a press or a key opened that panel, and as the owner of a row takes it back whether a tap or Enter pressed the row.
pub fn pass_to(id: FocusId) {
    take(id, pointer_focus_signal().peek());
}

fn take(id: FocusId, from_pointer: bool) {
    take_arriving(id, from_pointer, None);
}

/// Only the latest word on focus counts: a request judged after its batch settles acts only if nothing gave, released or requested focus since it was made.
fn take_arriving(id: FocusId, from_pointer: bool, travel: Option<Travel>) {
    crate::pointer_trace::keyboard_asked_for(id);
    if !holds_focus(id) {
        let found = with_focus_ref(|s| s.entry(id).map(|e| (e.node, e.reach.clone())));
        if let Some((node, Some(reach))) = found
            && reachable(node)
        {
            reach.run();
        }
        return;
    }
    with_focus(|s| s.arrival = travel.map(|travel| (id, travel)));
    if !refuses(id) {
        give(id, from_pointer);
        return;
    }
    let request = with_focus(|s| {
        s.requests += 1;
        s.deferred = Some((s.requests, id));
        s.requests
    });
    let surface = reactive_core::current_surface();
    reactive_core::after_settle(move || {
        // The id is only meaningful in the surface that minted it, and that surface may be gone by now.
        if reactive_core::current_surface() != surface {
            return;
        }
        let current = with_focus(|s| match s.deferred {
            Some((pending, _)) if pending == request => s.deferred.take().is_some(),
            _ => false,
        });
        if current && is_registered(id) && !refuses(id) {
            give(id, from_pointer);
        }
    });
}

fn supersede_deferred() {
    with_focus(|s| s.deferred = None);
}

fn refuses(id: FocusId) -> bool {
    reactive_core::untrack(|| node_of(id).is_some_and(cannot_hold))
}

/// Whether the control on `node` cannot hold the keyboard now: it takes no input, itself or through a box around it, or it is disabled. Reactive in what disables it.
fn cannot_hold(node: NodeId) -> bool {
    !crate::input_region::receives_input(node) || disabled_at(node)
}

/// Whether `id` may hold focus: anything but a control another one drives, which Tab does not stop at either.
fn holds_focus(id: FocusId) -> bool {
    with_focus_ref(|s| s.entry(id).is_none_or(|e| e.stop.holds_focus()))
}

/// Whether the registered control `id` is one that takes the keyboard itself, as a field, a slider or a select is, even while it is disabled: no [presented](register_presented) control, which an owner's cursor or the control it is a part of drives. What tells a box around controls it did not build whether one of them keeps the keyboard of its own.
pub fn takes_focus(id: FocusId) -> bool {
    with_focus_ref(|s| s.entry(id).is_some_and(|e| e.stop.holds_focus()))
}

fn give(id: FocusId, from_pointer: bool) {
    if !holds_focus(id) {
        return;
    }
    supersede_deferred();
    guard_focus();
    set_pointer_focus(from_pointer);
    if focused_signal().peek() != Some(id) {
        set_focused(Some(id));
        if !from_pointer {
            reveal_focused(id);
        }
    }
}

/// Brings the box `id` stands on, or the words of a link that has none, into view in every scroll it sits in, as focus arriving from the keyboard or from the application does: a control the pointer pressed is already under it. A box not laid out yet has nowhere to be brought to, and is left where it is.
///
/// A box larger than a view that already shows part of it is left where it is in that view: what of it the keyboard is on, such as an editor's caret, is the box's own to bring into view.
fn reveal_focused(id: FocusId) {
    let Some(node) = node_of(id) else {
        return;
    };
    reactive_core::untrack(|| {
        let laid_out = || layout_reactive::layout_signal(node).map(|rect| rect.peek());
        let Some(mut placed) = words_of(id).or_else(laid_out) else {
            return;
        };
        if placed.width <= 0.0 && placed.height <= 0.0 {
            return;
        }
        for viewport in crate::scroll_viewports_of(node) {
            let (x, y) = viewport.peek_offset();
            let view = viewport.rect().peek();
            let window = Rect::new(x, y, view.width, view.height);
            let fits = placed.width <= view.width && placed.height <= view.height;
            if fits || placed.intersect(window).is_none() {
                viewport.reveal_rect(placed, 0.0);
            }
            placed = viewport.around(placed);
        }
    });
}

/// The bounds of the words of the link `id`, in the space its paragraph is laid out in; `None` for a control with a box of its own, and for a link drawn nowhere.
pub(crate) fn words_of(id: FocusId) -> Option<Rect> {
    let link = with_focus_ref(|s| s.entry(id).and_then(|e| e.among_words.clone()))?;
    link.rects().into_iter().reduce(Rect::union)
}

/// The span the link `id` starts at among those of its paragraph; `None` for a control with a box of its own.
pub(crate) fn run_of(id: FocusId) -> Option<usize> {
    let link = with_focus_ref(|s| s.entry(id).and_then(|e| e.among_words.clone()))?;
    Some(link.run() as usize)
}

/// The layout node the control `id` stands on, while it is registered.
pub fn node_of(id: FocusId) -> Option<NodeId> {
    with_focus_ref(|s| s.entry(id).and_then(|e| e.node))
}

/// [`node_of`], read reactively: the caller runs again when `id` is registered, gains the node it was registered without, or leaves the order.
pub fn use_node_of(id: FocusId) -> Option<NodeId> {
    match placed(id) {
        Some(read) => read.get(),
        None => with_focus_ref(|s| s.roster).get(),
    };
    node_of(id)
}

/// The generation [`use_node_of`] follows for `id`, made the first time anyone asks and kept until `id` leaves the order; `None` for an id not in the order, which hears of its registration through the roster.
fn placed(id: FocusId) -> Option<RwSignal<u64>> {
    let (registered, read) = with_focus_ref(|s| (s.order.contains(id), s.placed.get(&id).copied()));
    if !registered {
        return None;
    }
    if let Some((_, read)) = read {
        return Some(read);
    }
    // Owned apart from whoever asks first, which may be a view re-run and disposed long before `id` leaves.
    let scope = reactive_core::root_scope();
    let read = signal(0u64);
    let owner = scope.id();
    drop(scope);
    with_focus(|s| s.placed.insert(id, (owner, read)));
    Some(read)
}

/// Tells whoever tracked `id`'s node that `id` has left the order, and frees the generation that told them.
fn forget_placed(id: FocusId) {
    if let Some((owner, read)) = with_focus(|s| s.placed.remove(&id)) {
        bump(read);
        reactive_core::dispose_owner(owner);
    }
}

/// Whether `id` holds focus *and* should show it. Reactive, like [`current`].
///
/// A text entry shows it however it was reached, as `:focus-visible` does for a field: the caret alone blinks out half the time, and a person who tapped a field is about to type into it.
pub fn is_focus_visible(id: FocusId) -> bool {
    is_focused(id)
        && (!pointer_focus_signal().get() || with_focus_ref(|s| s.text_entries.contains(&id)))
}

fn pointer_focus_signal() -> RwSignal<bool> {
    with_focus_ref(|s| s.pointer_focus)
}

fn set_pointer_focus(from_pointer: bool) {
    let flag = pointer_focus_signal();
    if flag.peek() != from_pointer {
        flag.set(from_pointer);
    }
}

/// Removes focus from `id`, but only if it currently holds it — so a widget blurring itself never steals focus away from another — and withdraws a request for `id` still waiting on its batch.
pub fn release(id: FocusId) {
    let held = focused_signal().peek() == Some(id);
    let pending = with_focus_ref(|s| s.deferred.is_some_and(|(_, waiting)| waiting == id));
    if held || pending {
        supersede_deferred();
    }
    drop_focus(id);
}

/// Takes the keyboard from a control that what is over it keeps out of reach, unless it is the one that was opened from.
pub(crate) fn release_shut_out() {
    let Some(id) = focused_signal().peek() else {
        return;
    };
    let node = node_of(id);
    if !reactive_core::untrack(|| Reach::around(node, true).admits(node)) {
        release(id);
    }
}

/// Hands the keyboard from `id`, if it holds it, to the nearest box around it that takes it back: a box [entered](mark_entered) from the control around it, which hands it to that control, or one [registered as given](register_given), such as the dialog it sits in, as [`pass_to`] does; it [releases](release) it where no such box is in reach. What a field does on Escape, so the next Escape reaches the grid whose cell the field stands in, or the layer it is in however that layer hears it.
pub fn hand_back(id: FocusId) {
    let around = node_of(id)
        .filter(|_| focused_signal().peek() == Some(id))
        .and_then(taken_back_around);
    match around {
        Some(TakenBack::Entered(leave)) => leave.run(),
        Some(TakenBack::Given(given)) => pass_to(given),
        None => release(id),
    }
}

/// What takes the keyboard back from a field that hands it back.
enum TakenBack {
    Entered(KeptHandler),
    Given(FocusId),
}

/// The innermost box around `node`, itself left out, that takes the keyboard back: one [entered](mark_entered) from the control around it, or one [registered as given](register_given) and in reach.
fn taken_back_around(node: NodeId) -> Option<TakenBack> {
    let given = given_in_reach();
    let entered = with_focus_ref(|s| s.entered.clone());
    crate::input_region::lineage(node).skip(1).find_map(|at| {
        if let Some(leave) = entered.get(&at) {
            return Some(TakenBack::Entered(leave.clone()));
        }
        given
            .iter()
            .find(|candidate| candidate.node == Some(at))
            .map(|candidate| TakenBack::Given(candidate.id))
    })
}

fn drop_focus(id: FocusId) {
    if focused_signal().peek() == Some(id) {
        set_focused(None);
    }
}

/// Takes the keyboard from the control that holds it once the batch in which it [can hold it no more](cannot_hold) settles, so an owner that moves it on by then keeps it, and remembers where it was, so the next Tab goes on from there rather than from the top. A box around it [entered](mark_entered) takes the keyboard back, as it does when the control goes.
fn guard_focus() {
    if with_focus_ref(|s| s.guard_installed) {
        return;
    }
    reactive_core::in_surface_world(|| {
        // Found and dropped in two runs: an effect that read the focused control and cleared it would wake itself.
        let stranded = memo(|| {
            with_focus_ref(|s| s.reach).get();
            let id = focused_signal().get()?;
            let node = node_of(id)?;
            if let Some(rect) = layout_reactive::layout_signal(node) {
                rect.get();
            }
            cannot_hold(node).then_some(id)
        });
        effect(move || {
            if let Some(id) = stranded.get() {
                reactive_core::after_settle(move || take_stranded(id));
            }
        });
        crate::focus_in_view::follow();
    });
    with_focus(|s| s.guard_installed = true);
}

fn take_stranded(id: FocusId) {
    if focused_signal().peek() != Some(id) || !refuses(id) {
        return;
    }
    let around = node_of(id).and_then(taken_back_around);
    set_focused(None);
    with_focus(|s| s.stranded = Some(id));
    if let Some(TakenBack::Entered(leave)) = around {
        leave.run();
    }
}

pub(crate) fn reach_changed() {
    if focused_signal().peek().is_none() {
        return;
    }
    let reach = with_focus_ref(|s| s.reach);
    reach.set(reach.peek().wrapping_add(1));
}

/// Takes the keyboard away when a press lands on nothing that wants it.
///
/// **The rule every platform has, and the one a toolkit cannot leave to its applications.** Focus was only ever *taken* here — by a tap on a focusable, by Tab — so a field kept the caret until something else asked for it, and clicking away from a form left it sitting there looking editable, eating the keys, and telling an application asking [`text_entry_focused`] that somebody was still typing.
///
/// Asked before the press is dispatched, so a focusable that is pressed takes focus back on its way through and only a press with no focusable under it clears anything. The test is the on-screen shape — where the widget is drawn rather than where it was laid out — so a field inside a scrolled viewport answers about the place the pointer actually is.
pub fn blur_from_pointer(x: f32, y: f32) {
    if current().is_some() && !lands_on_a_focusable(x, y) {
        clear();
    }
}

fn lands_on_a_focusable(x: f32, y: f32) -> bool {
    // Collected before the rects are asked for: reading layout under the focus borrow would hold one runtime across a call into another. A scroll area is left out: one that is a stop takes focus from the press itself, as it reaches it. So is a region announced around content, such as a tab panel, which nobody presses.
    let shapes: Vec<(NodeId, Option<Rc<dyn AmongWords>>)> = with_focus_ref(|s| {
        s.order
            .iter()
            .filter(|entry| entry.scrolls.is_none())
            .filter(|entry| entry.stop.holds_focus() || entry.role.is_control())
            .filter_map(|entry| Some((entry.node?, entry.among_words.clone())))
            .collect()
    });
    shapes.into_iter().any(|(node, link)| match link {
        None => crate::input_region::pointable(node, x, y),
        Some(link) => {
            crate::input_region::pointable(node, x, y)
                && link
                    .rects()
                    .into_iter()
                    .any(|rect| crate::input_region::is_drawn_at(node, rect, x, y))
        }
    })
}

/// A finger that landed at `from`, on nothing that wants the keyboard `held` by a control.
#[derive(Clone, Copy)]
struct TappingAway {
    from: (f32, f32),
    held: FocusId,
}

/// A primary press of `source` going down at `at`, before the tree hears it: a mouse on nothing that wants the keyboard takes it away at once ([`blur_from_pointer`]), and a finger as it [lifts](follow_tap), since until then it may be about to scroll the page under a field still being written in.
pub(crate) fn press_landed(source: &PointerSource, at: (f32, f32)) {
    let tapping_away = match source {
        PointerSource::Mouse => {
            blur_from_pointer(at.0, at.1);
            None
        }
        PointerSource::Touch { .. } => current()
            .filter(|_| !lands_on_a_focusable(at.0, at.1))
            .map(|held| TappingAway { from: at, held }),
    };
    with_focus(|s| s.tapping_away = tapping_away);
}

/// Hears a finger that [landed](press_landed) on nothing that wants the keyboard: lifted where it landed it takes the keyboard from the control that held it, unless the press moved it on, and moved away it scrolled and takes nothing.
pub(crate) fn follow_tap(event: &Event) {
    match event {
        Event::PointerMoved { x, y, .. } => {
            let (x, y) = (*x as f32, *y as f32);
            with_focus(|s| {
                s.tapping_away = s
                    .tapping_away
                    .filter(|tap| (x - tap.from.0).hypot(y - tap.from.1) <= TAP_SLOP);
            });
        }
        Event::PointerReleased { .. } => {
            let tap = with_focus(|s| s.tapping_away.take());
            if tap.is_some_and(|tap| focused_signal().peek() == Some(tap.held)) {
                clear();
            }
        }
        Event::FocusChanged { is_focused: false } => with_focus(|s| s.tapping_away = None),
        _ => {}
    }
}

/// Clears focus entirely, whoever holds it, and withdraws any request still waiting on its batch. The next Tab starts from the top.
pub fn clear() {
    supersede_deferred();
    with_focus(|s| s.acted_on_before = None);
    with_focus_ref(|s| s.acted_on).set_if_changed(None);
    with_focus(|s| s.stranded = None);
    if focused_signal().peek().is_some() {
        set_focused(None);
    }
}

/// Adds `id` to the tab order (at the end), if not already present, as a widget that says what it does with the keyboard — a text field registers as [`FocusKind::TextEntry`], which is what makes [`text_entry_focused`] answerable. A focusable widget calls this on creation; registration order is the traversal order.
pub fn register_as(id: FocusId, kind: FocusKind) {
    register_node(id, kind, None, default_role(kind), Stop::Always);
}

/// [`register_as`] for a widget that can say which layout node it is, which is what lets Tab skip it while it is not on screen. Every focusable widget should use this; the node-less forms remain for a focus id that stands for something other than a widget.
pub fn register_at(id: FocusId, kind: FocusKind, node: NodeId) {
    register_node(id, kind, Some(node), default_role(kind), Stop::Always);
}

/// [`register_at`] for a widget that is not simply "a thing you activate" — a checkbox, a tab, a slider. The role is what a screen reader says this is; see [`Role`].
pub fn register_with_role(id: FocusId, kind: FocusKind, node: NodeId, role: Role) {
    register_node(id, kind, Some(node), role, Stop::Always);
}

/// Registers a control that is announced but is not a Tab stop, because something else drives it.
///
/// The rows of a menu are the case: they answer to arrow keys and type-ahead, and a reader that could not see them would be handed an open menu it could not describe — while a Tab order containing every row would walk the user through a list they opened in order to *avoid* walking it.
///
/// It never holds focus. `reach` says what drives it: an owner's cursor, which a [`request`] for the control moves onto it, so a reader moving to a row leaves the keyboard with the list and the arrows carry on from that row; or the control it is a part of, which a request leaves where it is.
pub fn register_presented(id: FocusId, node: NodeId, role: Role, reach: impl Into<ReachedBy>) {
    match reach.into() {
        ReachedBy::Owner(reach) => {
            register_node(id, FocusKind::Widget, Some(node), role, Stop::Never);
            with_focus(|s| {
                if let Some(entry) = s.entry_mut(id) {
                    entry.reach = Some(reach);
                }
            });
        }
        ReachedBy::Control => register_node(id, FocusKind::Widget, Some(node), role, Stop::Part),
    }
}

/// Registers a box that holds focus when it is given it and is never a Tab stop, announced as `role`: a dialog holding nothing to start on, which [`pass_to_first_in`] hands the keyboard to itself, so its first Escape closes it rather than a tooltip of the first control inside.
///
/// Tab from it goes on to the next stop in reading order, the first one inside it, and Shift+Tab to the one before it. A press on it or a reader moving to it gives it focus, as either gives a control.
pub fn register_given(id: FocusId, node: NodeId, role: Role) {
    register_node(id, FocusKind::Widget, Some(node), role, Stop::Given);
}

/// Changes what the control `id` is announced as and leaves how the keyboard reaches it as it was: a [presented](register_presented) control that turns out to be a link is still reached through its owner.
pub(crate) fn announce_as(id: FocusId, role: Role) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.role = role;
        }
    });
}

/// Makes the control `id` a Tab stop only while `is_stop` reads true. It still takes focus whenever focus is given it, as a press or a reader moving to it does, and `is_stop` must then read true for it, so Tab leaves from the control that holds focus.
pub(crate) fn stop_while(id: FocusId, is_stop: impl Fn() -> bool + 'static) {
    set_stop(id, Stop::While(Rc::new(is_stop)));
}

/// Makes the control `id` a Tab stop only while `group` answers it. It takes focus as one given to [`stop_while`] does, and `group` must then answer it.
pub(crate) fn stop_among(id: FocusId, group: GroupStop) {
    set_stop(id, Stop::Among(group));
}

fn set_stop(id: FocusId, stop: Stop) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id)
            && entry.stop.holds_focus()
        {
            entry.stop = stop;
        }
    });
    roster_changed();
}

/// Declares what `id` does when it is [activated](AccessAction::Activate) without a pointer: the same code a tap on it runs, told what activated it and reporting whether there was anything to run.
pub fn set_activation(id: FocusId, activate: impl Fn(PressedBy) -> bool + 'static) {
    let activate: Rc<dyn Fn(PressedBy) -> bool> = Rc::new(activate);
    with_actions(id, |actions| actions.activate = Some(activate));
}

/// Declares how the value control `id` moves one [`Step`] up or down: the same code its arrow keys run, reporting whether the value could move.
pub fn set_stepping(id: FocusId, step: impl Fn(Step) -> bool + 'static) {
    let step: Rc<dyn Fn(Step) -> bool> = Rc::new(step);
    with_actions(id, |actions| actions.step = Some(step));
}

/// Declares how `id` takes a value it is [handed](AccessAction::SetValue) whole — the text a field is to hold, the reading a slider is to stand at — reporting whether it took it. A value of a kind the control does not hold is refused.
pub fn set_assignment(id: FocusId, assign: impl Fn(&Value) -> bool + 'static) {
    let assign: Assign = Rc::new(assign);
    with_actions(id, |actions| actions.assign = Some(assign));
}

/// Declares how the field `id` puts its caret or its selection where it is [asked to](AccessAction::SetSelection), reporting whether it moved them.
pub fn set_selecting(id: FocusId, select: impl Fn(TextSelection) -> bool + 'static) {
    let select: Rc<dyn Fn(TextSelection) -> bool> = Rc::new(select);
    with_actions(id, |actions| actions.select = Some(select));
}

fn with_actions(id: FocusId, change: impl FnOnce(&mut Actions)) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            change(&mut entry.actions);
        }
    });
}

/// Asks the control `id` to carry out `action` for the app, which is what presses a control it [activates](AccessAction::Activate) ([`PressedBy::App`]), reporting whether it did.
///
/// A control out of reach — disabled, inside a closed region or behind a modal — does nothing, as it would not answer a tap; nor does one that registered no handler for `action`. [`Focus`](AccessAction::Focus) and [`ScrollIntoView`](AccessAction::ScrollIntoView) need none: every control takes focus as [`request`] gives it, and is brought into view in every scroll it sits in.
pub fn perform(id: FocusId, action: AccessAction) -> bool {
    perform_by(id, action, PressedBy::App)
}

/// [`perform`] for `by`, which is what pressed the control an activation presses. The one route every such request takes: a reader's, a selection the platform moved by itself, a label's and an activation key the focused control's own handler left alone.
pub(crate) fn perform_by(id: FocusId, action: AccessAction, by: PressedBy) -> bool {
    let found = with_focus_ref(|s| s.entry(id).map(|e| (e.node, e.actions.clone())));
    let Some((node, actions)) = found else {
        return false;
    };
    if !reachable(node) {
        return false;
    }
    match action {
        AccessAction::Focus => {
            request(id);
            true
        }
        AccessAction::Activate => actions.activate.is_some_and(|activate| activate(by)),
        AccessAction::Increment => actions.step.is_some_and(|step| step(Step::Increment)),
        AccessAction::Decrement => actions.step.is_some_and(|step| step(Step::Decrement)),
        AccessAction::SetValue(value) => actions.assign.is_some_and(|assign| assign(&value)),
        AccessAction::SetSelection(selection) => {
            actions.select.is_some_and(|select| select(selection))
        }
        AccessAction::ScrollIntoView => {
            node.is_some_and(|node| scroll_into_view(node, words_of(id)))
        }
    }
}

/// Activates the control `id` for `by`, which focuses it first, as a tap does, reporting whether it did anything.
pub(crate) fn press_by(id: FocusId, by: PressedBy) -> bool {
    focus_for_press(id);
    perform_by(id, AccessAction::Activate, by)
}

/// Focuses the control `id` for a press made somewhere else than on it, on its caption or its frame: its ring shows, and it asks for the on-screen keyboard as a tap on the control itself does.
pub(crate) fn focus_for_press(id: FocusId) {
    if perform(id, AccessAction::Focus) {
        ask_for_keyboard();
    }
}

/// Brings `node`, or its `words` where only they are asked for, into view in every scroll it sits in, each moving no further than it has to.
pub(crate) fn scroll_into_view(node: NodeId, words: Option<Rect>) -> bool {
    let Some(laid_out) = layout_reactive::layout_signal(node) else {
        return false;
    };
    let mut held = words.unwrap_or_else(|| laid_out.peek());
    for (nth, viewport) in crate::scroll_viewports_of(node).iter().enumerate() {
        match (nth, words) {
            (0, None) => viewport.reveal(node, 0.0),
            _ => viewport.reveal_rect(held, 0.0),
        }
        held = viewport.around(held);
    }
    true
}

/// Registers a link among the words of the paragraph on `node`, a stop in the place `among_words` says it stands in. It is a link of the document's own rather than a control the paragraph is, so the paragraph stays words to a selection and to a reader, which meets the link among them.
pub(crate) fn register_among_words(id: FocusId, node: NodeId, among_words: Rc<dyn AmongWords>) {
    let link = Role::Link(renderer_core::Link::default());
    register_node(id, FocusKind::Widget, Some(node), link, Stop::Always);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.among_words = Some(among_words);
        }
    });
}

/// The link the document's own focus landed on among the words of the text whose box is `box_id`, at its span `run`, as [`follow_box`] follows a box (see [`Event::RunFocused`]), reporting whether Telar's focus changed.
pub fn follow_run(box_id: renderer_core::ElementId, run: u32) -> bool {
    let found = with_focus_ref(|s| {
        s.order
            .iter()
            .filter(|e| e.node.is_some_and(|node| u64::from(node) == box_id.0))
            .find(|e| e.among_words.as_ref().is_some_and(|link| link.run() == run))
            .map(|e| e.id)
    });
    match found {
        Some(id) if focused_signal().peek() != Some(id) => {
            request(id);
            true
        }
        _ => false,
    }
}

/// Every link among the words of a paragraph in the order, by that paragraph's box and which of its links it is.
pub(crate) fn links_among_words() -> FxHashMap<(NodeId, usize), FocusId> {
    with_focus_ref(|s| {
        s.order
            .iter()
            .filter_map(|e| Some(((e.node?, e.among_words.as_ref()?.nth()), e.id)))
            .collect()
    })
}

/// Registers a scroll area as a stop of its own, so the keyboard can scroll it — but only while `scrolls` reads true and no stop inside `node` is reachable, or while it holds focus.
///
/// A region that holds controls is scrolled by moving through them, and a stop of its own there would be one more Tab between the field above it and the first control in it. One that holds only text has nothing else the keyboard could reach it by. Holding focus keeps it a stop, so content that grows a control or shrinks to fit never takes focus from under the keyboard.
pub(crate) fn register_scroller(id: FocusId, node: NodeId, scrolls: impl Fn() -> bool + 'static) {
    register_node(
        id,
        FocusKind::Widget,
        Some(node),
        Role::ScrollArea,
        Stop::Always,
    );
    let scrolls: Rc<dyn Fn() -> bool> = Rc::new(scrolls);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.scrolls = Some(scrolls);
        }
    });
}

/// Makes the scroll area `id` the control `role` itself, rather than a stop that only scrolls: it is then a stop whether or not its content overflows, and whatever sits inside it no longer takes the stop away.
pub(crate) fn host_scroller(id: FocusId, role: Role) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.role = role;
            entry.scrolls = None;
        }
    });
    roster_changed();
}

/// Makes the control [`host_scroller`] declared one that is announced and never holds focus, as [`register_presented`] registers one: the list a combobox opens, which the combobox keeps the keyboard for.
pub(crate) fn present_scroller(id: FocusId) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.stop = Stop::Never;
        }
    });
}

/// What a widget is taken to be when it has not said: the reading that matches what the keyboard does with it.
fn default_role(kind: FocusKind) -> Role {
    match kind {
        FocusKind::Widget => Role::Button,
        FocusKind::TextEntry => Role::TextInput,
    }
}

fn register_node(id: FocusId, kind: FocusKind, node: Option<NodeId>, role: Role, stop: Stop) {
    let mut gained = false;
    let joined = with_focus(|s| {
        let joined = match s.entry_mut(id) {
            // Re-registering only adds knowledge: a widget that learns its node later keeps its place.
            Some(existing) => {
                gained = existing.node.is_none() && node.is_some();
                existing.node = existing.node.or(node);
                // A re-registration repeating the default has said nothing, and must not overwrite a declared role.
                if role != default_role(kind) {
                    existing.role = role;
                }
                if !stop.holds_focus() {
                    existing.stop = stop;
                }
                false
            }
            None => {
                s.order.push(
                    id,
                    Entry {
                        id,
                        node,
                        role,
                        stop,
                        reach: None,
                        actions: Actions::default(),
                        scrolls: None,
                        toggled: None,
                        value: None,
                        help: Help::default(),
                        orientation: None,
                        outline: Outline::default(),
                        active_descendant: None,
                        controls: None,
                        described_by: None,
                        declared: None,
                        keyboard: None,
                        ime_target: None,
                        text_selection: None,
                        line_starts: None,
                        among_words: None,
                    },
                );
                true
            }
        };
        if kind == FocusKind::TextEntry {
            s.text_entries.insert(id);
        }
        joined
    });
    if joined {
        roster_changed();
    }
    if gained && let Some((_, read)) = with_focus_ref(|s| s.placed.get(&id).copied()) {
        bump(read);
    }
}

fn roster_changed() {
    bump(with_focus_ref(|s| s.roster));
}

fn layers_changed() {
    bump(with_focus_ref(|s| s.layers));
}

fn bump(revision: RwSignal<u64>) {
    if revision.is_alive() {
        revision.set(revision.peek().wrapping_add(1));
    }
}

/// Declares a region whose focusables are only reachable while `showing` reads true, walked by Tab as `walked` says while it is up.
///
/// The counterpart of the pointer barrier an overlay already puts up. Without it the tab order is a list built when widgets were *constructed*, which says nothing about what is on screen now: a region hidden but still built leaves its fields as Tab stops, and a dialog that is open does not stop Tab walking out behind it.
pub fn register_scope(
    node: NodeId,
    showing: impl Fn() -> bool + 'static,
    walked: Walked,
) -> ScopeId {
    register_scope_because(node, showing, walked, ScopeReason::NotShowing)
}

/// [`register_scope`] for a region that says *why* its focusables are out of reach. See [`ScopeReason`].
pub fn register_scope_because(
    node: NodeId,
    showing: impl Fn() -> bool + 'static,
    walked: Walked,
    reason: ScopeReason,
) -> ScopeId {
    let id = with_focus(|s| {
        let id = ScopeId(s.next_scope);
        s.next_scope += 1;
        s.scopes.push(
            id,
            Scope {
                node,
                showing: Rc::new(showing),
                walked,
                reason,
                owner: None,
            },
        );
        s.scopes_at.entry(node).or_default().push(id);
        if walked == Walked::Trapped {
            s.traps.push(id);
        }
        id
    });
    layers_changed();
    id
}

/// [`register_scope`] for an overlay's layer, drawn over the page: what it draws covers a control of the page under it rather than names it.
pub(crate) fn register_layer(
    node: NodeId,
    showing: impl Fn() -> bool + 'static,
    walked: Walked,
) -> ScopeId {
    let id = register_scope(node, showing, walked);
    with_focus(|s| s.overlays.push(id));
    id
}

/// Names the control `scope` was opened from, or none, so a reader keeps being told about it while the scope holds focus inside itself, and a scope walked [after its owner](Walked::AfterOwner) is walked right after it.
///
/// A dropdown's panel traps focus like any modal, and its trigger is outside it; without this the trigger would drop out of the accessibility snapshot for as long as the panel is open, taking its expanded state with it. For a trap only what is read changes: Tab still stays inside the scope.
pub fn set_scope_owner(scope: ScopeId, owner: Option<NodeId>) {
    let changed = with_focus(|s| match s.scopes.get_mut(scope) {
        Some(scope) => std::mem::replace(&mut scope.owner, owner) != owner,
        None => false,
    });
    if changed {
        layers_changed();
    }
}

/// Withdraws a scope registered with [`register_scope`].
pub fn unregister_scope(id: ScopeId) {
    let withdrawn = with_focus(|s| s.withdraw_scope(id));
    drop(withdrawn);
    layers_changed();
}

/// Removes `id` from the tab order and drops its focus if it held it. A focusable widget calls this on drop, so a destroyed widget never lingers in traversal or as the focused id.
pub fn unregister(id: FocusId) {
    let held = focused_signal().peek() == Some(id);
    let left = with_focus(|s| {
        let left = s.order.remove(id);
        s.text_entries.remove(&id);
        left
    });
    if let Some(leave) = held.then(entered_holding).flatten() {
        leave_once_settled(leave);
    }
    release(id);
    forget_acted_on(id);
    forget_holding(id);
    forget_placed(id);
    forget_cursor_mark(id);
    if left.is_some() {
        roster_changed();
    }
    // Dropped outside the slot: a closure it holds may own a widget whose teardown reaches back into it.
    drop(left);
}

/// Shows the keyboard's cursor on the control whose focus id `control` holds while `shown` reads true, until the owner this is called under is cleaned up: the cursor of a box that keeps the keyboard itself, as a toolbar's resting on an item or a grid's on a control in a row's cell, which that control draws as its own focus ring, in its own shape ([`StyledContainer::presented`](crate::StyledContainer::presented)). It shows on one control at a time, as one holds focus.
pub fn show_cursor_on(control: RwSignal<Option<FocusId>>, shown: impl Fn() -> bool + 'static) {
    let on: Rc<Cell<Option<FocusId>>> = Rc::default();
    effect({
        let on = Rc::clone(&on);
        move || {
            let now = control.get().filter(|_| shown());
            if let Some(left) = on.replace(now).filter(|left| Some(*left) != now) {
                mark_cursor(left, false);
            }
            if let Some(reached) = now {
                mark_cursor(reached, true);
            }
        }
    });
    reactive_core::on_cleanup(move || {
        if let Some(left) = on.take() {
            mark_cursor(left, false);
        }
    });
}

/// Puts the cursor on `control` when `shown`, and takes it off `control` otherwise, leaving it where it is when it shows on another.
fn mark_cursor(control: FocusId, shown: bool) {
    let (left, reached) = with_focus(|s| {
        let before = s.cursor_on;
        let after = match (shown, before) {
            (true, _) => Some(control),
            (false, Some(at)) if at == control => None,
            (false, at) => at,
        };
        s.cursor_on = after;
        let mark =
            |id: Option<FocusId>| id.and_then(|id| s.cursor_marks.get(&id).map(|(_, mark)| *mark));
        (
            mark(before.filter(|_| before != after)),
            mark(after.filter(|_| before != after)),
        )
    });
    if let Some(mark) = left {
        mark.set(false);
    }
    if let Some(mark) = reached {
        mark.set(true);
    }
}

/// Whether the keyboard's cursor shows on `id` ([`show_cursor_on`]), which a control draws its focus ring for as it does while it shows focus. Reactive, the caller running again only when `id` gains or loses it.
pub fn shows_cursor(id: FocusId) -> bool {
    if let Some((_, mark)) = with_focus_ref(|s| s.cursor_marks.get(&id).copied()) {
        return mark.get();
    }
    let (registered, on) = with_focus_ref(|s| (s.order.contains(id), s.cursor_on == Some(id)));
    if !registered {
        return false;
    }
    // Owned apart from whoever asks first, which may be a view re-run and disposed long before `id` leaves.
    let scope = reactive_core::root_scope();
    let mark = signal(on);
    let owner = scope.id();
    drop(scope);
    with_focus(|s| s.cursor_marks.insert(id, (owner, mark)));
    mark.get()
}

/// Frees the signal saying whether the cursor shows on `id`, and takes the cursor off it, once `id` has left the order.
fn forget_cursor_mark(id: FocusId) {
    let mark = with_focus(|s| {
        if s.cursor_on == Some(id) {
            s.cursor_on = None;
        }
        s.cursor_marks.remove(&id)
    });
    if let Some((owner, _)) = mark {
        reactive_core::dispose_owner(owner);
    }
}

/// Frees the signal saying whether `id` holds focus, once `id` has left the order.
fn forget_holding(id: FocusId) {
    if let Some((owner, _)) = with_focus(|s| s.holding.remove(&id)) {
        reactive_core::dispose_owner(owner);
    }
}

/// Forgets every focusable and scope that names a layout node, for a layout runtime being replaced: the next tree is handed the same node ids, and an entry left behind would be announced, and stepped onto, as part of it.
pub(crate) fn forget_nodes() {
    let (entries, scopes) = with_focus(|s| {
        let entries = s.order.remove_where(|e| e.node.is_some());
        for entry in &entries {
            s.text_entries.remove(&entry.id);
        }
        s.scopes_at.clear();
        s.traps.clear();
        s.overlays.clear();
        s.aside.clear();
        (entries, s.scopes.take_all())
    });
    for entry in &entries {
        release(entry.id);
        forget_acted_on(entry.id);
        forget_holding(entry.id);
        forget_placed(entry.id);
        forget_cursor_mark(entry.id);
    }
    forget_within();
    if !entries.is_empty() {
        roster_changed();
    }
    if !scopes.is_empty() {
        layers_changed();
    }
    // Dropped outside the slot: a closure they hold may own a widget whose teardown reaches back into it.
    drop((entries, scopes));
}

/// Whether the focused widget takes keys as text — during a key's dispatch, the widget the key belongs to (see [`is_key_target`]). Reactive, like [`current`].
///
/// What a handler of keys that is no table of commands asks before it takes one, so that typing into a field does not run a shortcut that shares its letters. Prefer [`text_entry_takes_key`], which lets through the presses no editor wants.
pub fn text_entry_focused() -> bool {
    match key_target() {
        Some(id) => delegated(id)
            .and_then(|keyboard| keyboard.text_entry_focused())
            .unwrap_or_else(|| with_focus_ref(|s| s.text_entries.contains(&id))),
        None => false,
    }
}

/// Whether a text entry has the keys, and whether the control holding them keeps some, inside a surface drawn behind a focus stop; `None` once that surface is gone.
pub(crate) trait Keyboard {
    fn text_entry_focused(&self) -> Option<bool>;

    fn consumed_keys(&self) -> Option<ConsumedKeys>;

    fn command_keys(&self) -> Option<ConsumedKeys>;
}

/// Hands the keyboard questions about `id` on to `keyboard` while `id` holds focus: a frame's stop holds focus here while a field inside it has the caret, and a command or the dismiss stack asking whether somebody is typing has to hear about that field, not about the stop.
pub(crate) fn delegate_keyboard(id: FocusId, keyboard: Rc<dyn Keyboard>) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.keyboard = Some(keyboard);
        }
    });
}

/// Says where in its own box the caret of the widget `id` names is, as `source` answers when it is asked: what [`crate::peek_ime_target`] reports while `id` holds focus.
pub(crate) fn provide_ime_target(
    id: FocusId,
    source: impl Fn() -> Option<platform_core::ImeTarget> + 'static,
) {
    let source: ImeTargetSource = Rc::new(source);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.ime_target = Some(source);
        }
    });
}

/// What the focused widget said about its caret through [`provide_ime_target`], with the node it stands on, read without subscribing.
pub(crate) fn focused_ime_target() -> Option<(NodeId, ImeTargetSource)> {
    with_focus_ref(|s| {
        let entry = s.entry(s.focused.peek()?)?;
        Some((entry.node?, entry.ime_target.clone()?))
    })
}

/// The caret of the widget `id` names as it last drew it, in the coordinates of its own box; `None` while it draws none.
pub(crate) fn caret_in(id: FocusId) -> Option<Rect> {
    let source = with_focus_ref(|s| s.entry(id).and_then(|e| e.ime_target.clone()))?;
    source().map(|target| target.caret)
}

// Cloned out of the slot: the answer is asked in another world, or across a library boundary.
fn delegated(id: FocusId) -> Option<Rc<dyn Keyboard>> {
    with_focus_ref(|s| s.entry(id)?.keyboard.clone())
}

/// The keys that run a command of the surface drawn behind the focused stop, while that stop holds the keyboard; nothing otherwise. See [`crate::peek_command_keys`].
pub(crate) fn command_keys_inside() -> ConsumedKeys {
    key_target()
        .and_then(delegated)
        .and_then(|keyboard| keyboard.command_keys())
        .unwrap_or_default()
}

/// Whether the focused widget — during a key's dispatch, the one the key belongs to — keeps `keys` for itself: a button acts on Enter, a slider on the arrows and nothing else. `false` with nothing focused. Reactive, like [`current`].
///
/// What decides whether a key may go past focus to whatever would take it otherwise, such as the dismiss stack's Enter.
pub fn focused_consumes(keys: ConsumedKeys) -> bool {
    focused_consumed_keys().contains(keys)
}

/// The keys and chords the focused widget — during a key's dispatch, the one the key belongs to — keeps for itself; nothing with nothing focused. What a platform that cannot ask the focused box in time is told after every frame, so it keeps them from its host too.
pub fn focused_consumed_keys() -> ConsumedKeys {
    key_target().map_or(ConsumedKeys::EMPTY, consumed_keys)
}

/// Whether the control `id` keeps `keys` for itself: a button keeps Space, a link does not. What an owner that holds the keyboard for a [presented](register_presented) control asks before it takes a key on that control's behalf.
pub fn consumes(id: FocusId, keys: ConsumedKeys) -> bool {
    consumed_keys(id).contains(keys)
}

/// The activation keys that press the control `id` for an owner holding the keyboard on its behalf: Enter presses every control, and Space only one that [`consumes`] it, so a link is followed on Enter alone.
pub fn keys_pressing(id: FocusId) -> ConsumedKeys {
    match consumes(id, ConsumedKeys::SPACE) {
        true => ConsumedKeys::ACTIVATION,
        false => ConsumedKeys::ENTER,
    }
}

/// Presses the control `id` as the activation key `key` does for an owner holding the keyboard on its behalf, a toolbar for its items or a list for the row under its cursor: through its [activation](perform), as a tap and a reader press it, when `key` is one of its [`keys_pressing`]. Reports whether it was pressed.
pub fn press_with_key(id: FocusId, key: ConsumedKeys) -> bool {
    keys_pressing(id).contains(key) && perform_by(id, AccessAction::Activate, PressedBy::Key)
}

/// The keys and chords the control `id` keeps for itself now, as [`focusable_of`] reads them: what it declared for the state it is in ([`StyledContainer::consumes_keys`](crate::StyledContainer::consumes_keys)), or what its role keeps; and for a stop that hands its keyboard to a surface drawn behind it, what the control holding focus there keeps.
pub fn consumed_keys(id: FocusId) -> ConsumedKeys {
    match delegated(id) {
        Some(keyboard) => keyboard.consumed_keys().unwrap_or_default(),
        None => focusable(id).consumes,
    }
}

/// How the keyboard reaches `id` right now, as [`focusable_of`] reads it from the role `id` registered with and the keys it declared.
fn focusable(id: FocusId) -> Focusable {
    let Some((role, declared)) = with_focus_ref(|s| {
        s.entry(id)
            .map(|entry| (entry.role.clone(), entry.declared.clone()))
    }) else {
        return Focusable::default();
    };
    let declared = declared.and_then(|keys| keys(&role));
    focusable_of(id, role, declared)
}

/// The keys a widget says it keeps in place of those of the role it is registered with, re-read whenever they are asked about, or `None` for that role's.
pub(crate) type DeclaredKeys = Rc<dyn Fn(&Role) -> Option<ConsumedKeys>>;

/// Says which keys the control `id` keeps in place of what its role keeps, as `keys` answers for the state it is in: what [`consumed_keys`] reads, which is all the keys its own key handler is offered and what a target that shares the keyboard keeps from its host while it holds focus.
pub(crate) fn declare_keys(id: FocusId, keys: DeclaredKeys) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.declared = Some(keys);
        }
    });
}

/// Whether `press`, the one being dispatched, is offered to the own key handler of the focused control `id`: only a key or a chord it keeps, so a control never acts on a key a host sharing the keyboard acts on too. One no set can name however it is read, a character beyond ASCII among them, is offered, since no host gives it a command a control could fight it for.
pub(crate) fn offers(id: FocusId, press: &KeyPress) -> bool {
    let convention = keyboard_convention();
    press
        .readings(convention)
        .all(|reading| platform_core::key_member(reading.key()).is_empty())
        || platform_core::consumes(consumed_keys(id), press, convention)
}

/// The role of the control `press` belongs to, where that control is offered it.
pub(crate) fn role_offered(press: &KeyPress) -> Option<Role> {
    role_of(key_target().filter(|id| offers(*id, press))?)
}

/// Whether a focused text entry would take this press as text — the guard on a command bound to a key the field types.
///
/// Narrower than [`text_entry_focused`] on purpose: a field claims the letters, the keys it types or leaves with and the caret keys, and nothing else. `⌘S` still saves and `⌘Enter` still sends while the caret sits in a field, and so do the function keys, because no editor here does anything with them. A caret key or a deletion key is read as the editor reads it under the keyboard convention in force, so a chord the editor leaves, such as Alt with an arrow on a PC, reaches the shortcuts. [`crate::Input`], of one line or of several, does nothing with a press this leaves out but answer the clipboard and select-all chords.
pub fn text_entry_takes_key(key: &Key, modifiers: ModifiersState) -> bool {
    text_entry_focused() && edits_text(key, modifiers, keyboard_convention())
}

/// Whether an editor under `convention` takes `key` pressed with `modifiers` as text, as a caret move or to leave the field.
///
/// Enter and Space are text as a character is, so with Ctrl or Command held they are a command's, and with Alt still the field's, where Alt+Enter breaks a line and Option+Space types a space. Escape and Tab leave the field, pressed [plain](ModifiersState::is_plain) alone.
pub(crate) fn edits_text(
    key: &Key,
    modifiers: ModifiersState,
    convention: KeyboardConvention,
) -> bool {
    match key {
        Key::Char(_) | Key::Named(NamedKey::Space | NamedKey::Enter)
            if modifiers.is_ctrl || modifiers.is_meta =>
        {
            false
        }
        Key::Char(c) => !c.is_control(),
        Key::Named(NamedKey::Space | NamedKey::Enter) => true,
        Key::Named(NamedKey::Escape | NamedKey::Tab) => modifiers.is_plain(),
        Key::Named(_) => crate::caret_keys::CaretKey::of(key, &modifiers, convention).is_some(),
    }
}

/// Every press [`edits_text`] says an editor under `convention` takes, among the keys a set can hold: what a field keeps for itself, and what no command runs on while one is focused.
pub(crate) fn text_edits(convention: KeyboardConvention) -> ConsumedKeys {
    static EDITS: [std::sync::OnceLock<ConsumedKeys>; 2] =
        [const { std::sync::OnceLock::new() }; 2];
    let slot = match convention {
        KeyboardConvention::Mac => 0,
        KeyboardConvention::Pc => 1,
    };
    *EDITS[slot].get_or_init(|| {
        platform_core::member_keys()
            .map(|key| {
                ModifiersState::every()
                    .filter(|modifiers| edits_text(&key, *modifiers, convention))
                    .fold(ConsumedKeys::EMPTY, |kept, modifiers| {
                        kept | platform_core::press_keys(&key, modifiers)
                    })
            })
            .fold(ConsumedKeys::EMPTY, ConsumedKeys::with)
    })
}

/// Moves focus to the next registered focusable in tab order (wrapping); with nothing focused, focuses the first. A no-op when nothing is registered.
pub fn focus_next() {
    step(1);
}

/// Like [`focus_next`] but backwards (Shift+Tab).
pub fn focus_previous() {
    step(-1);
}

/// What keeps a box out of reach of the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Barrier {
    /// It, or a box around it, is hidden, disabled or inert.
    Shut,
    /// A modal is up, and it stands outside.
    Modal,
}

/// A [`Scope`] as reachability reads it, once copied out from under the slot borrow: where it is, whether it is showing, whether it holds focus inside itself, and the control it was opened from.
#[derive(Clone)]
struct Gate {
    node: NodeId,
    showing: Rc<dyn Fn() -> bool>,
    traps: bool,
    owner: Option<NodeId>,
}

impl Gate {
    fn of(scope: &Scope) -> Self {
        Self {
            node: scope.node,
            showing: Rc::clone(&scope.showing),
            traps: scope.walked == Walked::Trapped,
            owner: scope.owner,
        }
    }
}

/// Whether Tab should be able to land on a focusable, given the scopes registered when it was read.
///
/// Three ways to be out of reach, and they are genuinely different mechanisms rather than one seen from three angles — which is why a rule aimed at any single one of them leaves the others open:
/// - taking no input, by being out of layout flow, fully transparent or inert, itself or through an ancestor;
/// - inside a region kept mounted while not showing, which leaves the rect *and* the layout intact;
/// - outside the modal that is currently up, which is about nothing on the node itself.
///
/// The scopes are filed by the box they sit on, and a box is asked about the ones on its own ancestry only, each read once however many focusables sit inside it: a page of thousands of controls, each disabled by a scope of its own, is answered in the depth of the tree rather than in the number of scopes.
struct Reach {
    closing: FxHashMap<NodeId, Vec<Rc<dyn Fn() -> bool>>>,
    closed: RefCell<FxHashMap<NodeId, bool>>,
    /// The trapping scopes that are up, in the order they registered, each with the control it was opened from.
    traps: Vec<(NodeId, Option<NodeId>)>,
    /// Whether a trap leaves in reach what sits inside the control it was opened from, as a reader is still told about a dropdown's trigger.
    owners_reach: bool,
}

impl Reach {
    /// Reach as Tab walks it, by every scope registered.
    fn all() -> Self {
        Self::of(
            with_focus_ref(|s| s.scopes.iter().map(Gate::of).collect()),
            false,
        )
    }

    /// The scopes that keep a region out of view, leaving out those that disable one: what a reader is not told about, where a disabled control is still there to be told about.
    fn out_of_view() -> Vec<Gate> {
        with_focus_ref(|s| {
            s.scopes
                .iter()
                .filter(|scope| scope.reason == ScopeReason::NotShowing)
                .map(Gate::of)
                .collect()
        })
    }

    /// [`all`](Self::all), read for `node` alone: the scopes on its ancestry and the traps, which leave in reach what sits inside the control a trap was opened from where `owners_reach` says.
    fn around(node: Option<NodeId>, owners_reach: bool) -> Self {
        with_focus_ref(|s| s.layers).get();
        let line: Vec<NodeId> = node
            .map(|node| crate::input_region::lineage(node).collect())
            .unwrap_or_default();
        let gates = with_focus_ref(|s| {
            let on_line = line
                .iter()
                .filter_map(|at| s.scopes_at.get(at))
                .flatten()
                .filter_map(|id| s.scopes.get(*id));
            let traps = s.traps.iter().filter_map(|id| s.scopes.get(*id));
            on_line.chain(traps).map(Gate::of).collect()
        });
        Self::of(gates, owners_reach)
    }

    fn of(gates: Vec<Gate>, owners_reach: bool) -> Self {
        let traps = gates
            .iter()
            .filter(|gate| gate.traps && (gate.showing)())
            .map(|gate| (gate.node, gate.owner))
            .collect();
        let mut closing: FxHashMap<NodeId, Vec<Rc<dyn Fn() -> bool>>> = FxHashMap::default();
        for gate in gates {
            closing.entry(gate.node).or_default().push(gate.showing);
        }
        Self {
            closing,
            closed: RefCell::default(),
            traps,
            owners_reach,
        }
    }

    /// Whether a modal is up and holding focus inside itself.
    fn is_trapped(&self) -> bool {
        !self.traps.is_empty()
    }

    fn admits(&self, node: Option<NodeId>) -> bool {
        // A focus id standing for no widget has no way to be off screen.
        node.is_none_or(|node| self.barrier(node).is_none())
    }

    /// What keeps `node` out of reach, `None` where nothing does.
    fn barrier(&self, node: NodeId) -> Option<Barrier> {
        if !crate::input_region::receives_input(node)
            || crate::input_region::lineage(node).any(|at| self.closes(at))
        {
            return Some(Barrier::Shut);
        }
        // The topmost trapping scope that is up holds focus inside itself.
        let holding = self.traps.iter().rev().find(|(_, owner)| {
            !(self.owners_reach
                && owner.is_some_and(|owner| crate::input_region::is_inside(node, owner)))
        });
        holding
            .is_some_and(|(scope, _)| !crate::input_region::is_inside(node, *scope))
            .then_some(Barrier::Modal)
    }

    /// Whether a scope on `at` is closed now.
    fn closes(&self, at: NodeId) -> bool {
        if let Some(&closed) = self.closed.borrow().get(&at) {
            return closed;
        }
        let closed = self
            .closing
            .get(&at)
            .is_some_and(|gates| gates.iter().any(|showing| !showing()));
        self.closed.borrow_mut().insert(at, closed);
        closed
    }
}

/// Whether Tab can land on `node` now. See [`Reach`].
pub(crate) fn reachable(node: Option<NodeId>) -> bool {
    Reach::around(node, false).admits(node)
}

/// What keeps Tab from landing on `node` now, `None` where nothing does. See [`Reach`].
pub(crate) fn barrier(node: NodeId) -> Option<Barrier> {
    Reach::around(Some(node), false).barrier(node)
}

/// Whether a control the boxes `way` lead up from reaches what stands on `node`, read reactively: `node` is shown and takes input, nothing around it is shut or disabled, and it is inside the modal the control is in, if it is in one. A menu is no such modal, its rows acting on what is under it once it has closed.
pub(crate) fn use_reaches(way: &[NodeId], node: NodeId) -> bool {
    let is_shut = |at: NodeId| {
        !crate::input_region::gate_admits(at) || scopes_showing(at).any(|(showing, _)| !showing())
    };
    if crate::input_region::use_hidden(node) || crate::input_region::lineage(node).any(is_shut) {
        return false;
    }
    use_modal_on(way).is_none_or(|modal| use_way_from(node).contains(&modal))
}

/// The scopes on the box `at`, each with what says whether it shows and whether it holds the keyboard inside itself.
fn scopes_showing(at: NodeId) -> impl Iterator<Item = (Rc<dyn Fn() -> bool>, bool)> {
    with_focus_ref(|s| {
        let on_it = s.scopes_at.get(&at).into_iter().flatten();
        on_it
            .filter_map(|id| s.scopes.get(*id))
            .map(|scope| (Rc::clone(&scope.showing), scope.walked == Walked::Trapped))
            .collect::<Vec<_>>()
    })
    .into_iter()
}

/// The innermost modal up among the boxes `way`, a menu's own layer left out.
fn use_modal_on(way: &[NodeId]) -> Option<NodeId> {
    with_focus_ref(|s| s.aside_revision).get();
    let mut is_in_menu = false;
    way.iter().copied().find(|&at| {
        is_in_menu |= with_focus_ref(|s| s.aside.get(&at) == Some(&Aside::Menu));
        let is_modal = scopes_showing(at).any(|(showing, traps)| traps && showing());
        is_modal && !std::mem::take(&mut is_in_menu)
    })
}

/// What a box is that holds controls acting on what held the keyboard before them. See [`mark_aside`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aside {
    /// A bar over what it acts on, or one control of such a kind: a toolbar, a bar of menus, a button that runs a command. A field typed into inside it is on its own all the same.
    Bar,
    /// A menu, whose rows act once it has closed.
    Menu,
}

/// Says that the controls in the box `node` act on what held the keyboard before one of them took it, as Copy in a toolbar or in a menu acts on the field that was being typed into: a command one of them runs is looked up from there ([`use_command`](crate::use_command)). Withdrawn with [`unmark_aside`].
pub fn mark_aside(node: NodeId, aside: Aside) {
    with_focus(|s| s.aside.insert(node, aside));
    aside_changed();
    let acted_on = with_focus_ref(|s| s.acted_on);
    if acted_on.peek().is_some_and(acts_on_another) {
        acted_on.set(with_focus(|s| s.acted_on_before.take()));
    }
}

/// Withdraws what [`mark_aside`] said of `node`.
pub fn unmark_aside(node: NodeId) {
    with_focus(|s| s.aside.remove(&node));
    aside_changed();
}

fn aside_changed() {
    bump(with_focus_ref(|s| s.aside_revision));
}

/// Whether the control `id` acts on what held the keyboard before it: one that opens a menu, or one in a box [marked](mark_aside) so.
pub(crate) fn acts_on_another(id: FocusId) -> bool {
    let (node, opens_menu, is_text) = with_focus_ref(|s| {
        let entry = s.entry(id);
        (
            entry.and_then(|entry| entry.node),
            entry.is_some_and(|entry| entry.outline.has_popup == Some(HasPopup::Menu)),
            s.text_entries.contains(&id),
        )
    });
    let Some(node) = node else { return false };
    opens_menu
        || with_focus_ref(|s| {
            !s.aside.is_empty()
                && crate::input_region::lineage(node).any(|at| match s.aside.get(&at) {
                    Some(Aside::Menu) => true,
                    Some(Aside::Bar) => !is_text,
                    None => false,
                })
        })
}

/// The control the ones that act on another act on: the one that holds the keyboard, or that held it before one of them took it. Reactive.
pub(crate) fn use_acted_on() -> Option<FocusId> {
    with_focus_ref(|s| s.acted_on).get()
}

fn forget_acted_on(id: FocusId) {
    with_focus(|s| s.acted_on_before = s.acted_on_before.filter(|before| *before != id));
    let acted_on = with_focus_ref(|s| s.acted_on);
    if acted_on.peek() == Some(id) {
        acted_on.set(None);
    }
}

/// Whether Tab could land on the control `id` now, were it a stop: shown, enabled, and outside any modal holding focus elsewhere.
pub(crate) fn in_reach(id: FocusId) -> bool {
    reachable(node_of(id))
}

/// One place Tab stops: the focusable, the box it is, and what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabStop {
    /// The focusable's id.
    pub id: FocusId,
    /// `None` for a focus id that belongs to no widget.
    pub node: Option<NodeId>,
    /// What the focusable is.
    pub role: Role,
}

/// The stops Tab walks right now, in the order it walks them.
///
/// The document's order, not the order the frame draws in: a layer fixed over the page or an overlay is drawn after everything under it and read where it was declared, but for a scope walked [after the page](Walked::AfterPage) or [after its owner](Walked::AfterOwner). Only what Tab can reach is in it — nothing inside a closed region or a disabled one, nothing inside a box [entered](mark_entered) from around it while the keyboard is outside that box, and only the open modal's own stops while one holds focus.
pub fn tab_order() -> Vec<TabStop> {
    let order: Vec<(TabStop, Stop)> = with_focus_ref(|s| {
        s.order
            .iter()
            .filter(|e| e.stop.holds_focus())
            .map(|e| {
                let stop = TabStop {
                    id: e.id,
                    node: e.node,
                    role: e.role.clone(),
                };
                (stop, e.stop.clone())
            })
            .collect()
    });
    // Filtered once the borrow drops: `showing` and a roving group's choice are the author's closures, and the reachability queries borrow the layout runtime.
    let reach = Reach::all();
    let idle = idle_scrollers(&reach);
    let asking = Asking::now();
    let order = order
        .into_iter()
        .filter(|(stop, kind)| {
            !idle.contains(&stop.id) && kind.is_stop(stop.id, &asking) && !kept_out(stop.node, None)
        })
        .map(|(stop, _)| stop)
        .collect();
    in_document_order(order)
        .into_iter()
        .filter(|stop| reach.admits(stop.node))
        .collect()
}

/// The stops in the order the document reads them, which is not the order they registered in: a list built before the field drawn above it registers first, and a branch rebuilt registers last. Content placed from elsewhere — a scroll's, an overlay's — reads where it is declared, but for a scope walked [after the page](Walked::AfterPage), which reads after every stop outside one, and a scope walked [after its owner](Walked::AfterOwner), which reads right after what that control holds; a focus id with no node comes last.
fn in_document_order(mut order: Vec<TabStop>) -> Vec<TabStop> {
    let layers: FxHashMap<NodeId, Over> = with_focus_ref(|s| {
        s.scopes
            .iter()
            .filter_map(|scope| match (scope.walked, scope.owner) {
                (Walked::AfterOwner, Some(owner)) => Some((scope.node, Over::Owner(owner))),
                (Walked::AfterPage | Walked::AfterOwner, _) => Some((scope.node, Over::Page)),
                (Walked::InPlace | Walked::Trapped, _) => None,
            })
            .collect()
    });
    let mut roots: Vec<NodeId> = Vec::new();
    order.sort_by_cached_key(|stop| match stop.node {
        Some(node) => {
            let (past_page, rank, mut steps) = walked_place(node, &layers, &mut roots, 0);
            let link = with_focus_ref(|s| s.entry(stop.id).and_then(|e| e.among_words.clone()));
            if let Some(link) = link {
                steps.push(Level::AmongWords {
                    boxes_before: link.boxes_before(),
                    nth: link.nth(),
                });
            }
            (past_page, rank, steps)
        }
        None => (true, usize::MAX, Vec::new()),
    });
    order
}

/// What a layer drawn over the page is walked after.
#[derive(Clone, Copy)]
enum Over {
    Page,
    Owner(NodeId),
}

/// One level of where a stop is walked: where a box falls among what the box around it holds, the link `nth` of a paragraph's words after `boxes_before` of the boxes set among them, or past everything a control holds, where what it discloses is walked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    At(crate::input_region::Rank),
    AmongWords { boxes_before: usize, nth: usize },
    PastOwner,
}

impl Level {
    /// Content linked to the box, in the order it was linked; the boxes inside it, each after the links among the words before it; then what is past them all.
    fn rank(self) -> (u8, u64, u8, usize) {
        match self {
            Self::At(crate::input_region::Rank::Linked(order)) => (0, order, 0, 0),
            Self::AmongWords { boxes_before, nth } => (1, boxes_before as u64, 0, nth),
            Self::At(crate::input_region::Rank::Child(at)) => (1, at as u64, 1, 0),
            Self::PastOwner => (2, 0, 0, 0),
        }
    }
}

impl PartialOrd for Level {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Level {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.rank().cmp(&other.rank())
    }
}

/// Where Tab walks `node`: past the page or not, the rank of the root it hangs from, and its steps down from that root, a layer walked after its owner taking the owner's place and stepping past it. `depth` counts the owners climbed, bounded by the layers there are, so an owner inside its own layer reads after the page rather than climbing for ever.
fn walked_place(
    node: NodeId,
    layers: &FxHashMap<NodeId, Over>,
    roots: &mut Vec<NodeId>,
    depth: usize,
) -> (bool, usize, Vec<Level>) {
    let over = match layers.is_empty() {
        true => None,
        false => crate::input_region::lineage(node)
            .find_map(|at| layers.get(&at).map(|over| (at, *over))),
    };
    if let Some((layer, Over::Owner(owner))) = over
        && depth < layers.len()
    {
        let (past_page, rank, mut steps) = walked_place(owner, layers, roots, depth + 1);
        steps.push(Level::PastOwner);
        let path = crate::input_region::document_position(node).path;
        let below = crate::input_region::document_position(layer).path.len();
        steps.extend(path.into_iter().skip(below).map(Level::At));
        return (past_page, rank, steps);
    }
    let crate::input_region::DocumentPosition { root, path } =
        crate::input_region::document_position(node);
    // Roots rank by the first stop registered under each: separate roots have no order of their own to read.
    let rank = roots
        .iter()
        .position(|&seen| seen == root)
        .unwrap_or_else(|| {
            roots.push(root);
            roots.len() - 1
        });
    (
        over.is_some(),
        rank,
        path.into_iter().map(Level::At).collect(),
    )
}

type Scroller = (FocusId, NodeId, Rc<dyn Fn() -> bool>);

/// The scroll areas registered with [`register_scroller`] that `pick` keeps, and the boxes of the stops that could take a scroll area's own away: every Tab stop that is not such a scroll area.
fn scrollers_and_holders(pick: impl Fn(FocusId) -> bool) -> (Vec<Scroller>, Vec<NodeId>) {
    with_focus_ref(|s| {
        let scrollers: Vec<Scroller> = s
            .order
            .iter()
            .filter(|e| pick(e.id))
            .filter_map(|e| Some((e.id, e.node?, e.scrolls.clone()?)))
            .collect();
        if scrollers.is_empty() {
            return (scrollers, Vec::new());
        }
        let holders: Vec<NodeId> = s
            .order
            .iter()
            .filter(|e| e.scrolls.is_none() && e.stop.may_stop())
            .filter_map(|e| e.node)
            .collect();
        (scrollers, holders)
    })
}

/// Whether the scroll area at `node` is no stop now. See [`register_scroller`].
fn idles(
    (id, node, scrolls): &Scroller,
    holders: &[NodeId],
    reach: &Reach,
    focused: Option<FocusId>,
) -> bool {
    focused != Some(*id)
        && (!scrolls()
            || holders.iter().any(|&held| {
                crate::input_region::is_inside(held, *node) && reach.admits(Some(held))
            }))
}

/// The scroll areas that are no stop right now: their content fits, or a stop inside them is reachable, and focus is not on them. See [`register_scroller`].
fn idle_scrollers(reach: &Reach) -> Vec<FocusId> {
    let (scrollers, holders) = scrollers_and_holders(|_| true);
    let focused = focused_signal().peek();
    scrollers
        .into_iter()
        .filter(|scroller| idles(scroller, &holders, reach, focused))
        .map(|(id, _, _)| id)
        .collect()
}

/// Whether the scroll area `id`, registered with [`register_scroller`], is a stop of its own now, read without subscribing.
pub(crate) fn is_scroll_stop(id: FocusId) -> bool {
    scroll_stop(id, false)
}

/// [`is_scroll_stop`], read reactively: the caller runs again when focus moves, when a focusable joins or leaves the order, or when one inside the area is hidden or shown. Its content's size and its viewport's are the caller's to subscribe to, since the area's `scrolls` reads them without subscribing.
pub(crate) fn tracks_scroll_stop(id: FocusId) -> bool {
    scroll_stop(id, true)
}

fn scroll_stop(id: FocusId, track: bool) -> bool {
    let focused = if track {
        with_focus_ref(|s| s.roster).get();
        current()
    } else {
        focused_signal().peek()
    };
    let (scrollers, holders) = scrollers_and_holders(|entry| entry == id);
    let Some(scroller) = scrollers.first() else {
        return false;
    };
    if track {
        for &held in &holders {
            if crate::input_region::is_inside(held, scroller.1) {
                crate::input_region::use_hidden(held);
            }
        }
    }
    !idles(scroller, &holders, &Reach::all(), focused)
}

/// Declares that `id` carries an on/off state, and how to read it now. What the state is — checked, pressed, selected, expanded — is its role's [`Role::toggle_kind`].
///
/// Separate from registering the control because the two are known at different moments: a box declares what it *is* as it is built, and what it is *bound to* when the caller hands it a signal.
pub fn set_toggled<S: Into<Toggled>>(id: FocusId, state: impl Fn() -> S + 'static) {
    let state: Rc<dyn Fn() -> Toggled> = Rc::new(move || state().into());
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.toggled = Some(state);
        }
    });
}

/// Declares that `id` carries a value, and how to read it now: a number, or the text a field holds; `None` while it holds none a reader could say, such as a reading that is no number. The counterpart of [`set_toggled`] for the roles whose state is a value rather than a flag.
pub fn set_value<V: Into<Value>>(id: FocusId, read: impl Fn() -> Option<V> + 'static) {
    let read: Rc<dyn Fn() -> Option<Value>> = Rc::new(move || read().map(Into::into));
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.value = Some(read);
        }
    });
}

/// What a reader says about a control beyond its name, its state and its value: the help that goes with it, and what it asks of what is entered into it. Each a closure, so a message that appears as the person types is heard without the control being rebuilt.
#[derive(Clone, Default)]
struct Help {
    description: BTreeMap<DescriptionPart, Rc<dyn Fn() -> Option<String>>>,
    invalid: Option<Rc<dyn Fn() -> bool>>,
    required: Option<Rc<dyn Fn() -> bool>>,
    readonly: Option<Rc<dyn Fn() -> bool>>,
    busy: Option<Rc<dyn Fn() -> bool>>,
}

/// [`Help`] read now.
#[derive(Default)]
struct HelpNow {
    description: Option<String>,
    invalid: bool,
    required: bool,
    readonly: bool,
    busy: bool,
}

impl Help {
    fn now(&self) -> HelpNow {
        let flag = |read: &Option<Rc<dyn Fn() -> bool>>| read.as_ref().is_some_and(|read| read());
        HelpNow {
            description: said_together(self.description.values().filter_map(|read| read())),
            invalid: flag(&self.invalid),
            required: flag(&self.required),
            readonly: flag(&self.readonly),
            busy: flag(&self.busy),
        }
    }
}

fn set_help(id: FocusId, write: impl FnOnce(&mut Help)) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            write(&mut entry.help);
        }
    });
}

/// Who says a part of what describes a control, which is also the order the parts are read in: each source declares its own part, so one never takes another's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DescriptionPart {
    /// What the control says of itself: the hint under a field and the message saying why what it holds is wrong, its own or the ones a field around it hands it. Read first, since it is about what the control holds now.
    Own,
    /// What a box wrapped around a control it did not build says of it, as a tooltip's text is: help beside the control, read after what the control says of itself.
    Wrapper,
}

/// Declares `part` of what a reader says after `id`'s name, role and state, as help rather than identity, and how to read it now. A control is described by every part declared for it, each read as it is now and joined in the order of [`DescriptionPart`], separated by a space as the texts a description is made of are; one declared again replaces what that source said before. A part reading `None` says nothing, and a control none of whose parts say anything is described by nothing.
pub fn set_description(
    id: FocusId,
    part: DescriptionPart,
    read: impl Fn() -> Option<String> + 'static,
) {
    let read: Rc<dyn Fn() -> Option<String>> = Rc::new(read);
    set_help(id, |help| {
        help.description.insert(part, read);
    });
}

fn said_together(parts: impl Iterator<Item = String>) -> Option<String> {
    let said: Vec<String> = parts.collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// Declares how to read whether what the field `id` holds fails its checks now, so a reader says so before the person moves on.
pub fn set_invalid(id: FocusId, read: impl Fn() -> bool + 'static) {
    let read: Rc<dyn Fn() -> bool> = Rc::new(read);
    set_help(id, |help| help.invalid = Some(read));
}

/// Whether what the control `id` holds fails its checks now, as it [declared](set_invalid). Reactive.
pub(crate) fn is_invalid(id: FocusId) -> bool {
    let read = with_focus_ref(|s| s.entry(id).and_then(|entry| entry.help.invalid.clone()));
    read.is_some_and(|read| read())
}

/// Declares how to read whether the field `id` must be filled in now before what it belongs to can be submitted.
pub fn set_required(id: FocusId, read: impl Fn() -> bool + 'static) {
    let read: Rc<dyn Fn() -> bool> = Rc::new(read);
    set_help(id, |help| help.required = Some(read));
}

/// Declares how to read whether the field `id` shows a value the person can read, select and copy but not change now. Unlike a disabled control it still takes focus.
pub fn set_readonly(id: FocusId, read: impl Fn() -> bool + 'static) {
    let read: Rc<dyn Fn() -> bool> = Rc::new(read);
    set_help(id, |help| help.readonly = Some(read));
}

/// Declares how to read whether the control `id` is at work on what it was last asked now, so a reader says so and knows another press will not be taken until it is done.
pub fn set_busy(id: FocusId, read: impl Fn() -> bool + 'static) {
    let read: Rc<dyn Fn() -> bool> = Rc::new(read);
    set_help(id, |help| help.busy = Some(read));
}

/// The controls registered at or inside `node` now, in the order they registered: what a box wrapped around a control it did not build, such as a tooltip around its trigger, says things about.
pub fn controls_within(node: NodeId) -> Vec<FocusId> {
    let placed: Vec<(FocusId, NodeId)> = with_focus_ref(|s| {
        s.order
            .iter()
            .filter_map(|e| Some((e.id, e.node?)))
            .collect()
    });
    placed
        .into_iter()
        .filter(|(_, at)| crate::input_region::is_inside(*at, node))
        .map(|(id, _)| id)
        .collect()
}

/// Whether a control at or inside `node` holds focus and shows it. Reactive, like [`is_focus_visible`]: what a hint that shows for the keyboard as it does for the pointer follows.
///
/// The caller runs again when focus enters or leaves `node`, and while it is inside, when it moves or starts or stops showing; not whenever focus moves between two controls elsewhere, which is what keeps a move of focus on a page of thousands of hints to the ones it left and reached.
pub fn shows_focus_within(node: NodeId) -> bool {
    within(node).get()
        && current().is_some_and(|id| {
            is_focus_visible(id)
                && node_of(id).is_some_and(|at| crate::input_region::is_inside(at, node))
        })
}

/// Whether a control at or inside `node` holds focus, shown or not. Reactive, and woken as rarely as [`shows_focus_within`].
pub fn holds_focus_within(node: NodeId) -> bool {
    within(node).get()
        && current().is_some_and(|id| {
            node_of(id).is_some_and(|at| crate::input_region::is_inside(at, node))
        })
}

/// Declares that the field `id` has a caret, and how to read where it and the selection are now, in the characters of what the field shows: what a reader follows while the field holds the keyboard.
pub fn set_text_selection(id: FocusId, read: impl Fn() -> TextSelection + 'static) {
    let read: Rc<dyn Fn() -> TextSelection> = Rc::new(read);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.text_selection = Some(read);
        }
    });
}

/// Declares how to read where each line of the field `id` after the first begins as its text is laid out, in the characters of what the field shows: after a line break, and where the width wraps the line before.
pub fn set_line_starts(id: FocusId, read: impl Fn() -> Vec<usize> + 'static) {
    let read: Rc<dyn Fn() -> Vec<usize>> = Rc::new(read);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.line_starts = Some(read);
        }
    });
}

/// Declares the axis `id` runs along, re-read as it changes: the bar of a splitter, the track of a slider. `None` says no axis.
pub fn set_orientation(id: FocusId, orientation: Rc<dyn Fn() -> Option<Axis>>) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.orientation = Some(orientation);
        }
    });
}

/// What a row of a hierarchy, or a control that opens one, says beyond its on/off state: whether it is open, whether it is ticked, what it opens, and where it sits.
#[derive(Clone, Default)]
struct Outline {
    expanded: Option<Rc<dyn Fn() -> bool>>,
    checked: Option<Rc<dyn Fn() -> Toggled>>,
    has_popup: Option<HasPopup>,
    pressed_as_it_goes_down: bool,
    shortcut: Option<Rc<dyn Fn() -> Option<Chord>>>,
    position: Option<SetPosition>,
    sort: Option<Rc<dyn Fn() -> Option<SortDirection>>>,
    multiselectable: bool,
}

/// Declares that `id` has rows under it, or opens what it shows, and how to read whether it shows them now.
///
/// On a role whose own on/off state is being expanded, a disclosure, it is that state, read as [`set_toggled`] would have it, so a disclosure says it one way whichever of the two declared it.
pub fn set_expanded(id: FocusId, state: impl Fn() -> bool + 'static) {
    let state: Rc<dyn Fn() -> bool> = Rc::new(state);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            match entry.role.toggle_kind() {
                Some(platform_core::ToggleKind::Expanded) => {
                    entry.toggled = Some(Rc::new(move || Toggled::from(state())));
                }
                _ => entry.outline.expanded = Some(state),
            }
        }
    });
}

/// Declares that `id` carries a check apart from its own on/off state, and how to read whether it is ticked, unticked or partly ticked now: a tree row that is selected and, at once, checked. Said only on a role that [`checks_apart`](Role::checks_apart); a checkbox's own check is [`set_toggled`]'s to say.
pub fn set_checked<S: Into<Toggled>>(id: FocusId, state: impl Fn() -> S + 'static) {
    let state: Rc<dyn Fn() -> Toggled> = Rc::new(move || state().into());
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.outline.checked = Some(state);
        }
    });
}

/// Declares what `id` opens: the menu a menu button drops or a submenu row opens, the list a combobox opens. Whether it is open now is [`set_expanded`]'s to say.
pub fn set_has_popup(id: FocusId, popup: HasPopup) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.outline.has_popup = Some(popup);
        }
    });
}

/// Says that a mouse presses `id` as its button goes down rather than once it is let go: what a control that opens a menu does, so the same press goes on into it and letting go over a row chooses it. A finger and a key press it as they press any other.
pub fn set_pressed_as_it_goes_down(id: FocusId) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.outline.pressed_as_it_goes_down = true;
        }
    });
}

pub(crate) fn is_pressed_as_it_goes_down(id: FocusId) -> bool {
    with_focus_ref(|s| {
        s.entry(id)
            .is_some_and(|entry| entry.outline.pressed_as_it_goes_down)
    })
}

/// Declares the chord that runs the command `id` runs, re-read whenever what it reads changes, so a reader is told the key even where it is not part of the control's name. `None` while no chord runs it.
pub(crate) fn set_keyboard_shortcut(id: FocusId, read: impl Fn() -> Option<Chord> + 'static) {
    let read: Rc<dyn Fn() -> Option<Chord>> = Rc::new(read);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.outline.shortcut = Some(read);
        }
    });
}

/// Declares where `id` sits in its hierarchy and among its siblings; `None` says none of it.
pub fn set_position(id: FocusId, position: impl Into<Option<SetPosition>>) {
    let position = position.into();
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.outline.position = position;
        }
    });
}

/// Declares that `id` heads a column of a grid, and how to read which way the rows are sorted by it now: `None` while they are sorted by another column, or not at all.
pub fn set_sort(id: FocusId, read: impl Fn() -> Option<SortDirection> + 'static) {
    let read: Rc<dyn Fn() -> Option<SortDirection>> = Rc::new(read);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.outline.sort = Some(read);
        }
    });
}

/// Declares that `id`, a list box, a grid or a tree, lets more than one of its items be chosen at once.
pub fn set_multiselectable(id: FocusId) {
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.outline.multiselectable = true;
        }
    });
}

/// Declares that `container` keeps focus while a cursor walks the controls inside it, and how to read which one the cursor is on now: the row of a tree, the item of a toolbar. `None` while there is no cursor, or its control is not built.
///
/// What lets a reader announce the item the arrows moved to, which it otherwise never hears of: focus itself never moves.
pub fn set_active_descendant(container: FocusId, read: impl Fn() -> Option<FocusId> + 'static) {
    let read: Rc<dyn Fn() -> Option<FocusId>> = Rc::new(read);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(container) {
            entry.active_descendant = Some(read);
        }
    });
}

/// Declares that `id` decides what another control shows, and how to read which one that is now: the list a combobox opens, the menu a button drops. `None` while there is none, or it is not built.
///
/// What tells a reader where the list it was told is open went, and what lets the control's [cursor](set_active_descendant) rest on a row of that list rather than only on one inside the control itself.
pub fn set_controls(id: FocusId, read: impl Fn() -> Option<FocusId> + 'static) {
    let read: Rc<dyn Fn() -> Option<FocusId>> = Rc::new(read);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.controls = Some(read);
        }
    });
}

/// Declares the box whose words say more of `id`, after its own description, and how to read which box that is now: a note drawn beside a field's label, such as a tag saying it is recommended. `None` while there is none.
///
/// The box is read as the words drawn inside it, wherever it is drawn, so a reader hears it with the control as well as where it stands.
pub fn set_described_by(id: FocusId, read: impl Fn() -> Option<NodeId> + 'static) {
    let read: Rc<dyn Fn() -> Option<NodeId>> = Rc::new(read);
    with_focus(|s| {
        if let Some(entry) = s.entry_mut(id) {
            entry.described_by = Some(read);
        }
    });
}

/// The box whose words say more of `id`, read now; `None` when it declared none. Read inside `view()` for the same reason as [`toggled_state`].
pub fn described_by_state(id: FocusId) -> Option<NodeId> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.described_by.clone()))?;
    read()
}

/// One focusable as the accessibility layer sees it: where it is, what it is, and whether it is available.
pub struct Exposed {
    /// The focusable's id.
    pub id: FocusId,
    /// The box the focusable is.
    pub node: NodeId,
    /// What the focusable is.
    pub role: Role,
    /// Available to be activated. `false` is *announced*, not hidden — see [`ScopeReason`].
    pub enabled: bool,
    /// Its on/off state, for the controls that carry one: checked, pressed, selected or expanded as its role says.
    pub toggled: Option<Toggled>,
    /// Its value, for the controls that carry one.
    pub value: Option<Value>,
    /// What it says after its name, role and state, as help rather than identity. See [`set_description`].
    pub description: Option<String>,
    /// Whether what it holds fails its checks. See [`set_invalid`].
    pub invalid: bool,
    /// Whether it must be filled in. See [`set_required`].
    pub required: bool,
    /// Whether its value can be read but not changed. See [`set_readonly`].
    pub readonly: bool,
    /// Whether it is at work on what it was last asked. See [`set_busy`].
    pub busy: bool,
    /// The axis it lays out or moves along, for a control that has one, such as a slider or a list.
    pub orientation: Option<Axis>,
    /// Whether a tree row with rows under it shows them; `None` for a leaf and for every other control.
    pub expanded: Option<bool>,
    /// Whether a row that is chosen or not is also ticked, unticked or partly ticked; `None` for a control without such a check. See [`set_checked`].
    pub checked: Option<Toggled>,
    /// What it opens; `None` for a control that opens nothing.
    pub has_popup: Option<HasPopup>,
    /// The chord that runs the same command, in `aria-keyshortcuts` syntax; `None` where it declared none or what it declared names no chord.
    pub keyboard_shortcut: Option<Arc<str>>,
    /// Its place among the items of its set, such as the third of five; `None` for a control outside one.
    pub position: Option<SetPosition>,
    /// Which way a column header says the rows are sorted by its column; `None` for every other control.
    pub sort: Option<SortDirection>,
    /// Whether a list box, a grid or a tree lets more than one of its items be chosen at once.
    pub multiselectable: bool,
    /// The actions with a value or a selection in them it answers.
    pub supports: ActionSupport,
    /// The box whose words say more of it, after its own description. See [`set_described_by`].
    pub described_by: Option<NodeId>,
}

/// The focusables a screen reader should be told about, in the order they registered; a scroll area only while it is a stop of its own. A link among a paragraph's words is left out, since it is read with those words.
///
/// Deliberately the same `reachable` the keyboard walks, so the two can never disagree about what is on screen — with one distinction Tab has no use for: a control kept out of reach by being *disabled* is reported as present and unavailable, where one inside a closed dialog is not reported at all.
pub fn exposed() -> Vec<Exposed> {
    let order = with_focus_ref(|s| {
        // Called after the borrow drops: reading a state closure can read a signal, and that can flush effects back through this very slot.
        type Row = (
            FocusId,
            Option<NodeId>,
            Role,
            Option<Rc<dyn Fn() -> Toggled>>,
            Option<Rc<dyn Fn() -> Option<Value>>>,
            Help,
            Option<Rc<dyn Fn() -> Option<Axis>>>,
            Outline,
            ActionSupport,
        );
        s.order
            .iter()
            .filter(|e| e.among_words.is_none())
            .map(|e| {
                (
                    e.id,
                    e.node,
                    e.role.clone(),
                    e.toggled.clone(),
                    e.value.clone(),
                    e.help.clone(),
                    e.orientation.clone(),
                    e.outline.clone(),
                    e.actions.support(),
                )
            })
            .collect::<Vec<Row>>()
    });
    let gates = Reach::out_of_view();
    let idle = idle_scrollers(&Reach::of(gates.clone(), false));
    let read = Reach::of(gates, true);
    let disabled = Disabled::now();

    order
        .into_iter()
        .filter(|(id, ..)| !idle.contains(id))
        .filter_map(
            |(id, node, role, toggled, value, help, orientation, outline, supports)| {
                let node = node?;
                if !read.admits(Some(node)) {
                    return None;
                }
                let help = help.now();
                Some(Exposed {
                    id,
                    node,
                    role,
                    enabled: !disabled.at(node),
                    toggled: toggled.as_ref().map(|read| read()),
                    value: value.as_ref().and_then(|read| read()),
                    description: help.description,
                    invalid: help.invalid,
                    required: help.required,
                    readonly: help.readonly,
                    busy: help.busy,
                    orientation: orientation.and_then(|axis| axis()),
                    expanded: outline.expanded.as_ref().map(|read| read()),
                    checked: outline.checked.as_ref().map(|read| read()),
                    has_popup: outline.has_popup,
                    keyboard_shortcut: outline
                        .shortcut
                        .as_ref()
                        .and_then(|read| read())
                        .map(|chord| chord.aria(keyboard_convention()).into()),
                    position: outline.position,
                    sort: outline.sort.as_ref().and_then(|read| read()),
                    multiselectable: outline.multiselectable,
                    supports,
                    described_by: described_by_state(id),
                })
            },
        )
        .collect()
}

/// Whether the control `id` is disabled now, by itself or by any box it sits inside, as every reader is told: what a cursor walking controls it did not build passes over. Reactive; `false` for an id with no node.
pub fn is_disabled(id: FocusId) -> bool {
    node_of(id).is_some_and(disabled_at)
}

/// Whether `node` is disabled now, by itself or by any box it sits inside: a control in a disabled wrapper is as unavailable as the wrapper, and says so to every reader.
pub(crate) fn disabled_at(node: NodeId) -> bool {
    with_focus_ref(|s| s.layers).get();
    let line: Vec<NodeId> = crate::input_region::lineage(node).collect();
    // Only the wrappers around `node` are read, so a box re-emits when one of them is disabled and not when any other box is.
    let around: Vec<Rc<dyn Fn() -> bool>> = with_focus_ref(|s| {
        line.iter()
            .filter_map(|at| s.scopes_at.get(at))
            .flatten()
            .filter_map(|id| s.scopes.get(*id))
            .filter(|sc| sc.reason == ScopeReason::Disabled)
            .map(|sc| sc.showing.clone())
            .collect()
    });
    around.iter().any(|enabled| !enabled())
}

/// The scopes that disable a region, by the box they sit on, read once for a reader walking every control: [`disabled_at`] for each of them in the depth of the tree.
struct Disabled(FxHashMap<NodeId, Vec<Rc<dyn Fn() -> bool>>>);

impl Disabled {
    fn now() -> Self {
        let mut by_node: FxHashMap<NodeId, Vec<Rc<dyn Fn() -> bool>>> = FxHashMap::default();
        with_focus_ref(|s| {
            for scope in s
                .scopes
                .iter()
                .filter(|sc| sc.reason == ScopeReason::Disabled)
            {
                by_node
                    .entry(scope.node)
                    .or_default()
                    .push(scope.showing.clone());
            }
        });
        Self(by_node)
    }

    fn at(&self, node: NodeId) -> bool {
        crate::input_region::lineage(node).any(|at| {
            self.0
                .get(&at)
                .is_some_and(|enabled| enabled.iter().any(|enabled| !enabled()))
        })
    }
}

/// The layers drawn over the page, modal, modeless or click-through, read once for a reader walking a whole frame: what keeps a box that is not a control out of what a reader is told, by the rule [`exposed`] keeps a control out by, and what keeps a layer's words from naming the page under it.
pub(crate) struct Layers {
    modal: Vec<Layer>,
    overlays: Vec<Layer>,
}

/// A layer's box, whether it is showing, and the control it was opened from.
type Layer = (NodeId, Rc<dyn Fn() -> bool>, Option<NodeId>);

impl Layers {
    pub(crate) fn now() -> Self {
        with_focus_ref(|s| {
            let layer = |sc: &Scope| (sc.node, sc.showing.clone(), sc.owner);
            Self {
                modal: s
                    .traps
                    .iter()
                    .filter_map(|id| s.scopes.get(*id))
                    .filter(|sc| sc.reason == ScopeReason::NotShowing)
                    .map(layer)
                    .collect(),
                overlays: s
                    .overlays
                    .iter()
                    .filter_map(|id| s.scopes.get(*id))
                    .map(layer)
                    .collect(),
            }
        })
    }

    /// Whether `node` is out of reach behind the topmost modal layer that is up, which it is unless it is inside that layer or inside the control the layer was opened from.
    pub(crate) fn behind(&self, node: NodeId) -> bool {
        self.modal
            .iter()
            .rev()
            .find(|(_, showing, owner)| {
                showing() && !owner.is_some_and(|owner| crate::input_region::is_inside(node, owner))
            })
            .is_some_and(|(layer, ..)| !crate::input_region::is_inside(node, *layer))
    }

    /// Whether `node` is inside a modal layer that is up.
    pub(crate) fn modal_holds(&self, node: NodeId) -> bool {
        Self::up_around(&self.modal, node)
    }

    /// Whether `node` is inside a layer that is up, of whichever kind.
    pub(crate) fn holds(&self, node: NodeId) -> bool {
        Self::up_around(&self.overlays, node)
    }

    fn up_around(layers: &[Layer], node: NodeId) -> bool {
        layers
            .iter()
            .any(|(layer, showing, _)| showing() && crate::input_region::is_inside(node, *layer))
    }
}

/// Moves focus to the first reachable focusable inside `node`, reporting whether it found one.
///
/// What a dialog needs on open: the keyboard has to arrive somewhere inside it, or the user is left tabbing from wherever they were — which, now that a modal traps focus, means tabbing nowhere at all.
pub fn focus_first_in(node: NodeId) -> bool {
    match stops_in(node).first() {
        Some(&id) => {
            request(id);
            true
        }
        None => false,
    }
}

/// The reachable stops inside `node`, in Tab order: the first is where Tab into it lands, the checked radio of a group or a slider's first thumb.
pub fn stops_in(node: NodeId) -> Vec<FocusId> {
    tab_order()
        .into_iter()
        .filter(|stop| {
            stop.node
                .is_some_and(|widget| crate::input_region::is_inside(widget, node))
        })
        .map(|stop| stop.id)
        .collect()
}

/// Moves focus into `node` the way it is held now, as [`pass_to`] does: with its ring only if the focus it takes over showed one, so a dialog a press opened shows none. Whether there was anywhere to move to.
///
/// It goes, of what is in reach inside `node`, into a box inside it [marked to take the keyboard](mark_autofocus) while its mark reads true, one inside another such box winning over it and the first in reading order among the rest: onto that box itself where it is [registered as given](register_given), and otherwise inside it as the rest of this rule lands in `node`. Where no such box holds anything in reach, it goes to the first stop in reading order inside a box inside `node` marked with [`mark_start`]. Where the boxes so marked hold none, it goes to the first box registered as given, such as a dialog holding nothing to start on, and failing that to the first stop; where none is marked, to the first stop, and failing that to the first box registered as given. Where the last press was a finger's and that would land on a text field, which would raise the on-screen keyboard unasked, a box registered as given takes it instead.
pub fn pass_to_first_in(node: NodeId) -> bool {
    let inside: Vec<TabStop> = tab_order()
        .into_iter()
        .filter(|stop| held_in(stop.node, node))
        .collect();
    let given = given_in_reach();
    let to = match autofocused_in(node, &inside, &given) {
        Some(mark) => given
            .iter()
            .find(|candidate| candidate.node == Some(mark))
            .cloned()
            .or_else(|| {
                let held = inside
                    .iter()
                    .filter(|stop| held_in(stop.node, mark))
                    .cloned()
                    .collect();
                landing_in(mark, held, &given, false)
            }),
        None => landing_in(node, inside, &given, by_finger()),
    };
    match to {
        Some(to) => {
            pass_to(to.id);
            true
        }
        None => false,
    }
}

fn held_in(at: Option<NodeId>, region: NodeId) -> bool {
    at.is_some_and(|at| crate::input_region::is_inside(at, region))
}

/// The box inside `region` marked to take the keyboard that [`pass_to_first_in`] lands in, of those holding one of `inside` or [registered as given](register_given) among `given`.
fn autofocused_in(region: NodeId, inside: &[TabStop], given: &[TabStop]) -> Option<NodeId> {
    let marks: Vec<(NodeId, Rc<dyn Fn() -> bool>)> = with_focus_ref(|s| {
        s.autofocused
            .iter()
            .map(|(&mark, lands)| (mark, Rc::clone(lands)))
            .collect()
    });
    let holding: Vec<NodeId> = marks
        .into_iter()
        .filter(|(mark, lands)| *mark != region && held_in(Some(*mark), region) && lands())
        .map(|(mark, _)| mark)
        .filter(|&mark| {
            inside.iter().any(|stop| held_in(stop.node, mark))
                || given.iter().any(|candidate| candidate.node == Some(mark))
        })
        .collect();
    let innermost: Vec<NodeId> = holding
        .iter()
        .copied()
        .filter(|&mark| {
            !holding
                .iter()
                .any(|&other| other != mark && held_in(Some(other), mark))
        })
        .collect();
    inside.iter().chain(given).find_map(|stop| {
        innermost
            .iter()
            .copied()
            .find(|&mark| held_in(stop.node, mark))
    })
}

/// Whether the last press was a finger's, with no key pressed since.
fn by_finger() -> bool {
    pointer_focus_signal().peek()
        && matches!(
            crate::pointer::pointing_now(),
            crate::pointer::Pointing::Touch(_)
        )
}

/// Where the keyboard lands in `region`, whose stops in reach are `inside`, by [`pass_to_first_in`]'s rule once no box marked to take it decides.
fn landing_in(
    region: NodeId,
    inside: Vec<TabStop>,
    given: &[TabStop],
    by_finger: bool,
) -> Option<TabStop> {
    let starts: Vec<NodeId> = with_focus_ref(|s| {
        s.starts
            .iter()
            .copied()
            .filter(|&start| crate::input_region::is_inside(start, region))
            .collect()
    });
    let marked = inside
        .iter()
        .find(|stop| starts.iter().any(|&start| held_in(stop.node, start)));
    let given = given
        .iter()
        .find(|candidate| held_in(candidate.node, region))
        .cloned();
    let first = inside.first();
    let chosen = marked
        .or(match starts.is_empty() {
            true => first.or(given.as_ref()),
            false => given.as_ref().or(first),
        })
        .cloned()?;
    let raises_keyboard = with_focus_ref(|s| s.text_entries.contains(&chosen.id));
    match by_finger && raises_keyboard {
        true => given.or(Some(chosen)),
        false => Some(chosen),
    }
}

/// The boxes [registered as given](register_given) that Tab could reach were they stops, in reading order.
fn given_in_reach() -> Vec<TabStop> {
    let given: Vec<TabStop> = with_focus_ref(|s| {
        s.order
            .iter()
            .filter(|e| matches!(e.stop, Stop::Given))
            .map(|e| TabStop {
                id: e.id,
                node: e.node,
                role: e.role.clone(),
            })
            .collect()
    });
    if given.is_empty() {
        return given;
    }
    let reach = Reach::all();
    in_document_order(given)
        .into_iter()
        .filter(|candidate| reach.admits(candidate.node))
        .collect()
}

/// Marks `node` as where the keyboard starts when a region around it hands the keyboard in, as a dialog does as it opens. See [`pass_to_first_in`]. Withdrawn with [`unmark_start`].
pub fn mark_start(node: NodeId) {
    with_focus(|s| s.starts.insert(node));
}

/// Withdraws a mark made with [`mark_start`].
pub fn unmark_start(node: NodeId) {
    with_focus(|s| s.starts.remove(&node));
}

/// Marks `node` as where the keyboard lands, while `lands` reads true, when a region around it hands the keyboard in, over where that region would start it: the least destructive answer of a dialog, say, or the dialog itself. See [`pass_to_first_in`] for which of several wins. Withdrawn with [`unmark_autofocus`].
pub fn mark_autofocus(node: NodeId, lands: impl Fn() -> bool + 'static) {
    let lands: Rc<dyn Fn() -> bool> = Rc::new(lands);
    with_focus(|s| s.autofocused.insert(node, lands));
}

/// Withdraws a mark made with [`mark_autofocus`].
pub fn unmark_autofocus(node: NodeId) {
    with_focus(|s| s.autofocused.remove(&node));
}

/// Marks `node` as a box entered from the control around it that keeps the keyboard, as a grid's cell holding a field is entered from the grid, and `leave` as what hands the keyboard back to that control. Withdrawn with [`unmark_entered`].
///
/// While the keyboard is outside the box, the controls inside it are no Tab stops: that control reaches the box, and [`enter`] hands the keyboard in. Once the keyboard is inside, Tab walks them in place, going on from the last to the stop after them and back from the first to the stop before, and a field inside that [hands the keyboard back](hand_back) on Escape runs `leave`.
#[track_caller]
pub fn mark_entered(node: NodeId, leave: impl Into<KeptHandler>) {
    let leave = leave.into();
    with_focus(|s| s.entered.insert(node, leave));
    layers_changed();
}

/// [`mark_entered`], with Escape running `leave` as well while the keyboard is inside, once whatever layer was opened since it came in is put away. Belongs to the owner in force, which withdraws the dismissal with it; the mark itself is withdrawn with [`unmark_entered`].
#[track_caller]
pub(crate) fn keep_entered(node: NodeId, leave: impl Into<KeptHandler>) {
    let leave: KeptHandler = leave.into();
    mark_entered(node, leave.clone());
    let escape: Rc<Cell<Option<crate::DismissRegistration>>> = Rc::default();
    reactive_core::effect({
        let escape = Rc::clone(&escape);
        move || {
            let inside = use_holds_within(node);
            let leave = leave.clone();
            escape.set(inside.then(|| {
                crate::DismissRegistration::within(node, move |_: crate::CloseRequest| leave.run())
            }));
        }
    });
    reactive_core::on_cleanup(move || drop(escape.take()));
}

/// Withdraws a mark made with [`mark_entered`], as the box goes. Should the keyboard be inside it then, its `leave` runs once the batch settles, unless the keyboard went somewhere else meanwhile: the controls going with the box would otherwise leave it nowhere. A control inside such a box going while it holds the keyboard does the same.
pub fn unmark_entered(node: NodeId) {
    let (withdrawn, inside) = with_focus(|s| (s.entered.remove(&node), s.inside.contains(&node)));
    layers_changed();
    if let Some(leave) = withdrawn.filter(|_| inside) {
        leave_once_settled(leave);
    }
}

/// What hands the keyboard back to the control around a box [entered](mark_entered) from it that the keyboard is inside now, as it was when the keyboard arrived, if any.
fn entered_holding() -> Option<KeptHandler> {
    with_focus_ref(|s| s.inside.iter().find_map(|at| s.entered.get(at).cloned()))
}

/// Runs `leave` once the batch settles, should the keyboard be nowhere then: what hands it back to the control around a box entered from it once the box, or the control inside holding the keyboard, goes.
fn leave_once_settled(leave: KeptHandler) {
    let surface = reactive_core::current_surface();
    reactive_core::after_settle(move || {
        if reactive_core::current_surface() == surface && current().is_none() {
            leave.run();
        }
    });
}

/// The control the keyboard enters the box `node` at: of the stops inside it, the first in reading order, as Tab would reach it were the keyboard already inside, should `node` be [entered](mark_entered) from around it; a group of one stop answers by its stop now, and a control out of reach is left out. `None` while none is in reach. Reactive, as the gates and the groups it reads are, but not to controls joining or leaving the order, which [`use_node_of`] the answer follows.
pub fn entry_of(node: NodeId) -> Option<FocusId> {
    let placed: Vec<(TabStop, Stop, bool)> = with_focus_ref(|s| {
        s.order
            .iter()
            .filter(|e| e.stop.holds_focus())
            .filter_map(|e| {
                let stop = TabStop {
                    id: e.id,
                    node: Some(e.node?),
                    role: e.role.clone(),
                };
                Some((stop, e.stop.clone(), e.scrolls.is_some()))
            })
            .collect()
    });
    let asking = Asking::now();
    let inside: Vec<TabStop> = placed
        .into_iter()
        .filter(|(stop, _, _)| {
            stop.node
                .is_some_and(|at| crate::input_region::is_inside(at, node))
        })
        .filter(|(stop, kind, scroller)| {
            kind.is_stop(stop.id, &asking)
                && (!scroller || is_scroll_stop(stop.id))
                && !kept_out(stop.node, Some(node))
                && reachable(stop.node)
        })
        .map(|(stop, _, _)| stop)
        .collect();
    in_document_order(inside)
        .into_iter()
        .next()
        .map(|stop| stop.id)
}

/// Hands the keyboard into the box `node` at its [entry](entry_of), as [`pass_to`] does, reporting whether there was a control to take it: what Enter on a grid's cell holding a field does.
pub fn enter(node: NodeId) -> bool {
    match reactive_core::untrack(|| entry_of(node)) {
        Some(id) => {
            pass_to(id);
            true
        }
        None => false,
    }
}

/// Whether a box at or around `node`, other than `entering`, is [entered](mark_entered) from around it while the keyboard is not inside it, so a control at `node` is no stop now. Reactive: the caller runs again when such a box is marked or withdrawn, and when the keyboard enters or leaves one around `node`.
fn kept_out(node: Option<NodeId>, entering: Option<NodeId>) -> bool {
    with_focus_ref(|s| s.layers).get();
    let Some(node) = node.filter(|_| with_focus_ref(|s| !s.entered.is_empty())) else {
        return false;
    };
    let line: Vec<NodeId> = crate::input_region::lineage(node).collect();
    let marked: Vec<NodeId> = with_focus_ref(|s| {
        line.into_iter()
            .filter(|at| entering != Some(*at) && s.entered.contains_key(at))
            .collect()
    });
    marked.into_iter().any(|at| !within(at).get())
}

/// Whether the keyboard is on a control inside `node`, read without subscribing.
pub fn holds_within(node: NodeId) -> bool {
    focused_signal()
        .peek()
        .and_then(node_of)
        .is_some_and(|held| crate::input_region::is_inside(held, node))
}

/// [`holds_within`], read reactively: the caller runs again when the keyboard enters or leaves `node`.
pub(crate) fn use_holds_within(node: NodeId) -> bool {
    within(node).get()
}

/// Where focus was before something that holds it for a while took it — a dialog, a menu —: what that thing gives back when it closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remembered {
    id: FocusId,
}

/// Where focus is now, read without subscribing: what a dialog or a menu remembers as it opens. `None` with nothing focused.
pub fn remember() -> Option<Remembered> {
    let id = focused_signal().peek()?;
    Some(Remembered { id })
}

impl Remembered {
    /// Gives focus back [passed on](pass_to) from what held it inside, showing its ring as the last press or key says: a menu opened from the keyboard and picked from with a press gives it back without one, a dialog opened with a press and closed with Escape with one. Nothing if the widget is gone.
    pub fn restore(self) {
        if is_registered(self.id) {
            pass_to(self.id);
        }
    }
}

/// Whether the keyboard is inside `node` or nowhere at all, read without subscribing: whether something closing now has the keyboard to give back, or it went somewhere else on its own while the thing was open.
pub fn left_within(node: NodeId) -> bool {
    match focused_signal().peek() {
        None => true,
        Some(id) => node_of(id).is_some_and(|at| crate::input_region::is_inside(at, node)),
    }
}

/// Writes into `semantics` everything the focus order knows of the control `id`: whether it holds focus, whether it or a box around it is disabled, the state and number it carries, what it opens, where it sits, the row its cursor rests on, whether it is a part of another control, and how the keyboard reaches it.
pub(crate) fn describe(id: FocusId, semantics: &mut renderer_core::Semantics) {
    semantics.focused = is_told_focused(id);
    semantics.disabled = node_of(id).is_some_and(disabled_at);
    semantics.toggled = toggled_state(id);
    semantics.value = value_state(id);
    let help = help_state(id);
    semantics.description = help.description.map(Into::into);
    semantics.invalid = help.invalid;
    semantics.required = help.required;
    semantics.readonly = help.readonly;
    semantics.busy = help.busy;
    semantics.orientation = orientation_state(id);
    semantics.expanded = expanded_state(id);
    semantics.checked = checked_state(id);
    semantics.has_popup = has_popup_state(id);
    semantics.keyboard_shortcut = keyboard_shortcut_state(id).map(Into::into);
    semantics.position = position_state(id);
    semantics.sort = sort_state(id);
    semantics.multiselectable = multiselectable_state(id);
    semantics.active_descendant = active_descendant_state(id)
        .and_then(node_of)
        .map(|node| renderer_core::ElementId(node.into()));
    semantics.controls = controls_state(id)
        .and_then(node_of)
        .map(|node| renderer_core::ElementId(node.into()));
    semantics.described_by =
        described_by_state(id).map(|node| renderer_core::ElementId(node.into()));
    semantics.focusable = Some(focusable(id));
}

/// How the keyboard reaches `id` right now: whether Tab stops there, and which keys it keeps. A control inside a box [entered](mark_entered) from around it is a stop only while the keyboard is inside that box.
///
/// `declared` is the widget's own set for the state it is in; `None` takes `role`'s. A control out of reach keeps nothing, but the one a list or a menu that holds focus was opened from, which keeps the keyboard while it is open (a select's trigger), and one inside a modal that holds focus keeps Tab as well, because stepping inside the trap is Telar's and a host walking its own order would leave it. Reactive, like [`current`]: the box re-emits when a scope it sits in opens or closes.
pub fn focusable_of(id: FocusId, role: Role, declared: Option<ConsumedKeys>) -> Focusable {
    let entry = with_focus_ref(|s| {
        s.entry(id)
            .map(|e| (e.node, e.stop.clone(), e.scrolls.is_some()))
    });
    let Some((node, stop, scroller)) = entry else {
        return Focusable::default();
    };
    let reach = Reach::around(node, true);
    if !reach.admits(node) {
        return Focusable::default();
    }
    let consumes = declared.unwrap_or_else(|| role.consumed_keys());
    let trapped = reach.is_trapped();
    Focusable {
        tab_stop: stop.is_stop(id, &Asking::Followed)
            && (!scroller || tracks_scroll_stop(id))
            && !kept_out(node, None),
        consumes: if trapped {
            consumes | ConsumedKeys::TAB
        } else {
            consumes
        },
    }
}

/// Notes what holds focus as a pointer press begins, so a report of the focus the surface gives the box pressed is told apart from what the press did.
pub(crate) fn press_began() {
    let held = focused_signal().peek();
    with_focus(|s| s.before_press = Some(held));
}

pub(crate) fn press_ended() {
    with_focus(|s| s.before_press = None);
}

/// Follows a focus move the surface made on its own to the box `box_id` names (see [`Event::BoxFocused`]), reporting whether Telar's focus changed.
///
/// Taken as keyboard focus, so the ring shows. A box already focused is left alone: the move that reports it may be the echo of a tap that focused it first, and re-taking it would turn that tap's ring on. So is one reported while a press is held that moved focus itself, as one that opens a menu does: a document focuses the box pressed whatever the press did.
pub fn follow_box(box_id: renderer_core::ElementId) -> bool {
    // A presented control never holds focus: the document focusing a tapped row must not take focus from the tree that drives it.
    let found = with_focus_ref(|s| {
        s.order
            .iter()
            .find(|e| {
                e.stop.holds_focus()
                    && e.among_words.is_none()
                    && e.node.is_some_and(|node| u64::from(node) == box_id.0)
            })
            .map(|e| e.id)
    });
    let Some(id) = found else {
        return false;
    };
    let focused = focused_signal().peek();
    let moved_by_the_press =
        with_focus_ref(|s| s.before_press).is_some_and(|before| before != focused);
    if focused == Some(id) || moved_by_the_press {
        return false;
    }
    request(id);
    true
}

/// The box of every registered control that is one, so not the paragraph a link stands in, reachable now or not: a picture drawn inside one is that control's, even while a dialog over it keeps the keyboard and a reader away from it.
pub fn control_nodes() -> Vec<NodeId> {
    with_focus_ref(|s| {
        s.order
            .iter()
            .filter(|e| e.role.is_control() && e.among_words.is_none())
            .filter_map(|e| e.node)
            .collect()
    })
}

/// The control, or the row its owner walks, whose box `node` is, not one among the words of a paragraph it is.
pub(crate) fn control_on(node: NodeId) -> Option<FocusId> {
    with_focus_ref(|s| {
        s.order
            .iter()
            .find(|e| e.node == Some(node) && e.among_words.is_none())
            .map(|e| e.id)
    })
}

/// The role of the control whose box `node` is.
#[cfg(feature = "panels")]
pub(crate) fn role_on(node: NodeId) -> Option<Role> {
    role_of(control_on(node)?)
}

fn role_of(id: FocusId) -> Option<Role> {
    with_focus_ref(|s| s.entry(id).map(|entry| entry.role.clone()))
}

/// Whether `id` is still registered, so a caller restoring remembered focus does not aim at a widget that has since been dropped.
pub fn is_registered(id: FocusId) -> bool {
    with_focus_ref(|s| s.order.contains(id))
}

/// Moves focus one stop along the order. Past either end the surface's [boundary](set_boundary) decides: focus wraps, or with no modal up and a boundary that releases, clears and leaves the way it went for the frame to carry on outside.
fn step(dir: isize) {
    let order = tab_order();
    let travel = if dir > 0 {
        Travel::Forward
    } else {
        Travel::Backward
    };
    let n = order.len() as isize;
    let at = stepped_to(&order, stepped_from(), dir);
    if !(0..n).contains(&at) && releases() {
        with_focus(|s| s.departed = Some(travel));
        clear();
        return;
    }
    if n == 0 {
        return;
    }
    take_arriving(order[at.rem_euclid(n) as usize].id, false, Some(travel));
}

/// Where Tab goes on from: the control that holds the keyboard, or the one it was taken from as that could hold it no more.
fn stepped_from() -> Option<FocusId> {
    let focused = focused_signal().peek();
    focused.or_else(|| with_focus_ref(|s| s.stranded))
}

fn stepped_to(order: &[TabStop], from: Option<FocusId>, dir: isize) -> isize {
    if let Some(i) = from.and_then(|c| order.iter().position(|stop| stop.id == c)) {
        return i as isize + dir;
    }
    match from.and_then(|c| stops_before(order, c)) {
        Some(before) if dir > 0 => before as isize,
        Some(before) => before as isize - 1,
        None if dir > 0 => 0,
        None => order.len() as isize - 1,
    }
}

/// How many of `order` read before `id`, which is no stop now but stands somewhere: a [given](register_given) box, or a control that is disabled or hidden.
fn stops_before(order: &[TabStop], id: FocusId) -> Option<usize> {
    let absent = with_focus_ref(|s| {
        let entry = s.entry(id)?;
        Some(TabStop {
            id,
            node: Some(entry.node?),
            role: entry.role.clone(),
        })
    })?;
    let placed = in_document_order(order.iter().cloned().chain([absent]).collect());
    placed.iter().position(|stop| stop.id == id)
}

fn releases() -> bool {
    with_focus_ref(|s| s.boundary == FocusBoundary::Release) && !trapped()
}

/// Whether a layer that holds the keyboard inside itself is up on the active surface: a dialog, a drawer, an open menu or the list a select opens. Reactive: the caller runs again when such a layer is built, withdrawn, shown or put away.
///
/// What something on a clock waits on, so a notice does not leave while the reader is held inside a dialog and cannot reach it.
pub fn modal_layer_up() -> bool {
    with_focus_ref(|s| s.layers).get();
    trapped()
}

/// Whether a layer drawn over the page is up that was [opened from](set_scope_owner) a control inside `node`, as a menu's is from its button in a card. Reactive: the caller runs again when a layer is built, withdrawn, shown or put away, also while `node` is `None`, for a box not built yet, which nothing is opened from.
///
/// What a panel that goes once the pointer or the keyboard leaves it waits on, so it does not take away what was opened from it.
pub fn opened_within(node: Option<NodeId>) -> bool {
    with_focus_ref(|s| s.layers).get();
    let Some(node) = node else {
        return false;
    };
    Layers::now().overlays.iter().any(|(_, showing, owner)| {
        owner.is_some_and(|owner| crate::input_region::is_inside(owner, node)) && showing()
    })
}

/// Whether a modal is up and holding focus inside itself.
fn trapped() -> bool {
    let traps: Vec<Rc<dyn Fn() -> bool>> = with_focus_ref(|s| {
        s.traps
            .iter()
            .filter_map(|id| s.scopes.get(*id))
            .map(|scope| scope.showing.clone())
            .collect()
    });
    traps.iter().any(|showing| showing())
}

/// States what Tab past the last focusable, or Shift+Tab past the first, does in the active surface. [`Release`](FocusBoundary::Release) clears focus instead of wrapping and leaves the way it went for the surrounding tree to read; a modal up inside still holds Tab within itself.
pub(crate) fn set_boundary(boundary: FocusBoundary) {
    with_focus(|s| s.boundary = boundary);
}

/// What Tab past an end of the focus order does in the active surface.
pub(crate) fn boundary() -> FocusBoundary {
    with_focus_ref(|s| s.boundary)
}

/// Which of Tab and Shift+Tab, pressed now, would leave the active surface: only under a boundary that releases, with no modal up, and while the focused control does not keep Tab for itself.
pub fn tab_leaves() -> TabLeaves {
    if !releases() {
        return TabLeaves::default();
    }
    let focused = focused_signal().peek();
    if focused.is_some_and(|id| consumes(id, ConsumedKeys::TAB)) {
        return TabLeaves::default();
    }
    let order = tab_order();
    let from = stepped_from();
    let leaves = |dir| !(0..order.len() as isize).contains(&stepped_to(&order, from, dir));
    TabLeaves {
        forward: leaves(1),
        backward: leaves(-1),
    }
}

/// Which way the keyboard last stepped out of the active surface whose boundary releases, forgetting it.
pub(crate) fn take_departure() -> Option<Travel> {
    with_focus(|s| s.departed.take())
}

/// Focus arriving at the active surface from the tree around it, by the keyboard: to the first focusable, or the last when `backwards`, unless one holds it already. Answers whether one holds it now.
pub fn arrive(backwards: bool) -> bool {
    if current().is_none() {
        with_focus(|s| s.stranded = None);
        step_toward(backwards);
        take_departure();
    }
    current().is_some()
}

/// Tab, or Shift+Tab, `key`, pressed while the active surface holds the keyboard of the tree around it: offered through `dispatch` first, then moving focus unless something took it. Answers whether focus stepped past the last focusable, or the first, which in a surface whose boundary releases leaves nothing focused for the tree around to carry on from.
pub fn tab(key: &Event, dispatch: impl FnOnce(&Event) -> EventResult) -> bool {
    // A step off the end that something other than this Tab made is no reason for this one to leave.
    take_departure();
    let backwards =
        matches!(key, Event::KeyPressed(KeyPress { modifiers, .. }) if modifiers.is_shift);
    if dispatch(key) != EventResult::Handled {
        step_toward(backwards);
    }
    take_departure().is_some()
}

pub(crate) fn step_toward(backwards: bool) {
    if backwards {
        focus_previous();
    } else {
        focus_next();
    }
}

/// Which way the step that gave `id` focus went, when the latest request for focus was such a step for `id`: what tells Shift+Tab arriving at a composite from Tab arriving at it.
pub(crate) fn arrived_by(id: FocusId) -> Option<Travel> {
    with_focus_ref(|s| {
        s.arrival
            .filter(|(at, _)| *at == id)
            .map(|(_, travel)| travel)
    })
}

#[cfg(test)]
#[path = "focus.test.rs"]
mod tests;

#[cfg(test)]
#[path = "focus.order.test.rs"]
mod order_tests;

/// The checked state `id` declared, read now.
///
/// `None` both for a control that carries no such state and for one nothing has registered. Reading it here rather than through [`exposed`] is what lets a widget put its own state on the box it draws: the reading happens inside `view()`, so the box re-emits when the state changes, which a snapshot taken afterwards could never do.
pub fn toggled_state(id: FocusId) -> Option<Toggled> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.toggled.clone()))?;
    Some(read())
}

/// The value `id` declared, read now. Read inside `view()` for the same reason as [`toggled_state`].
pub fn value_state(id: FocusId) -> Option<Value> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.value.clone()))?;
    read()
}

/// The help `id` declared, read now; nothing said for a control that declared none. Read inside `view()` for the same reason as [`toggled_state`].
fn help_state(id: FocusId) -> HelpNow {
    with_focus(|s| s.entry(id).map(|e| e.help.clone()))
        .map(|help| help.now())
        .unwrap_or_default()
}

/// Where the caret and the selection of the field `id` are, read now; `None` for a control that declared no caret.
pub fn text_selection_state(id: FocusId) -> Option<TextSelection> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.text_selection.clone()))?;
    Some(read())
}

/// Where each line of the field `id` after the first begins, read now; empty for text on one line and for a control that is no field.
pub fn line_starts_state(id: FocusId) -> Vec<usize> {
    with_focus(|s| s.entry(id).and_then(|e| e.line_starts.clone()))
        .map_or_else(Vec::new, |read| read())
}

/// The axis `id` declared, if any.
pub fn orientation_state(id: FocusId) -> Option<Axis> {
    let orientation = with_focus(|s| s.entry(id).and_then(|e| e.orientation.clone()))?;
    orientation()
}

/// Whether `id` shows the rows under it, read now; `None` for a leaf and for anything that does not expand. Read inside `view()` for the same reason as [`toggled_state`].
pub fn expanded_state(id: FocusId) -> Option<bool> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.outline.expanded.clone()))?;
    Some(read())
}

/// Whether `id` is ticked, unticked or partly ticked apart from its own on/off state, read now; `None` for a control that carries no such check. Read inside `view()` for the same reason as [`toggled_state`].
pub fn checked_state(id: FocusId) -> Option<Toggled> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.outline.checked.clone()))?;
    Some(read())
}

/// The chord `id` said runs its command, in `aria-keyshortcuts` syntax under the active surface's keyboard convention; `None` if it said none.
pub fn keyboard_shortcut_state(id: FocusId) -> Option<String> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.outline.shortcut.clone()))?;
    Some(read()?.aria(keyboard_convention()))
}

/// What `id` said it opens, if it said.
pub fn has_popup_state(id: FocusId) -> Option<HasPopup> {
    with_focus(|s| s.entry(id).and_then(|e| e.outline.has_popup))
}

/// Where `id` said it sits, if it said.
pub fn position_state(id: FocusId) -> Option<SetPosition> {
    with_focus(|s| s.entry(id).and_then(|e| e.outline.position))
}

/// Which way `id` said the rows are sorted by the column it heads, read now. Read inside `view()` for the same reason as [`toggled_state`].
pub fn sort_state(id: FocusId) -> Option<SortDirection> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.outline.sort.clone()))?;
    read()
}

/// Whether `id` said it lets more than one of its items be chosen at once.
pub fn multiselectable_state(id: FocusId) -> bool {
    with_focus(|s| s.entry(id).is_some_and(|e| e.outline.multiselectable))
}

/// The control the cursor of `container` rests on, read now; `None` when it declared no cursor, or names a control no longer registered. Read inside `view()` for the same reason as [`toggled_state`].
pub fn active_descendant_state(container: FocusId) -> Option<FocusId> {
    let read = with_focus(|s| s.entry(container).and_then(|e| e.active_descendant.clone()))?;
    read().filter(|item| is_registered(*item))
}

/// The control `id` decides what is shown in, read now; `None` when it declared none, or names a control no longer registered. Read inside `view()` for the same reason as [`toggled_state`].
pub fn controls_state(id: FocusId) -> Option<FocusId> {
    let read = with_focus(|s| s.entry(id).and_then(|e| e.controls.clone()))?;
    read().filter(|item| is_registered(*item))
}

#[cfg(test)]
#[path = "focus.guard.test.rs"]
mod guard_tests;

#[cfg(test)]
#[path = "focus.stranded.test.rs"]
mod stranded_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "focus.model.test.rs"]
mod model_tests;

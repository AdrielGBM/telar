use std::cell::{Cell, RefCell};
use std::rc::Rc;

use telar::focus::{self, Remembered};
use telar::{Key, NamedKey, NodeId, RwSignal, effect, memo, on_cleanup, untrack};

use crate::overlays::toast::toast::ToastId;

/// The notice whose buttons hold the keyboard.
#[derive(Clone, Copy)]
struct Held {
    id: ToastId,
    /// Whether the keyboard got there by a key, which is on its way through the stack, rather than by the press that is putting the notice away.
    by_key: bool,
}

struct Stack {
    /// Where each notice's card stands.
    cards: RefCell<Vec<(ToastId, RwSignal<Option<NodeId>>)>>,
    /// The notices in view, in the order they stand in, as they last stood with `held` among them.
    stood: RefCell<Vec<ToastId>>,
    held: Cell<Option<Held>>,
    /// Where the keyboard was before it came into the stack.
    before: Cell<Option<Remembered>>,
}

/// Where the keyboard goes as it comes into a [`toaster`](crate::toaster)'s stack and as the notice it is on goes.
#[derive(Clone)]
pub(crate) struct ToastKeyboard {
    stack: Rc<Stack>,
}

impl ToastKeyboard {
    /// The keyboard of a stack whose notices in view `shown` reads, in the order they stand in.
    pub(crate) fn new(shown: impl Fn() -> Vec<ToastId> + 'static) -> Self {
        let stack = Rc::new(Stack {
            cards: RefCell::default(),
            stood: RefCell::default(),
            held: Cell::new(None),
            before: Cell::new(None),
        });
        let shown = memo(shown);
        effect({
            let stack = Rc::clone(&stack);
            move || {
                let (shown, on) = (shown.get(), focus::current());
                let by_key = on.is_some_and(focus::is_focus_visible);
                untrack(|| stack.follow(shown, on.is_some(), by_key));
            }
        });
        Self { stack }
    }

    /// Says that the notice `id` is drawn on the box `card` receives, for as long as the owner in force lives.
    pub(crate) fn stands_on(&self, id: ToastId, card: RwSignal<Option<NodeId>>) {
        self.stack.cards.borrow_mut().push((id, card));
        let stack = Rc::clone(&self.stack);
        on_cleanup(move || stack.cards.borrow_mut().retain(|(held, _)| *held != id));
    }

    /// Takes the keyboard to the notice `newest` on F8, and back to where it was when it is in the stack already; answers whether it moved.
    pub(crate) fn key(&self, key: &Key, newest: Option<ToastId>) -> bool {
        let modifiers = telar::modifiers();
        if !matches!(key, Key::Named(NamedKey::F8)) || !modifiers.is_plain() || modifiers.is_shift {
            return false;
        }
        match self.stack.held.get() {
            Some(_) => self.stack.give_back(),
            None => newest.is_some_and(|newest| self.stack.enter(newest)),
        }
    }
}

impl Stack {
    fn follow(&self, shown: Vec<ToastId>, focused: bool, by_key: bool) {
        let on = self.card_with_keyboard();
        if let Some(held) = self.held.get()
            && !shown.contains(&held.id)
            && (!focused || on == Some(held.id))
        {
            self.held.set(None);
            let next = held.by_key.then(|| self.after(held.id, &shown)).flatten();
            if !next.is_some_and(|next| self.enter(next)) {
                self.give_back();
            }
            return;
        }
        match on {
            Some(id) => {
                self.held.set(Some(Held { id, by_key }));
                self.stood.replace(shown);
            }
            None => {
                self.held.set(None);
                self.before.set(focus::remember());
            }
        }
    }

    fn card_with_keyboard(&self) -> Option<ToastId> {
        self.cards
            .borrow()
            .iter()
            .find(|(_, card)| card.peek().is_some_and(focus::holds_within))
            .map(|(id, _)| *id)
    }

    /// The notice that takes the place of `gone` among those `shown`: the one that stood after it, or else the one before.
    fn after(&self, gone: ToastId, shown: &[ToastId]) -> Option<ToastId> {
        let stood = self.stood.borrow();
        let at = stood.iter().position(|id| *id == gone)?;
        let still = |id: &&ToastId| shown.contains(id);
        stood[at + 1..]
            .iter()
            .find(still)
            .or_else(|| stood[..at].iter().rev().find(still))
            .copied()
    }

    fn enter(&self, id: ToastId) -> bool {
        let card = self
            .cards
            .borrow()
            .iter()
            .find(|(held, _)| *held == id)
            .and_then(|(_, card)| card.peek());
        let first = card.and_then(|card| focus::stops_in(card).first().copied());
        if let Some(first) = first {
            focus::pass_to(first);
        }
        first.is_some()
    }

    fn give_back(&self) -> bool {
        match self.before.take() {
            Some(before) => before.restore(),
            None => focus::clear(),
        }
        true
    }
}

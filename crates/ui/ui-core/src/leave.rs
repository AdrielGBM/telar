//! [`hold_leave`]: keeping a person on work they would lose by leaving, and the question that asks them first.
//!
//! Whoever is about to take a page or a window away asks here ([`ask_to_leave`], [`ask_to_close`]), and the application answers with UI of its own, so nothing under this names a route or a window system.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

use platform_core::{WindowCommand, push_window_command};
use reactive_core::{
    OwnerId, after_settle, effect, on_cleanup, owner_in_force, owner_within, provide_context,
    untrack, with_context,
};

use crate::KeptHandler;
use crate::surface_context::HomeSurface;

/// What a person is leaving, as the question about it words it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaveCause {
    /// The page the work is on: going back, or another page put in its place.
    Page,
    /// The window or the terminal the application runs in.
    Window,
}

type Move = Box<dyn FnOnce()>;

reactive_core::surface_local! {
    /// The move the question asked last on this surface is about.
    slot ASKED: Weak<RefCell<Option<Move>>> = Weak::new();
    access with_asked, with_asked_ref;
    context AskedContext;
}

/// A person leaving work they would lose, held until the application says what they chose: [`go`](Self::go) leaves, and dropping it stays. While the application keeps it the question counts as being up, and a window asked to close again asks again.
///
/// One attempt to leave hands out one, and a later attempt another in its place: the earlier one leaves nowhere from then on.
#[derive(Clone)]
pub struct Leave {
    cause: LeaveCause,
    home: HomeSurface,
    go: Rc<RefCell<Option<Move>>>,
}

impl Leave {
    fn new(cause: LeaveCause, go: impl FnOnce() + 'static) -> Self {
        Self {
            cause,
            home: HomeSurface::here(),
            go: Rc::new(RefCell::new(Some(Box::new(go)))),
        }
    }

    /// Leaves, as they asked to: the work this was asked about is not asked about again, and other work the same move would lose is, one question after the other. Does nothing a second time.
    pub fn go(&self) {
        let go = self.go.borrow_mut().take();
        if let Some(go) = go {
            self.home.with_entered(go);
        }
    }

    /// What they are leaving.
    pub fn cause(&self) -> LeaveCause {
        self.cause
    }
}

impl fmt::Debug for Leave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Leave")
            .field("cause", &self.cause)
            .field("is_open", &self.go.borrow().is_some())
            .finish()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct HoldId(u64);

/// Where a page stands among the others of its application, which decides what becomes of the work held on it; see [`place_holds`].
pub trait HoldPlace {
    /// Whether the page is still where a person left their work. One a route stack took away and keeps is not: they answered for the work on it, so nothing asks about it again until it is come back to. Read as a signal is, by whoever tracks it.
    fn stands(&self) -> bool {
        true
    }

    /// The owners of the pages shown over it, topmost first: work on one of them is asked about before the work here.
    fn covered_by(&self) -> Vec<OwnerId> {
        Vec::new()
    }

    /// Brings the page into view, so that a question asked on it is seen, and says whether that took anything.
    fn show(&self) -> bool;
}

/// The places around a hold, outermost first.
#[derive(Clone, Default)]
struct Places(Rc<Vec<Rc<dyn HoldPlace>>>);

impl Places {
    fn around() -> Self {
        with_context(Self::clone).unwrap_or_default()
    }

    fn stand(&self) -> bool {
        self.0.iter().all(|place| place.stands())
    }

    fn covered_by(&self) -> Vec<OwnerId> {
        self.0.iter().flat_map(|place| place.covered_by()).collect()
    }

    fn show(&self) -> bool {
        let shown = self.0.iter().filter(|place| place.show());
        shown.count() > 0
    }
}

#[derive(Clone)]
struct Hold {
    id: HoldId,
    owner: Option<OwnerId>,
    home: HomeSurface,
    places: Places,
    /// Whether it counts for the platform, which is told before it ends the application without asking it.
    counts: bool,
    unsaved: KeptHandler<fn() -> bool>,
    ask: KeptHandler<fn(Leave)>,
    /// The move the last question of this hold was about.
    asked: Weak<RefCell<Option<Move>>>,
}

impl Hold {
    /// Whether leaving would lose work, subscribing whoever tracks it.
    fn holds(&self) -> bool {
        let holds = || self.places.stand() && self.unsaved.run();
        self.home.with_entered(holds).unwrap_or(false)
    }

    /// The pages over the one it is on.
    fn covered_by(&self) -> Vec<OwnerId> {
        let covered_by = || untrack(|| self.places.covered_by());
        self.home.with_entered(covered_by).unwrap_or_default()
    }

    /// [`holds`](Self::holds) right now, subscribing nobody.
    fn is_in_force(&self) -> bool {
        untrack(|| self.holds())
    }
}

reactive_core::dropless_thread_local! {
    /// In the order they were made. One list for the thread, each hold with its surface: a stack moved from another surface still finds the holds inside its pages.
    static HOLDS: released Vec<Hold> = const { Vec::new() };
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

/// While `unsaved` reads true, leaving asks through `ask` instead of happening: a page taken off its stack, by a control, by the browser's or the phone's back, or by another page put in its place, and the window or the terminal closing.
///
/// `ask` shows the question, in the application's own UI on this surface, and answers it with the [`Leave`] it is handed: [`go`](Leave::go) once the person chose to leave, and nothing at all to stay. `unsaved` is read at the moment of leaving, subscribing nobody, so a handler that saves and then navigates is not asked; inside a handler a memo is a step behind the signals it reads, so read those.
///
/// ```ignore
/// let asking: RwSignal<Option<Leave>> = signal(None);
/// hold_leave(move || signup.is_dirty(), move |leave| asking.set(Some(leave)));
/// ```
///
/// The hold lasts as long as the owner it is made under, and holds the page that owner is part of, however deep inside it. Pushing a page over it, switching tabs or changing its parameters loses nothing, so nothing is asked. Work held in several places is asked about one after the other, the topmost page first.
pub fn hold_leave(unsaved: impl Fn() -> bool + 'static, ask: impl Fn(Leave) + 'static) {
    let id = NEXT_ID.with(|next| {
        next.set(next.get() + 1);
        HoldId(next.get())
    });
    let home = HomeSurface::here();
    let hold = Hold {
        id,
        owner: owner_in_force(),
        home,
        places: Places::around(),
        counts: false,
        unsaved: unsaved.into(),
        ask: ask.into(),
        asked: Weak::new(),
    };
    HOLDS.with(|holds| holds.borrow_mut().push(hold.clone()));
    effect(move || {
        let counts = hold.holds();
        untrack(|| count(&hold.home, id, counts));
    });
    on_cleanup(move || {
        count(&home, id, false);
        // Dropped with the list released: what a hold captured is the caller's, and its `Drop` may make or withdraw another.
        let withdrawn = HOLDS.with(|holds| {
            let mut holds = holds.borrow_mut();
            let at = holds.iter().position(|hold| hold.id == id)?;
            Some(holds.remove(at))
        });
        drop(withdrawn);
    });
}

/// Notes whether the hold `id` of `home` has work to lose, telling the platform where that makes it the first one on its surface, or leaves none.
fn count(home: &HomeSurface, id: HoldId, counts: bool) {
    let change = HOLDS.with(|holds| {
        let mut holds = holds.borrow_mut();
        let any_counts = |holds: &[Hold]| {
            let mut here = holds
                .iter()
                .filter(|hold| hold.home.handle() == home.handle());
            here.any(|hold| hold.counts)
        };
        let before = any_counts(&holds);
        holds.iter_mut().find(|hold| hold.id == id)?.counts = counts;
        let after = any_counts(&holds);
        (before != after).then_some(after)
    });
    if let Some(is_held) = change {
        home.with_entered(|| push_window_command(WindowCommand::HoldUnload(is_held)));
    }
}

/// Has every [`hold_leave`] made from now on under the current owner stand in `place`, inside the places an owner above it named the same way.
///
/// What a route stack says of each page it builds, and a set of tabs of each tab, so that the work on one that is out of sight is asked about where the person sees the question.
pub fn place_holds(place: impl HoldPlace + 'static) {
    let around = Places::around();
    let places = around.0.iter().cloned();
    provide_context(Places(Rc::new(
        places.chain([Rc::new(place) as _]).collect(),
    )));
}

/// The owner each hold with work to lose was made under, the last made first, subscribing nobody: what says where in an application the work lies that leaving would ask about.
pub fn holds_in_force() -> Vec<OwnerId> {
    let holds: Vec<Hold> = HOLDS.with(|holds| holds.borrow().clone());
    let in_force = holds.iter().rev().filter(|hold| hold.is_in_force());
    in_force.filter_map(|hold| hold.owner).collect()
}

/// What is being left, which says whose holds are asked.
#[derive(Clone)]
enum Left {
    Pages(Vec<OwnerId>),
    Window,
}

impl Left {
    fn cause(&self) -> LeaveCause {
        match self {
            Self::Pages(_) => LeaveCause::Page,
            Self::Window => LeaveCause::Window,
        }
    }

    /// The hold to ask next: the last made on the first page that has one in force, past those answered already.
    fn next_hold(&self, answered: &[HoldId]) -> Option<Hold> {
        let holds: Vec<Hold> = HOLDS.with(|holds| holds.borrow().clone());
        let first = |is_left: &dyn Fn(&Hold) -> bool| {
            holds
                .iter()
                .rev()
                .find(|hold| !answered.contains(&hold.id) && is_left(hold) && hold.is_in_force())
                .cloned()
        };
        let first_on = |pages: &[OwnerId]| {
            pages.iter().find_map(|page| {
                first(&|hold| hold.owner.is_some_and(|owner| owner_within(owner, *page)))
            })
        };
        let mut next = match self {
            Self::Pages(pages) => first_on(pages),
            Self::Window => {
                let here = HomeSurface::here().handle();
                first(&|hold| hold.home.handle() == here)
            }
        }?;
        while let Some(over) = first_on(&next.covered_by()) {
            next = over;
        }
        Some(next)
    }
}

/// Asks the next hold in force past the ones `answered`, or hands `go` back where there is none.
fn ask(left: Left, mut answered: Vec<HoldId>, go: Move) -> Result<(), Move> {
    let Some(hold) = left.next_hold(&answered) else {
        return Err(go);
    };
    answered.push(hold.id);
    let asked = Leave::new(left.cause(), move || {
        if let Err(go) = ask(left, answered, go) {
            go();
        }
    });
    if let Some(earlier) = hold.asked.upgrade() {
        earlier.borrow_mut().take();
    }
    HOLDS.with(|holds| {
        if let Some(held) = holds
            .borrow_mut()
            .iter_mut()
            .find(|held| held.id == hold.id)
        {
            held.asked = Rc::downgrade(&asked.go);
        }
    });
    let has_moved = hold.home.with_entered(|| {
        with_asked(|last| *last = Rc::downgrade(&asked.go));
        untrack(|| hold.places.show())
    });
    let question = move || {
        hold.home.with_entered(|| hold.ask.run(asked));
    };
    match has_moved {
        // Asked once the page is in view, for the question to take the keyboard.
        Some(true) => after_settle(question),
        _ => question(),
    }
    Ok(())
}

/// Asks a person before the pages built under the owners `pages`, topmost first, are taken away: `true` where a [`hold_leave`] inside one of them has work to lose, and `go` then runs once they have chosen to leave each piece of it. `false` where nothing does, for the caller to take them away itself; `go` is dropped.
///
/// What a route stack asks before it lets a page go. `go` may run much later, so it makes its move on the stack as it is by then.
pub fn ask_to_leave(pages: Vec<OwnerId>, go: impl FnOnce() + 'static) -> bool {
    ask(Left::Pages(pages), Vec::new(), Box::new(go)).is_ok()
}

/// Asks a person before this surface closes, as [`ask_to_leave`] does before a page goes: `true` where a [`hold_leave`] on it has work to lose.
pub fn ask_to_close(go: impl FnOnce() + 'static) -> bool {
    ask(Left::Window, Vec::new(), Box::new(go)).is_ok()
}

/// Whether the application still has the question asked last on this surface: the [`Leave`] it was handed is kept somewhere and has not left. `false` once a person chose to stay, and where the question was lost before anyone saw it.
pub fn is_asking_to_leave() -> bool {
    with_asked_ref(Weak::upgrade).is_some_and(|go| go.borrow().is_some())
}

#[cfg(test)]
#[path = "leave.test.rs"]
mod tests;

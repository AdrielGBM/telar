//! What the devtools are told of the moves of a stack: who asked for each, and how it ended.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::rc::Rc;

use telar::panels::{Entry, Kept, Log};
use telar::{OwnerId, ask_to_leave, on_cleanup};

use crate::PageIdentity;

/// Who moves a stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    /// The application, or a person through a control of it.
    App,
    /// A link, or the application going to an address as one does.
    Link,
    /// The browser's or the phone's own history, or an address opened from outside.
    Platform,
    /// The guard, which came to answer otherwise.
    Guard,
    /// A page with unsaved work, uncovered for its question to be seen.
    Question,
    /// A button of the panel itself.
    Devtools,
}

impl Cause {
    fn told(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Link => "link",
            Self::Platform => "platform",
            Self::Guard => "guard",
            Self::Question => "question",
            Self::Devtools => "devtools",
        }
    }
}

enum Outcome<R> {
    /// The stack came to this one, which the guard may have made another than was asked for.
    Settled(Vec<R>),
    /// The guard redirects without end, so the stack stays as it was.
    Endless,
    /// The person is asked about the unsaved work it takes away.
    Asked,
    /// They chose to stay.
    Stayed,
}

enum Told<'a, R> {
    Move {
        cause: Cause,
        from: &'a [R],
        to: &'a [R],
        outcome: Outcome<R>,
    },
    Unknown {
        cause: Cause,
        address: String,
    },
}

type Tell<R> = Rc<dyn Fn(&Told<R>)>;

/// Where the moves of a stack are told, one for each host that shows it: a handle, and nothing in a build without the devtools.
pub(crate) struct Moves<R>(Kept<Rc<RefCell<Vec<Tell<R>>>>>);

impl<R> Default for Moves<R> {
    fn default() -> Self {
        Self(Kept::new(Rc::default))
    }
}

impl<R> Clone for Moves<R> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<R: Clone + 'static> Moves<R> {
    /// One that takes the stack `from` to `to`, as it was asked for, told by what becomes of it.
    pub(crate) fn asked_for(
        &self,
        cause: Cause,
        stacks: impl FnOnce() -> (Vec<R>, Vec<R>),
    ) -> Move<R> {
        Move(Kept::new(|| {
            let (from, to) = stacks();
            Rc::new(Asked {
                moves: self.clone(),
                cause,
                from,
                to,
                answer: Cell::new(Answer::Unasked),
            })
        }))
    }

    /// Tells of an address the routes know no page for.
    pub(crate) fn unknown(&self, cause: Cause, address: impl FnOnce() -> String) {
        self.0.read(|_| {
            let address = address();
            self.tell(&Told::Unknown { cause, address });
        });
    }

    fn tell(&self, told: &Told<R>) {
        self.0.read(|told_to| {
            let told_to = told_to.borrow().clone();
            told_to.iter().for_each(|tell| tell(told));
        });
    }
}

impl<R: PageIdentity> Moves<R> {
    /// Writes each move from now on in `log`, as those of `tab` where the stack is one of several, for as long as the reactive owner running now. `waits` says whether the guard has yet to answer for a page.
    pub(crate) fn tell_in(
        &self,
        log: Log,
        tab: impl FnOnce() -> Option<String>,
        waits: impl Fn(&R) -> bool + 'static,
    ) {
        self.0.read(|told_to| {
            let tab = tab();
            let tell: Tell<R> = Rc::new(move |told| {
                if !matches!(told, Told::Move { from, to, .. } if from == to) {
                    log.record(|| entry_of(told, tab.as_deref(), &waits));
                }
            });
            told_to.borrow_mut().push(tell.clone());
            let told_to = Rc::downgrade(told_to);
            on_cleanup(move || {
                if let Some(told_to) = told_to.upgrade() {
                    told_to.borrow_mut().retain(|held| !Rc::ptr_eq(held, &tell));
                }
            });
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// Nobody was asked, or the move was told of as it was answered.
    Unasked,
    Pending,
    Left,
    Stayed,
}

struct Asked<R: Clone + 'static> {
    moves: Moves<R>,
    cause: Cause,
    from: Vec<R>,
    to: Vec<R>,
    answer: Cell<Answer>,
}

impl<R: Clone + 'static> Asked<R> {
    fn tell(&self, outcome: Outcome<R>) {
        self.moves.tell(&Told::Move {
            cause: self.cause,
            from: &self.from,
            to: &self.to,
            outcome,
        });
    }
}

/// A move somebody asked for, until what becomes of it is known.
pub(crate) struct Move<R: Clone + 'static>(Kept<Rc<Asked<R>>>);

impl<R: Clone + 'static> Move<R> {
    /// Tells that it took the stack to `settled`.
    pub(crate) fn settled(&self, settled: &[R]) {
        self.0
            .read(|asked| asked.tell(Outcome::Settled(settled.to_vec())));
    }

    /// Tells that the guard left nothing to move to.
    pub(crate) fn endless(&self) {
        self.0.read(|asked| asked.tell(Outcome::Endless));
    }

    /// [`ask_to_leave`], telling that the person is asked, and that they stayed where they do.
    pub(crate) fn ask(&self, leaving: Vec<OwnerId>, go: impl FnOnce() + 'static) -> bool {
        let pending = Pending(self.0.clone());
        let is_asking = ask_to_leave(leaving, move || {
            pending.left();
            go();
        });
        if is_asking {
            self.0.read(|asked| match asked.answer.get() {
                Answer::Unasked => {
                    asked.answer.set(Answer::Pending);
                    asked.tell(Outcome::Asked);
                }
                Answer::Stayed => asked.tell(Outcome::Stayed),
                Answer::Pending | Answer::Left => {}
            });
        }
        is_asking
    }
}

/// Held by what leaves once the person chose to, so that letting go of it is how they stay.
struct Pending<R: Clone + 'static>(Kept<Rc<Asked<R>>>);

impl<R: Clone + 'static> Pending<R> {
    fn left(&self) {
        self.0.read(|asked| asked.answer.set(Answer::Left));
    }
}

impl<R: Clone + 'static> Drop for Pending<R> {
    fn drop(&mut self) {
        self.0.read(|asked| match asked.answer.get() {
            Answer::Unasked => asked.answer.set(Answer::Stayed),
            Answer::Pending => {
                asked.answer.set(Answer::Stayed);
                asked.tell(Outcome::Stayed);
            }
            Answer::Left | Answer::Stayed => {}
        });
    }
}

fn entry_of<R: PageIdentity>(
    told: &Told<R>,
    tab: Option<&str>,
    waits: &impl Fn(&R) -> bool,
) -> Entry {
    let (what, told) = match told {
        Told::Unknown { cause, address } => {
            ("Unknown address", format!("{address} · {}", cause.told()))
        }
        Told::Move {
            cause,
            from,
            to,
            outcome,
        } => {
            let (what, left, reached) = change(from, to);
            let ended = ended(to, outcome, waits);
            let moved = from_to(&place_of(left), &place_of(reached));
            (what, format!("{moved} · {} · {ended}", cause.told()))
        }
    };
    Entry::new(what).with(match tab {
        Some(tab) => format!("{tab}: {told}"),
        None => told,
    })
}

/// What a move from one stack to the other is called, and the entries it is told by: the top of each, or the topmost of those it puts another in the place of.
fn change<'a, R: PageIdentity>(from: &'a [R], to: &'a [R]) -> (&'static str, &'a R, &'a R) {
    let tops = (&from[from.len() - 1], &to[to.len() - 1]);
    match to.len().cmp(&from.len()) {
        Ordering::Greater => ("Pushed", tops.0, tops.1),
        Ordering::Less => ("Went back", tops.0, tops.1),
        Ordering::Equal => {
            let mut pairs = from.iter().zip(to).rev();
            let (left, reached) = pairs.find(|(a, b)| a != b).unwrap_or(tops);
            let what = match left.is_same_page(reached) {
                true => "Changed parameters",
                false => "Replaced",
            };
            (what, left, reached)
        }
    }
}

fn ended<R: PageIdentity>(to: &[R], outcome: &Outcome<R>, waits: &impl Fn(&R) -> bool) -> String {
    let settled = match outcome {
        Outcome::Settled(settled) => settled,
        Outcome::Endless => return "redirected without end".to_owned(),
        Outcome::Asked => return "asked".to_owned(),
        Outcome::Stayed => return "stayed".to_owned(),
    };
    let shown = &settled[settled.len() - 1];
    match (to.last() != Some(shown), waits(shown)) {
        (true, false) => format!("redirected to {}", place_of(shown)),
        (true, true) => format!("redirected to {}, waiting", place_of(shown)),
        (false, true) => "waiting".to_owned(),
        (false, false) => "made".to_owned(),
    }
}

/// The page of `route` with its parameters, as an address writes them.
pub(crate) fn place_of<R: PageIdentity>(route: &R) -> String {
    route.page_name() + &route.page_parameters()
}

pub(crate) fn from_to(from: &str, to: &str) -> String {
    format!("{from} → {to}")
}

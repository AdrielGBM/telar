//! [`Pace`]: work asked for more often than it should run, and [`delayed`]: a value followed only once it has held.
//!
//! A search that waits for the typing to stop, a layout saved once the drag is over, a size sent at most ten times a second: each is a call that many events make and few should carry out. A [`Pace`] says which of them do, and [`Paced`] is the handle they call. The value still waiting is held there and not by a timer, so it can be run early, forgotten, or handed over as the component that owns it goes.
//!
//! Every wait passes as a [`run_after`](crate::run_after) does, on the clock of the surface it was made in, and on the thread's once that surface is gone: nothing is drawn meanwhile, and a test moves it with [`advance_clock`](crate::advance_clock).
//!
//! Which one to use, given what may be lost, is told with examples in [docs/timing.md](https://github.com/AdrielGBM/telar/blob/main/docs/timing.md).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use reactive_local::detached;

use crate::home::Home;
use crate::runtime::untracked;
use crate::timer::run_after_outlasting_surface;
use crate::{
    IntoReactive, Kept, Reactive, ReadSignal, RwSignal, Timer, batch, effect, memo, on_cleanup,
    on_leaving, signal,
};

/// Which calls of a burst run.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PaceEdge {
    /// The first at once, and none of the others.
    Leading,
    /// The latest, once the wait is over.
    Trailing,
    /// The first at once, and the latest once the wait is over when there was more than one.
    Both,
}

/// What becomes of the value still waiting when the owner of a [`Paced`] is disposed, or the application may not run again ([`on_leaving`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AtDisposal {
    /// It runs then, while every signal of that owner can still be read: for a write that must land. An application that does run again goes on from there, with nothing waiting.
    Run,
    /// It is forgotten with its owner, and left waiting by an application that may not run again: for a state that only what is on screen shows.
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tempo {
    Debounce,
    Throttle,
}

/// How often what is called many times runs: [`debounce`](Self::debounce) waits for the calls to stop, [`throttle`](Self::throttle) runs at a steady rate while they go on. [`run`](Self::run) says what runs and hands back the [`Paced`] to call.
///
/// ```
/// use std::time::Duration;
/// use telar_reactive_core::{AtDisposal, Pace, advance_clock, fire_timers, signal};
///
/// let saved = signal(String::new());
/// let save = Pace::debounce(Duration::from_millis(500))
///     .at_most(Duration::from_secs(5))
///     .run(AtDisposal::Run, move |text| saved.set(text));
///
/// save.call("o".to_owned());
/// save.call("one".to_owned());
/// assert_eq!(saved.get(), "");
///
/// advance_clock(Duration::from_millis(500));
/// fire_timers();
/// assert_eq!(saved.get(), "one");
/// ```
#[must_use = "a pace does nothing until `run` says what it paces"]
pub struct Pace {
    tempo: Tempo,
    wait: Rc<dyn Fn() -> Duration>,
    edge: PaceEdge,
    longest: Option<Rc<dyn Fn() -> Duration>>,
}

impl Pace {
    /// Waits until `wait` passes with no call, which each call starts again, and runs with the last value: [`PaceEdge::Trailing`] unless [`edge`](Self::edge) says otherwise. `wait` is read at each call, so one that follows a signal is followed from the next call on.
    pub fn debounce(wait: impl IntoReactive<Duration>) -> Self {
        Self::new(
            Tempo::Debounce,
            wait.into_source().keep(),
            PaceEdge::Trailing,
        )
    }

    /// Runs at most once every `every` while the calls go on, counted from the first: [`PaceEdge::Both`] unless [`edge`](Self::edge) says otherwise, so the first runs at once and the last always runs. `every` is read as each window opens.
    pub fn throttle(every: impl IntoReactive<Duration>) -> Self {
        Self::new(Tempo::Throttle, every.into_source().keep(), PaceEdge::Both)
    }

    fn new(tempo: Tempo, wait: Rc<dyn Fn() -> Duration>, edge: PaceEdge) -> Self {
        Self {
            tempo,
            wait,
            edge,
            longest: None,
        }
    }

    /// Which calls of a burst run.
    pub fn edge(self, edge: PaceEdge) -> Self {
        Self { edge, ..self }
    }

    /// Runs what is waiting once it has waited `longest`, though the calls go on: a state dragged for a minute is written meanwhile. With [`PaceEdge::Leading`] nothing ever waits, so it changes nothing.
    pub fn at_most(self, longest: impl IntoReactive<Duration>) -> Self {
        Self {
            longest: Some(longest.into_source().keep()),
            ..self
        }
    }

    /// The handle whose calls run `run` at this pace, until the owner in force here is disposed, when what still waits runs or is forgotten as `at_disposal` says. Made [detached](crate::detached), with no owner, it never ends: what lives longer than a component and yet ends is made under an [owner](crate::owner_scope) opened there.
    ///
    /// `run` runs in a batch, under the owner and in the surface this was called in, whoever calls the handle, and follows nothing it reads. It may call the same handle again, which starts a new burst.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn run<T: 'static>(self, at_disposal: AtDisposal, run: impl Fn(T) + 'static) -> Paced<T> {
        let shared = Rc::new(Shared {
            pace: self,
            at_disposal,
            home: Home::here(),
            state: RefCell::new(State {
                run: Some(Rc::new(run)),
                ..State::ended()
            }),
        });
        let ending = Rc::clone(&shared);
        on_cleanup(move || ending.end());
        if at_disposal == AtDisposal::Run {
            let leaving = Rc::clone(&shared);
            on_leaving(move || leaving.flush());
        }
        Paced {
            shared: Kept::shared(shared, |held| held.downcast().expect("pace type mismatch")),
        }
    }
}

/// What [`Pace::run`] hands back, to call as often as things happen. A `Copy` handle, so any number of closures take it. It ends with the owner it was made under; a call after that runs nothing.
pub struct Paced<T: 'static> {
    shared: Kept<Shared<T>>,
}

// Hand-written, because `#[derive]` would bound these on `T`, which names what is called with and never what the handle stores.
impl<T: 'static> Clone for Paced<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Paced<T> {}

impl<T: 'static> Paced<T> {
    /// Asks for a run with `value`, now or later as the pace says, in the place of any value still waiting.
    pub fn call(&self, value: T) {
        if let Some(shared) = self.shared.get() {
            shared.call(value);
        }
    }

    /// Runs what is waiting, in this call; nothing when nothing is. A debounce is then at rest, and a throttle's window starts again, so its rate holds.
    pub fn flush(&self) {
        if let Some(shared) = self.shared.get() {
            shared.flush();
        }
    }

    /// Forgets what is waiting. The next call is as the first.
    pub fn cancel(&self) {
        if let Some(shared) = self.shared.get() {
            shared.cancel();
        }
    }

    /// Whether a value is waiting to run, subscribing the caller: what a view shows as "Saving…".
    pub fn is_pending(&self) -> bool {
        self.shared.get().is_some_and(|shared| shared.is_pending())
    }
}

struct State<T> {
    /// `None` once this has ended, when a call does nothing.
    run: Option<Rc<dyn Fn(T)>>,
    waiting: Option<T>,
    /// The debounce's wait for the calls to stop, or the throttle's time until it may run again. At rest once it is over with no value waiting.
    window: Option<Timer>,
    limit: Option<Timer>,
    /// What [`Paced::is_pending`] reads, made once somebody asks.
    is_waiting: Option<RwSignal<bool>>,
}

impl<T> State<T> {
    fn ended() -> Self {
        Self {
            run: None,
            waiting: None,
            window: None,
            limit: None,
            is_waiting: None,
        }
    }
}

struct Shared<T: 'static> {
    pace: Pace,
    at_disposal: AtDisposal,
    home: Home,
    state: RefCell<State<T>>,
}

impl<T: 'static> Shared<T> {
    fn call(self: &Rc<Self>, value: T) {
        if self.has_ended() {
            return;
        }
        self.at_home(|| {
            let at_rest = self.is_at_rest();
            if at_rest || self.pace.tempo == Tempo::Debounce {
                self.open_window();
            }
            match self.pace.edge {
                PaceEdge::Leading | PaceEdge::Both if at_rest => self.carry_out(value),
                PaceEdge::Trailing | PaceEdge::Both => self.keep(value),
                PaceEdge::Leading => {}
            }
        });
    }

    fn flush(self: &Rc<Self>) {
        self.at_home(|| {
            if let Some(value) = self.take_waiting() {
                match self.pace.tempo {
                    Tempo::Debounce => self.close_window(),
                    Tempo::Throttle => self.open_window(),
                }
                self.carry_out(value);
            }
        });
    }

    fn cancel(&self) {
        self.close_window();
        drop(self.take_waiting());
    }

    fn window_is_over(self: &Rc<Self>) {
        self.at_home(|| {
            self.close_window();
            let Some(value) = self.take_waiting() else {
                return;
            };
            if self.pace.tempo == Tempo::Throttle && self.pace.edge == PaceEdge::Both {
                self.open_window();
            }
            self.carry_out(value);
        });
    }

    fn waited_long_enough(self: &Rc<Self>) {
        match self.pace.tempo {
            // The burst goes on, so its window is left to say when it is over.
            Tempo::Debounce => self.at_home(|| {
                if let Some(value) = self.take_waiting() {
                    self.carry_out(value);
                }
            }),
            Tempo::Throttle => self.flush(),
        }
    }

    /// Runs or forgets what is waiting, in whatever scope this is called from: the owner's own cannot be entered any more.
    fn end(&self) {
        let left = self.state.replace(State::ended());
        batch(|| {
            if let Some(is_waiting) = left.is_waiting {
                is_waiting.set_if_changed(false);
            }
            if let (Some(run), Some(value), AtDisposal::Run) =
                (left.run, left.waiting, self.at_disposal)
            {
                untracked(|| run(value));
            }
        });
    }

    fn is_pending(&self) -> bool {
        !self.has_ended() && self.waiting_signal().get()
    }

    fn has_ended(&self) -> bool {
        self.state.borrow().run.is_none()
    }

    fn is_at_rest(&self) -> bool {
        let state = self.state.borrow();
        state.waiting.is_none() && state.window.as_ref().is_none_or(Timer::is_over)
    }

    fn at_home(&self, f: impl FnOnce()) {
        batch(|| self.home.run(|| untracked(f)));
    }

    fn open_window(self: &Rc<Self>) {
        let window = self.after(&*self.pace.wait, Self::window_is_over);
        let replaced = self.state.borrow_mut().window.replace(window);
        drop(replaced);
    }

    fn close_window(&self) {
        let closed = self.state.borrow_mut().window.take();
        drop(closed);
    }

    fn keep(self: &Rc<Self>, value: T) {
        let replaced = self.state.borrow_mut().waiting.replace(value);
        if replaced.is_some() {
            return;
        }
        if let Some(longest) = self.pace.longest.as_deref() {
            let limit = self.after(longest, Self::waited_long_enough);
            self.state.borrow_mut().limit = Some(limit);
        }
        self.tell_waiting(true);
    }

    fn take_waiting(&self) -> Option<T> {
        let (value, limit) = {
            let mut state = self.state.borrow_mut();
            (state.waiting.take()?, state.limit.take())
        };
        drop(limit);
        self.tell_waiting(false);
        Some(value)
    }

    fn carry_out(&self, value: T) {
        let run = self.state.borrow().run.clone();
        if let Some(run) = run {
            run(value);
        }
    }

    fn after(self: &Rc<Self>, wait: &dyn Fn() -> Duration, then: fn(&Rc<Self>)) -> Timer {
        let shared: Weak<Self> = Rc::downgrade(self);
        run_after_outlasting_surface(wait(), move || {
            if let Some(shared) = shared.upgrade() {
                then(&shared);
            }
        })
    }

    fn tell_waiting(&self, now: bool) {
        let is_waiting = self.state.borrow().is_waiting;
        if let Some(is_waiting) = is_waiting {
            is_waiting.set_if_changed(now);
        }
    }

    fn waiting_signal(&self) -> RwSignal<bool> {
        let made = self.state.borrow().is_waiting;
        made.unwrap_or_else(|| {
            let now = self.state.borrow().waiting.is_some();
            let is_waiting = match self.home.owner {
                Some(_) => self.home.run(|| signal(now)),
                None => detached(|| signal(now)),
            };
            self.state.borrow_mut().is_waiting = Some(is_waiting);
            is_waiting
        })
    }
}

/// A signal that takes the value of `read` once that value has held for its `wait`, starting at `initial`.
///
/// The wait is asked of the value being taken, so one function serves a search that follows the typing but empties at once, and a mark that shows only what lasts and hides without delay. Going back to the value already shown cancels the wait, and a wait of zero is taken in the same flush. It ends with the owner in force here, and what still waits then is forgotten.
///
/// ```
/// use std::time::Duration;
/// use telar_reactive_core::{advance_clock, delayed, fire_timers, signal};
///
/// let sending = signal(true);
/// let is_slow = delayed(
///     false,
///     |on| if *on { Duration::from_millis(500) } else { Duration::ZERO },
///     move || sending.get(),
/// );
/// assert!(!is_slow.get());
///
/// advance_clock(Duration::from_millis(500));
/// fire_timers();
/// assert!(is_slow.get());
///
/// sending.set(false);
/// assert!(!is_slow.get());
/// ```
pub fn delayed<T: Clone + PartialEq + 'static>(
    initial: T,
    wait: impl Fn(&T) -> Duration + 'static,
    read: impl Fn() -> T + 'static,
) -> ReadSignal<T> {
    let shown = signal(initial);
    let latest = memo(read);
    let wait = Reactive::of(move || latest.with(&wait));
    let held = Rc::new(Cell::new(None));
    let wait_is_over = signal(());
    let waited = Rc::clone(&held);
    // Told to the effect rather than shown from here, where a change made in the same batch has yet to reach `latest`.
    let waiting = Pace::debounce(wait).run(AtDisposal::Cancel, move |value| {
        waited.set(Some(value));
        wait_is_over.set(());
    });
    effect(move || {
        wait_is_over.get();
        let value = latest.get();
        let has_held = held.take().is_some_and(|held| held == value);
        if shown.peek_with(|shown| *shown == value) {
            waiting.cancel();
        } else if has_held || untracked(|| wait.get()).is_zero() {
            waiting.cancel();
            shown.set(value);
        } else {
            waiting.call(value);
        }
    });
    shown.read_only()
}

#[cfg(test)]
#[path = "pace.test.rs"]
mod tests;

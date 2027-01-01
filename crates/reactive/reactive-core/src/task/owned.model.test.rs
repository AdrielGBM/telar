use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::num::NonZeroU64;
use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::sync::Mutex;
use std::task::{Context, Poll};
use std::time::Duration;

use test_generated::{Just, Strategy, any, collection, law, prop_oneof};
use web_time::Instant;

use super::*;
use crate::{
    OwnerId, PanicCatch, PanicPayload, Timer, advance_clock, advance_surface_clock,
    cancel_timers_for, current_owner, detached, dispose_owner, dispose_surface, enter_surface,
    fire_timers, next_timer_due, on_cleanup, owner_scope, reset_runtime, root_scope, run_after,
    set_panic_catch, set_surface_enter_hook, thread_clock_now, wait, with_current_surface,
    with_owner,
};

type Pick = usize;

/// Every surface keeps the work started in it, so nothing here runs on another thread: one let go of holds again before any starts. The first one stays open.
const SURFACES: [SurfaceHandle; 3] = [surface(1), surface(2), surface(3)];

const fn surface(id: u64) -> SurfaceHandle {
    SurfaceHandle::from_raw(NonZeroU64::new(id).expect("counted from one"))
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    Task {
        panics: bool,
    },
    Future {
        awaits: [Await; 2],
        between: Between,
    },
    Stream {
        items: u8,
        then: Leaves,
    },
}

/// What a future waits for.
#[derive(Clone, Copy, Debug)]
enum Await {
    Nothing,
    /// Its own next turn, asked for as it is polled.
    ATurn,
    Worker {
        panics: bool,
    },
    Answer(Reply),
    Time(u8),
}

#[derive(Clone, Copy, Debug)]
enum Reply {
    AtOnce,
    Never,
    Later,
}

/// What a future does itself, in the poll that ends the first of its waits.
#[derive(Clone, Copy, Debug)]
enum Between {
    Nothing,
    Panics,
    DisposesItsOwner,
    CancelsItself,
    Drains,
}

#[derive(Clone, Copy, Debug)]
enum Leaves {
    Closed,
    Open,
    Panicking,
}

#[derive(Clone, Copy, Debug)]
enum Whose {
    Owner(Pick),
    Nobody,
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Start {
        shape: Shape,
        whose: Whose,
        from: Pick,
    },
    Cancel {
        task: Pick,
        by_id: bool,
    },
    Send(Pick),
    LetGo(Pick),
    Drain,
    Dispose(Pick),
    DisposeOwn,
    Close(Pick),
    Pause(Pick),
    Resume(Pick),
    DropTimer(Pick),
}

#[derive(Clone, Debug)]
struct Behavior {
    acts: Vec<Act>,
    panics: bool,
    on_drop: Option<Act>,
}

#[derive(Clone, Debug)]
enum Operation {
    Open {
        parent: Pick,
        catches: bool,
    },
    OpenRoot {
        surface: Pick,
        catches: bool,
    },
    Start {
        shape: Shape,
        whose: Whose,
        from: Pick,
        behavior: Behavior,
    },
    Wait {
        delay: u8,
        whose: Whose,
        from: Pick,
        behavior: Behavior,
    },
    Cleanup {
        owner: Pick,
        act: Act,
    },
    Act(Act),
    RunWork(Pick),
    Advance(u8),
    AdvanceSurface(Pick, u8),
    Fire,
    /// Lets go of a surface that keeps nothing, or holds one that was let go.
    HoldOrRelease(Pick),
    /// Takes back the timers of a surface already closed, as its teardown ends by doing.
    ForgetTimers(Pick),
}

fn awaits() -> impl Strategy<Value = Await> {
    prop_oneof![
        1 => Just(Await::Nothing),
        1 => Just(Await::ATurn),
        3 => any::<u8>().prop_map(|odds| Await::Worker { panics: odds % 5 == 0 }),
        1 => Just(Await::Answer(Reply::AtOnce)),
        1 => Just(Await::Answer(Reply::Never)),
        3 => Just(Await::Answer(Reply::Later)),
        3 => (0..20u8).prop_map(Await::Time),
    ]
}

fn futures() -> impl Strategy<Value = Shape> {
    let between = prop_oneof![
        6 => Just(Between::Nothing),
        1 => Just(Between::Panics),
        1 => Just(Between::DisposesItsOwner),
        1 => Just(Between::CancelsItself),
        1 => Just(Between::Drains),
    ];
    (awaits(), awaits(), between).prop_map(|(first, second, between)| Shape::Future {
        awaits: [first, second],
        between,
    })
}

fn shapes() -> impl Strategy<Value = Shape> {
    prop_oneof![
        3 => any::<u8>().prop_map(|odds| Shape::Task { panics: odds % 4 == 0 }),
        5 => futures(),
        4 => (
            0..4u8,
            prop_oneof![
                3 => Just(Leaves::Closed),
                4 => Just(Leaves::Open),
                1 => Just(Leaves::Panicking),
            ],
        )
            .prop_map(|(items, then)| Shape::Stream { items, then }),
    ]
}

fn whose() -> impl Strategy<Value = Whose> {
    prop_oneof![
        3 => any::<Pick>().prop_map(Whose::Owner),
        1 => Just(Whose::Nobody),
    ]
}

fn starts() -> impl Strategy<Value = Act> {
    (shapes(), whose(), any::<Pick>()).prop_map(|(shape, whose, from)| Act::Start {
        shape,
        whose,
        from,
    })
}

fn acts() -> impl Strategy<Value = Act> {
    prop_oneof![
        3 => starts(),
        3 => (any::<Pick>(), any::<bool>())
            .prop_map(|(task, by_id)| Act::Cancel { task, by_id }),
        3 => any::<Pick>().prop_map(Act::Send),
        1 => any::<Pick>().prop_map(Act::LetGo),
        3 => Just(Act::Drain),
        2 => any::<Pick>().prop_map(Act::Dispose),
        4 => Just(Act::DisposeOwn),
        1 => any::<Pick>().prop_map(Act::Close),
        1 => any::<Pick>().prop_map(Act::Pause),
        1 => any::<Pick>().prop_map(Act::Resume),
        1 => any::<Pick>().prop_map(Act::DropTimer),
    ]
}

fn behaviors() -> impl Strategy<Value = Behavior> {
    let runs = prop_oneof![
        5 => (collection::vec(acts(), 0..3), any::<u8>().prop_map(|odds| odds % 3 == 0)),
        1 => Just((vec![Act::DisposeOwn], true)),
    ];
    let on_drop = prop_oneof![
        3 => Just(None),
        1 => starts().prop_map(Some),
        1 => acts().prop_map(Some),
    ];
    (runs, on_drop).prop_map(|((acts, panics), on_drop)| Behavior {
        acts,
        panics,
        on_drop,
    })
}

fn operations() -> impl Strategy<Value = Vec<Operation>> {
    let operation = prop_oneof![
        3 => (any::<Pick>(), any::<bool>())
            .prop_map(|(parent, catches)| Operation::Open { parent, catches }),
        2 => (any::<Pick>(), any::<bool>())
            .prop_map(|(surface, catches)| Operation::OpenRoot { surface, catches }),
        6 => (shapes(), whose(), any::<Pick>(), behaviors()).prop_map(
            |(shape, whose, from, behavior)| Operation::Start { shape, whose, from, behavior }
        ),
        3 => (0..20u8, whose(), any::<Pick>(), behaviors()).prop_map(
            |(delay, whose, from, behavior)| Operation::Wait { delay, whose, from, behavior }
        ),
        1 => (any::<Pick>(), acts()).prop_map(|(owner, act)| Operation::Cleanup { owner, act }),
        6 => acts().prop_map(Operation::Act),
        5 => any::<Pick>().prop_map(Operation::RunWork),
        2 => (0..20u8).prop_map(Operation::Advance),
        1 => (any::<Pick>(), 0..20u8).prop_map(|(surface, by)| Operation::AdvanceSurface(surface, by)),
        3 => Just(Operation::Fire),
        2 => any::<Pick>().prop_map(Operation::HoldOrRelease),
        1 => any::<Pick>().prop_map(Operation::ForgetTimers),
    ];
    collection::vec(operation, 0..200)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reached {
    AnOwnerGoneWithAValueWaiting,
    AnOwnerDisposedByItsOwnCallback,
    AValueDeliveredWhileItsOwnerAwaitsItsTurn,
    AStreamDrainedFromItsOwnItem,
    ATaskEndedByAnother,
    DetachedWorkDeliveredAfterItsSurface,
    ATimerFiredAfterItsOwner,
    ATimerDueInAClosedSurface,
    APanicAnsweredAboveAnOwnerThatWent,
    WorkThatPanickedBesideOther,
    WorkRefusedAsEverythingEnds,
    AFutureGivenUpWithItsWorkKept,
    AFutureGivenUpWithItsAnswerToCome,
    AFutureGivenUpWithItsWaitUnderWay,
    AFutureEndedInItsOwnPoll,
    AFutureWhosePollPanicked,
    AFutureThatRaisedThePanicOfItsWork,
    AFutureTakenThroughItsStepsWhereItIsHeld,
    AFutureLetGoWhileItsPollWasKept,
    AFutureNobodyAnswered,
    AWaitThatWentOnPastItsSurface,
}

const EVERY_STATE: [Reached; 21] = [
    Reached::AnOwnerGoneWithAValueWaiting,
    Reached::AnOwnerDisposedByItsOwnCallback,
    Reached::AValueDeliveredWhileItsOwnerAwaitsItsTurn,
    Reached::AStreamDrainedFromItsOwnItem,
    Reached::ATaskEndedByAnother,
    Reached::DetachedWorkDeliveredAfterItsSurface,
    Reached::ATimerFiredAfterItsOwner,
    Reached::ATimerDueInAClosedSurface,
    Reached::APanicAnsweredAboveAnOwnerThatWent,
    Reached::WorkThatPanickedBesideOther,
    Reached::WorkRefusedAsEverythingEnds,
    Reached::AFutureGivenUpWithItsWorkKept,
    Reached::AFutureGivenUpWithItsAnswerToCome,
    Reached::AFutureGivenUpWithItsWaitUnderWay,
    Reached::AFutureEndedInItsOwnPoll,
    Reached::AFutureWhosePollPanicked,
    Reached::AFutureThatRaisedThePanicOfItsWork,
    Reached::AFutureTakenThroughItsStepsWhereItIsHeld,
    Reached::AFutureLetGoWhileItsPollWasKept,
    Reached::AFutureNobodyAnswered,
    Reached::AWaitThatWentOnPastItsSurface,
];

#[derive(Clone, Copy, PartialEq)]
enum Mistake {
    None,
    ATaskOutlivesItsOwner,
    ATimerEndsWithItsOwner,
    TheFirstValueIsLost,
    AFutureIsNeverToldToGoOn,
    AHeldFutureGoesOnInAnyTurn,
}

type Reaches = Rc<RefCell<Vec<Reached>>>;

#[derive(Clone, Copy, PartialEq)]
enum Life {
    Alive,
    /// Disposed, and standing until its turn to be torn down comes.
    Released,
    Gone,
}

#[derive(Clone, Copy, PartialEq)]
enum Inside {
    ATeardown,
    AReset,
    Callbacks,
}

/// Has what runs until it drops known to run inside `it`.
struct Entered<'a>(&'a World);

impl<'a> Entered<'a> {
    fn new(world: &'a World, it: Inside) -> Self {
        world.inside.borrow_mut().push(it);
        Self(world)
    }
}

impl Drop for Entered<'_> {
    fn drop(&mut self) {
        self.0.inside.borrow_mut().pop();
    }
}

/// The owners disposed and not torn down yet, in the order they will be.
#[derive(Default)]
struct Turns {
    waiting: Vec<usize>,
    /// Those disposed since the turn under way came.
    released: Vec<usize>,
}

struct Owner {
    id: OwnerId,
    parent: Option<usize>,
    surface: SurfaceHandle,
    catches: bool,
    life: Life,
}

#[derive(Clone, Copy, PartialEq)]
enum Work {
    Kept,
    EndHeld,
    Done {
        panicked: bool,
    },
    /// A future's, which is done where it is polled.
    Polled,
}

enum HeldEnd {
    Answer(AnswerSender<()>),
    Emitter(Emitter<u32>),
}

/// What each wait of a future comes to, told apart in the value it ends with.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Came {
    AtOnce = 1,
    Worked = 2,
    Answered = 3,
    Unanswered = 4,
    InTime = 5,
    Panicked = 6,
}

/// When a wait of a future is over, on the clock of the surface it was made in, or on the thread's once that one took back its timers.
#[derive(Clone, Copy)]
struct Until {
    at: i64,
    surface: Option<SurfaceHandle>,
}

/// How far a future has come.
struct Progress {
    asked_in: SurfaceHandle,
    /// Whether it was told to go on and has yet to.
    is_woken: bool,
    /// What it waits for has come to, once it has.
    came: Option<Came>,
    until: Option<Until>,
    value: u32,
    polls: u64,
    /// The turn that polled it last.
    turn: Option<u64>,
}

/// What is polling futures.
#[derive(Clone, Copy)]
enum Turn {
    Drain(u64),
    /// The run of what a surface keeps, for the tasks started before the one it names.
    Held {
        surface: SurfaceHandle,
        before: usize,
    },
}

/// Work a surface keeps.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Job {
    task: usize,
    is_step: bool,
}

struct Started {
    handle: Task,
    kind: TaskKind,
    owner: Option<usize>,
    surface: SurfaceHandle,
    shape: Shape,
    end: Arc<Mutex<Option<HeldEnd>>>,
    work: Work,
    progress: Option<Progress>,
    waiting: VecDeque<u32>,
    sent: u32,
    delivered: u64,
    ending: Option<TaskEnding>,
    told_ended: usize,
    told_done: usize,
    let_go: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Wait {
    Until(i64),
    Paused { left: i64 },
    Over,
}

struct Waiting {
    handle: Option<Timer>,
    owner: Option<usize>,
    surface: SurfaceHandle,
    wait: Wait,
    let_go: usize,
}

#[derive(Clone, Copy)]
struct Raised(usize);

/// The panic of the work a future waits for.
struct WorkFailed(usize);

struct Panic {
    owner: Option<usize>,
    answered: bool,
}

#[derive(Clone, Copy)]
enum Captor {
    Task(usize),
    Timer(usize),
    Refused,
}

struct Captured {
    world: Rc<World>,
    by: Cell<Captor>,
    act: Option<Act>,
}

impl Drop for Captured {
    fn drop(&mut self) {
        if self.world.is_over.get() {
            return;
        }
        match self.by.get() {
            Captor::Task(task) => {
                let ending = self.world.ending(task);
                let task = &mut self.world.tasks.borrow_mut()[task];
                task.ending.get_or_insert(ending);
                task.let_go += 1;
            }
            Captor::Timer(timer) => {
                let timer = &mut self.world.timers.borrow_mut()[timer];
                // One due in a surface that closed goes without running.
                if timer.wait != Wait::Over && !self.world.is_open(timer.surface) {
                    self.world.reach(Reached::ATimerDueInAClosedSurface);
                    timer.wait = Wait::Over;
                }
                timer.let_go += 1;
            }
            Captor::Refused => {}
        }
        if let Some(act) = self.act {
            self.world.act(act);
        }
    }
}

struct Firing {
    due: Vec<usize>,
    /// The futures whose wait is among what is due.
    waits: Vec<usize>,
    last: Option<usize>,
    /// The ones paused meanwhile, whose turn may have passed by the time they are resumed.
    paused: Vec<usize>,
}

struct World {
    owners: RefCell<Vec<Owner>>,
    tasks: RefCell<Vec<Started>>,
    timers: RefCell<Vec<Waiting>>,
    panics: RefCell<Vec<Panic>>,
    kept: RefCell<[Vec<Job>; SURFACES.len()]>,
    held: RefCell<[bool; SURFACES.len()]>,
    turns_taken: Cell<u64>,
    turn: RefCell<Vec<Turn>>,
    open: RefCell<[bool; SURFACES.len()]>,
    gone: RefCell<[bool; SURFACES.len()]>,
    inside: RefCell<Vec<Inside>>,
    turns: RefCell<Turns>,
    is_over: Cell<bool>,
    began: Instant,
    now: Cell<i64>,
    leads: RefCell<[i64; SURFACES.len()]>,
    firing: RefCell<Option<Firing>>,
    under: RefCell<Vec<Option<usize>>>,
    delivering: RefCell<Vec<usize>>,
    /// The first thing that went against the model, kept until nothing it could unwind through is running.
    against: RefCell<Option<String>>,
    mistake: Mistake,
    reached: Reaches,
}

crate::dropless_thread_local! {
    /// The world being judged, for work that has to be `Send` and runs on this thread all the same.
    static JUDGED: released Weak<World> = const { Weak::new() };
}

fn judged() -> Rc<World> {
    let world = JUDGED.with(|world| world.borrow().upgrade());
    world.expect("work runs while the world it was started in stands")
}

fn pick(from: impl Iterator<Item = usize>, at: Pick) -> Option<usize> {
    let from: Vec<usize> = from.collect();
    let count = from.len();
    (count > 0).then(|| from[at % count])
}

fn index_of(surface: SurfaceHandle) -> usize {
    let index = SURFACES.iter().position(|it| *it == surface);
    index.expect("one of the surfaces")
}

impl World {
    fn new(mistake: Mistake, reached: Reaches) -> Rc<Self> {
        crate::thread_exit::release_thread();
        crate::runtime::set_current_surface(Some(SURFACES[0]));
        for surface in SURFACES {
            hold_tasks(surface);
        }
        let world = Rc::new(Self {
            owners: RefCell::default(),
            tasks: RefCell::default(),
            timers: RefCell::default(),
            panics: RefCell::default(),
            kept: RefCell::default(),
            held: RefCell::new([true; SURFACES.len()]),
            turns_taken: Cell::new(0),
            turn: RefCell::default(),
            open: RefCell::new([true; SURFACES.len()]),
            gone: RefCell::default(),
            inside: RefCell::default(),
            turns: RefCell::default(),
            is_over: Cell::new(false),
            began: thread_clock_now(),
            now: Cell::new(0),
            leads: RefCell::default(),
            firing: RefCell::new(None),
            under: RefCell::default(),
            delivering: RefCell::default(),
            against: RefCell::new(None),
            mistake,
            reached,
        });
        JUDGED.with(|judged| *judged.borrow_mut() = Rc::downgrade(&world));
        let entered = Rc::clone(&world);
        set_surface_enter_hook(move |surface, f| {
            if surface.is_some_and(|surface| entered.gone.borrow()[index_of(surface)]) {
                return f();
            }
            with_current_surface(surface, f);
        });
        world.open_root(0, false);
        world
    }

    fn reach(&self, state: Reached) {
        let mut reached = self.reached.borrow_mut();
        if !reached.contains(&state) {
            reached.push(state);
        }
    }

    /// Holds the code under test to the model from inside a callback or a drop, where a panic would be taken for one of the callback's own.
    fn expect(&self, holds: bool, what: impl FnOnce() -> String) {
        if !holds {
            self.against.borrow_mut().get_or_insert_with(what);
        }
    }

    fn is_open(&self, surface: SurfaceHandle) -> bool {
        self.open.borrow()[index_of(surface)]
    }

    fn is_alive(&self, owner: usize) -> bool {
        self.owners.borrow()[owner].life == Life::Alive
    }

    /// Whether what `owner` started may still run: what nobody owns always does, and one disposed from inside another's teardown stands until its turn in it.
    fn stands(&self, owner: Option<usize>) -> bool {
        owner.is_none_or(|owner| self.owners.borrow()[owner].life != Life::Gone)
    }

    fn is_tearing_down(&self) -> bool {
        self.inside.borrow().contains(&Inside::ATeardown)
    }

    /// Takes the teardown under way to have come to `owner`, and so to all that was disposed with it.
    fn turn_comes(&self, owner: usize) {
        let life = self.owners.borrow()[owner].life;
        self.expect(life != Life::Alive, || {
            format!("{owner} was torn down, alive")
        });
        if life != Life::Released {
            return;
        }
        let root = {
            let mut turns = self.turns.borrow_mut();
            // What a turn releases goes before what was waiting already.
            let released = std::mem::take(&mut turns.released);
            turns.waiting.splice(0..0, released);
            let next = turns
                .waiting
                .iter()
                .position(|&root| self.is_within(owner, root));
            turns
                .waiting
                .remove(next.expect("what is released waits for its turn"))
        };
        self.bury(|owner| self.is_within(owner, root));
        let left = self.tasks.borrow().iter().position(|task| {
            let went_before = |owner| !self.stands(Some(owner)) && !self.is_within(owner, root);
            task.ending.is_none() && task.owner.is_some_and(went_before)
        });
        self.expect(left.is_none(), || {
            format!("{root} was torn down before {left:?}, whose owner went first")
        });
    }

    fn bury(&self, goes: impl Fn(usize) -> bool) {
        let count = self.owners.borrow().len();
        let going: Vec<usize> = (0..count).filter(|&owner| goes(owner)).collect();
        for owner in going {
            self.owners.borrow_mut()[owner].life = Life::Gone;
        }
    }

    fn is_within(&self, owner: usize, ancestor: usize) -> bool {
        let owners = self.owners.borrow();
        let mut at = Some(owner);
        while let Some(owner) = at {
            if owner == ancestor {
                return true;
            }
            at = owners[owner].parent;
        }
        false
    }

    fn runs(&self, task: usize) -> bool {
        let task = &self.tasks.borrow()[task];
        task.ending.is_none() && task.let_go == 0
    }

    fn pick_owner(&self, at: Pick, from: usize) -> Option<usize> {
        let count = self.owners.borrow().len();
        pick((from..count).filter(|&owner| self.is_alive(owner)), at)
    }

    fn pick_surface(&self, at: Pick, from: usize) -> Option<SurfaceHandle> {
        let open = (from..SURFACES.len()).filter(|&at| self.is_open(SURFACES[at]));
        pick(open, at).map(|at| SURFACES[at])
    }

    fn pick_task(&self, at: Pick) -> Option<usize> {
        let count = self.tasks.borrow().len();
        let any = at.is_multiple_of(8);
        pick((0..count).filter(|&task| any || self.runs(task)), at)
    }

    fn pick_held_end(&self, at: Pick) -> Option<usize> {
        let tasks = self.tasks.borrow();
        let held = (0..tasks.len()).filter(|&task| tasks[task].work == Work::EndHeld);
        pick(held, at)
    }

    fn pick_timer(&self, at: Pick) -> Option<usize> {
        let timers = self.timers.borrow();
        let held = (0..timers.len()).filter(|&timer| timers[timer].handle.is_some());
        pick(held, at)
    }

    fn open_root(self: &Rc<Self>, surface: usize, catches: bool) {
        let surface = SURFACES[surface];
        let id = enter_surface(Some(surface), || root_scope().id());
        self.add_owner(id, None, surface, catches);
    }

    fn open_child(self: &Rc<Self>, parent: usize, catches: bool) {
        let (above, surface) = {
            let owner = &self.owners.borrow()[parent];
            (owner.id, owner.surface)
        };
        let id = enter_surface(Some(surface), || {
            with_owner(Some(above), || owner_scope().id())
        });
        self.add_owner(id, Some(parent), surface, catches);
    }

    fn add_owner(
        self: &Rc<Self>,
        id: OwnerId,
        parent: Option<usize>,
        surface: SurfaceHandle,
        catches: bool,
    ) {
        let owner = self.owners.borrow().len();
        self.owners.borrow_mut().push(Owner {
            id,
            parent,
            surface,
            catches,
            life: Life::Alive,
        });
        if catches {
            let world = Rc::clone(self);
            let answer = move |payload: PanicPayload| world.answer(owner, payload);
            set_panic_catch(id, Some(PanicCatch::Handle(Rc::new(answer))));
        }
    }

    fn catcher(&self, owner: Option<usize>) -> Option<usize> {
        let owners = self.owners.borrow();
        let mut at = owner;
        while let Some(owner) = at {
            if self.stands(Some(owner)) && owners[owner].catches {
                return Some(owner);
            }
            at = owners[owner].parent;
        }
        None
    }

    fn answer(&self, catcher: usize, payload: PanicPayload) -> Result<(), PanicPayload> {
        let Raised(panic) = *payload.downcast::<Raised>()?;
        let owner = self.panics.borrow()[panic].owner;
        self.expect(self.catcher(owner) == Some(catcher), || {
            format!("the panic {panic} was handed to {catcher}")
        });
        self.panics.borrow_mut()[panic].answered = true;
        if let Some(owner) = owner {
            if !self.is_alive(owner) {
                self.reach(Reached::APanicAnsweredAboveAnOwnerThatWent);
            } else if owner != catcher {
                self.dispose(owner);
            }
        }
        Ok(())
    }

    fn raise(&self, owner: Option<usize>) -> ! {
        let panic = self.panics.borrow().len();
        self.panics.borrow_mut().push(Panic {
            owner,
            answered: false,
        });
        panic_any(Raised(panic))
    }

    fn judging_panics(&self, f: impl FnOnce()) {
        let _inside = Entered::new(self, Inside::Callbacks);
        let before = self.panics.borrow().len();
        let outcome = catch_unwind(AssertUnwindSafe(f));
        let mut panics = self.panics.borrow_mut();
        let unanswered = (before..panics.len()).find(|&panic| !panics[panic].answered);
        for panic in panics[before..].iter().filter(|panic| !panic.answered) {
            let passed_over = self.catcher(panic.owner);
            self.expect(passed_over.is_none(), || {
                format!("nobody asked {passed_over:?} about a panic below it")
            });
        }
        let raised = outcome.err().map(|payload| {
            let raised = payload.downcast::<Raised>();
            raised
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
                .0
        });
        // While a panic unwinds already, a second one is not raised over it.
        let unraised = raised.is_none() && std::thread::panicking();
        self.expect(raised == unanswered || unraised, || {
            format!("{raised:?} came out, and {unanswered:?} was the first nobody answered for")
        });
        for panic in &mut panics[before..] {
            panic.answered = true;
        }
    }

    fn dispose(&self, victim: usize) {
        let id = self.owners.borrow()[victim].id;
        self.tear_down(vec![victim], || dispose_owner(id));
    }

    /// Runs `teardown` of `roots`, unless one under way puts it off until it has come to an end.
    fn tear_down(&self, roots: Vec<usize>, teardown: impl FnOnce()) {
        self.release(&roots);
        self.turns.borrow_mut().released.extend(roots);
        if self.is_tearing_down() {
            return teardown();
        }
        let inside = Entered::new(self, Inside::ATeardown);
        teardown();
        drop(inside);
        self.bury(|owner| !self.is_alive(owner));
        *self.turns.borrow_mut() = Turns::default();
    }

    fn close(&self, surface: SurfaceHandle) {
        self.open.borrow_mut()[index_of(surface)] = false;
        let count = self.owners.borrow().len();
        let on_it = |root: &usize| {
            let owner = &self.owners.borrow()[*root];
            owner.parent.is_none() && owner.life == Life::Alive && owner.surface == surface
        };
        let roots = (0..count).filter(on_it).collect();
        self.tear_down(roots, || dispose_surface(surface));
        self.gone.borrow_mut()[index_of(surface)] = true;
    }

    fn release(&self, roots: &[usize]) {
        let count = self.owners.borrow().len();
        let goes = |owner: &usize| {
            self.is_alive(*owner) && roots.iter().any(|&root| self.is_within(*owner, root))
        };
        let going: Vec<usize> = (0..count).filter(goes).collect();
        for (index, task) in self.tasks.borrow().iter().enumerate() {
            if !task.owner.is_some_and(|owner| going.contains(&owner)) {
                continue;
            }
            if task.ending.is_none() && !task.waiting.is_empty() {
                self.reach(Reached::AnOwnerGoneWithAValueWaiting);
            }
            if task.ending.is_none() {
                self.gives_up(index);
            }
            if self.delivering.borrow().contains(&index) {
                self.reach(Reached::AnOwnerDisposedByItsOwnCallback);
            }
        }
        for owner in going {
            self.owners.borrow_mut()[owner].life = Life::Released;
        }
    }

    /// Notes what a future that is still running waited for as it was ended.
    fn gives_up(&self, index: usize) {
        let task = &self.tasks.borrow()[index];
        let Some(progress) = &task.progress else {
            return;
        };
        if progress.came.is_some() {
            return;
        }
        let kept = self.kept.borrow();
        if progress.until.is_some() {
            self.reach(Reached::AFutureGivenUpWithItsWaitUnderWay);
        } else if task.work == Work::EndHeld {
            self.reach(Reached::AFutureGivenUpWithItsAnswerToCome);
        } else if kept
            .iter()
            .flatten()
            .any(|job| job.is_step && job.task == index)
        {
            self.reach(Reached::AFutureGivenUpWithItsWorkKept);
        }
    }

    fn started_by<R>(
        &self,
        whose: Whose,
        from: Pick,
        start: impl FnOnce() -> R,
    ) -> (R, Option<usize>, SurfaceHandle) {
        let from = self.pick_surface(from, 0).expect("the first stays open");
        let owner = match whose {
            Whose::Owner(at) => self.pick_owner(at, 0),
            Whose::Nobody => None,
        };
        let id = owner.map(|owner| self.owners.borrow()[owner].id);
        let started = enter_surface(Some(from), || match id {
            Some(id) => with_owner(Some(id), start),
            None => detached(start),
        });
        (started, owner, from)
    }

    fn start(self: &Rc<Self>, shape: Shape, whose: Whose, from: Pick, behavior: Behavior) {
        let task = self.tasks.borrow().len();
        let end = Arc::new(Mutex::new(None));
        let captured = Rc::new(Captured {
            world: Rc::clone(self),
            by: Cell::new(Captor::Refused),
            act: behavior.on_drop,
        });
        let accepted = !self.inside.borrow().contains(&Inside::AReset);
        self.expect(accepts_tasks() == accepted, || {
            format!("work is accepted: {}", !accepted)
        });
        if accepted {
            captured.by.set(Captor::Task(task));
        }
        let callback = Callback {
            task,
            behavior: Rc::new(behavior),
            has_run: Rc::default(),
            captured,
        };
        let kind = match shape {
            Shape::Task { .. } => TaskKind::Task,
            Shape::Future { .. } => TaskKind::Future,
            Shape::Stream { .. } => TaskKind::Stream,
        };
        let kept = Arc::clone(&end);
        if !accepted {
            let (handle, ..) = self.started_by(whose, from, || spawn(shape, callback, kept));
            self.expect(!handle.is_pending(), || {
                "work was accepted as all ends".into()
            });
            self.reach(Reached::WorkRefusedAsEverythingEnds);
            return;
        }
        if kind != TaskKind::Future {
            self.hold(self.pick_surface(from, 0).expect("the first stays open"));
        }
        let (handle, owner, from) = self.started_by(whose, from, || spawn(shape, callback, kept));
        let surface = owner.map_or(from, |owner| self.owners.borrow()[owner].surface);
        let progress = (kind == TaskKind::Future).then_some(Progress {
            asked_in: from,
            is_woken: true,
            came: None,
            until: None,
            value: 0,
            polls: 0,
            turn: None,
        });
        let work = match progress {
            Some(_) => Work::Polled,
            None => {
                let job = Job {
                    task,
                    is_step: false,
                };
                self.kept.borrow_mut()[index_of(from)].push(job);
                Work::Kept
            }
        };
        self.tasks.borrow_mut().push(Started {
            handle,
            kind,
            owner,
            surface,
            shape,
            end,
            work,
            progress,
            waiting: VecDeque::new(),
            sent: 0,
            delivered: 0,
            ending: None,
            told_ended: 0,
            told_done: 0,
            let_go: 0,
        });
    }

    fn wait(self: &Rc<Self>, delay: u8, whose: Whose, from: Pick, behavior: Behavior) {
        let timer = self.timers.borrow().len();
        let world = Rc::clone(self);
        let captured = Captured {
            world: Rc::clone(self),
            by: Cell::new(Captor::Timer(timer)),
            act: behavior.on_drop,
        };
        let callback = move || {
            let _captured = captured;
            world.fired(timer, &behavior);
        };
        let delay = i64::from(delay);
        let (handle, owner, from) =
            self.started_by(whose, from, || run_after(millis(delay), callback));
        let surface = owner.map_or(from, |owner| self.owners.borrow()[owner].surface);
        self.timers.borrow_mut().push(Waiting {
            handle: Some(handle),
            owner,
            surface,
            wait: Wait::Until(self.now_on(surface) + delay),
            let_go: 0,
        });
    }

    fn hold(&self, surface: SurfaceHandle) {
        hold_tasks(surface);
        self.held.borrow_mut()[index_of(surface)] = true;
    }

    fn is_held(&self, surface: SurfaceHandle) -> bool {
        self.held.borrow()[index_of(surface)]
    }

    fn is_polled_by_drains(&self, asked_in: SurfaceHandle) -> bool {
        !self.is_held(asked_in) || self.mistake == Mistake::AHeldFutureGoesOnInAnyTurn
    }

    fn hold_or_release(&self, surface: SurfaceHandle) {
        if !self.is_held(surface) {
            self.hold(surface);
        } else if self.kept.borrow()[index_of(surface)].is_empty() {
            let tasks = self.tasks.borrow();
            if tasks.iter().any(|task| self.awaits_a_poll(task, surface)) {
                self.reach(Reached::AFutureLetGoWhileItsPollWasKept);
            }
            self.held.borrow_mut()[index_of(surface)] = false;
            release_tasks(surface);
        }
    }

    fn awaits_a_poll(&self, task: &Started, asked_in: SurfaceHandle) -> bool {
        let progress = task.progress.as_ref();
        let is_asked = progress.is_some_and(|it| it.is_woken && it.asked_in == asked_in);
        task.ending.is_none() && is_asked
    }

    fn forget_timers(&self, surface: SurfaceHandle) {
        let lead = std::mem::take(&mut self.leads.borrow_mut()[index_of(surface)]);
        for task in self.tasks.borrow_mut().iter_mut() {
            let until = task.progress.as_mut().and_then(|it| it.until.as_mut());
            if let Some(until) = until.filter(|until| until.surface == Some(surface)) {
                self.reach(Reached::AWaitThatWentOnPastItsSurface);
                until.surface = None;
                until.at -= lead;
            }
        }
        cancel_timers_for(surface);
    }

    /// Changes how far the future `task` has come.
    fn progress<R>(&self, task: usize, change: impl FnOnce(&mut Progress) -> R) -> R {
        let progress = &mut self.tasks.borrow_mut()[task].progress;
        change(progress.as_mut().expect("only a future comes so far"))
    }

    /// Takes what the future `task` waits for to have come, and the future to have been told.
    fn comes(&self, task: usize, came: Came) {
        if self.tasks.borrow()[task].ending.is_none() {
            let told = self.mistake != Mistake::AFutureIsNeverToldToGoOn;
            self.progress(task, |progress| {
                progress.came = Some(came);
                progress.is_woken = told;
            });
        }
    }

    fn is_polled(&self, task: usize) {
        let ended = self.tasks.borrow()[task].ending;
        self.expect(ended.is_none(), || format!("{task} was polled, {ended:?}"));
        let (owner, surface) = {
            let task = &self.tasks.borrow()[task];
            (task.owner, task.surface)
        };
        self.expect(self.stands(owner), || {
            format!("{task} was polled after its owner")
        });
        self.is_home(owner, surface);
        self.rings_already(task);
        let turn = self.turn.borrow().last().copied();
        let (is_woken, asked_in, last, came) =
            self.progress(task, |it| (it.is_woken, it.asked_in, it.turn, it.came));
        self.expect(is_woken, || {
            format!("{task} was polled, and nothing woke it")
        });
        let goes_on = match turn {
            Some(Turn::Drain(turn)) => self.is_polled_by_drains(asked_in) && last != Some(turn),
            Some(Turn::Held { surface, before }) => {
                if came == Some(Came::Worked) {
                    self.reach(Reached::AFutureTakenThroughItsStepsWhereItIsHeld);
                }
                asked_in == surface && task < before
            }
            None => false,
        };
        self.expect(goes_on, || {
            format!("{task}, asked for in {asked_in:?}, was polled out of turn")
        });
        self.progress(task, |progress| {
            progress.is_woken = false;
            progress.polls += 1;
            progress.turn = match turn {
                Some(Turn::Drain(turn)) => Some(turn),
                _ => None,
            };
        });
    }

    /// Takes the wait of `task` to be over when the timers being run now include it, which may poll the future before the last of them has run.
    fn rings_already(&self, task: usize) {
        let rings = self.firing.borrow_mut().as_mut().is_some_and(|firing| {
            let at = firing.waits.iter().position(|&due| due == task);
            at.map(|at| firing.waits.swap_remove(at)).is_some()
        });
        if rings {
            self.progress(task, |progress| progress.until = None);
            self.comes(task, Came::InTime);
        }
    }

    /// Has `f` run as one turn that polls futures.
    fn in_turn(&self, turn: Turn, f: impl FnOnce()) {
        self.turn.borrow_mut().push(turn);
        self.judging_panics(f);
        self.turn.borrow_mut().pop();
    }

    fn take_a_turn(&self) {
        self.turns_taken.set(self.turns_taken.get() + 1);
        let turn = Turn::Drain(self.turns_taken.get());
        self.in_turn(turn, drain_tasks);
    }

    /// The end of `task` by a panic of its own, unless something ended it first.
    fn breaks(&self, task: usize, how: TaskEnding) {
        let task = &mut self.tasks.borrow_mut()[task];
        if task.told_ended == 0 {
            task.ending = Some(how);
        }
    }

    fn now_on(&self, surface: SurfaceHandle) -> i64 {
        self.now.get() + self.leads.borrow()[index_of(surface)]
    }

    fn due_by(&self, until: Until) -> i64 {
        let lead = until
            .surface
            .map(|surface| self.leads.borrow()[index_of(surface)]);
        until.at - lead.unwrap_or_default()
    }

    /// The futures that wait for time to pass, and when each has.
    fn waits(&self) -> Vec<(usize, i64)> {
        let tasks = self.tasks.borrow();
        let running = tasks
            .iter()
            .enumerate()
            .filter(|(_, task)| task.ending.is_none());
        running
            .filter_map(|(index, task)| {
                let until = task.progress.as_ref()?.until?;
                Some((index, self.due_by(until)))
            })
            .collect()
    }

    fn due(&self, timer: usize) -> Option<i64> {
        let timers = self.timers.borrow();
        match timers[timer].wait {
            Wait::Until(due) => Some(due - self.leads.borrow()[index_of(timers[timer].surface)]),
            Wait::Paused { .. } | Wait::Over => None,
        }
    }

    fn act(self: &Rc<Self>, act: Act) {
        let _done = match act {
            Act::Start { shape, whose, from } => {
                let quiet = Behavior {
                    acts: Vec::new(),
                    panics: false,
                    on_drop: None,
                };
                self.start(shape, whose, from, quiet);
                Some(())
            }
            Act::Cancel { task, by_id } => self.pick_task(task).map(|it| self.cancel(it, by_id)),
            Act::Send(at) => self.pick_held_end(at).map(|task| self.send(task)),
            Act::LetGo(at) => self.pick_held_end(at).map(|task| self.let_go_of_end(task)),
            Act::Drain => {
                self.take_a_turn();
                Some(())
            }
            Act::Dispose(at) => self.pick_owner(at, 1).map(|owner| self.dispose(owner)),
            Act::DisposeOwn => {
                let own = self.under.borrow().last().copied().flatten();
                let own = own.filter(|&owner| owner > 0 && self.is_alive(owner));
                own.map(|owner| self.dispose(owner))
            }
            Act::Close(at) => self.pick_surface(at, 1).map(|surface| self.close(surface)),
            Act::Pause(at) => self.pick_timer(at).map(|timer| self.pause(timer)),
            Act::Resume(at) => self.pick_timer(at).map(|timer| self.resume(timer)),
            Act::DropTimer(at) => self.pick_timer(at).map(|timer| self.drop_timer(timer)),
        };
    }

    fn cancel(&self, task: usize, by_id: bool) {
        let handle = self.tasks.borrow()[task].handle;
        let ran = self.runs(task);
        if ran {
            self.gives_up(task);
            self.tasks.borrow_mut()[task].ending = Some(TaskEnding::Canceled);
            if self.delivering.borrow().iter().any(|&other| other != task) {
                self.reach(Reached::ATaskEndedByAnother);
            }
        }
        if by_id {
            let ended = cancel_task(handle.id());
            self.expect(ended == ran, || {
                format!("canceling {task} answered {ended}")
            });
        } else {
            handle.cancel();
        }
        self.expect(!handle.is_pending(), || format!("{task} runs, canceled"));
    }

    fn send(&self, task: usize) {
        let (end, value) = {
            let task = &mut self.tasks.borrow_mut()[task];
            let value = task.sent;
            task.sent += 1;
            if task.ending.is_none() && task.progress.is_none() {
                task.waiting.push_back(value);
            }
            (Arc::clone(&task.end), value)
        };
        let held = end.lock().unwrap().take();
        match held {
            Some(HeldEnd::Emitter(emitter)) => {
                emitter.emit(value);
                *end.lock().unwrap() = Some(HeldEnd::Emitter(emitter));
            }
            Some(HeldEnd::Answer(answer)) => {
                self.tasks.borrow_mut()[task].work = Work::Polled;
                self.comes(task, Came::Answered);
                answer.send(());
            }
            None => unreachable!("only work that kept its end is asked"),
        }
    }

    fn let_go_of_end(&self, task: usize) {
        let end = {
            let task = &mut self.tasks.borrow_mut()[task];
            // An end let go as a panic unwinds is one the work lost to it, whoever holds it by then.
            task.work = match task.progress {
                Some(_) => Work::Polled,
                None => Work::Done {
                    panicked: std::thread::panicking(),
                },
            };
            Arc::clone(&task.end)
        };
        let held = end.lock().unwrap().take();
        if let Some(HeldEnd::Answer(_)) = &held {
            self.reach(Reached::AFutureNobodyAnswered);
            self.comes(task, Came::Unanswered);
        }
        drop(held);
    }

    fn drop_timer(&self, timer: usize) {
        let handle = {
            let timer = &mut self.timers.borrow_mut()[timer];
            timer.wait = Wait::Over;
            timer.handle.take()
        };
        drop(handle);
    }

    fn pause(&self, index: usize) {
        let handle = self.timers.borrow_mut()[index].handle.take();
        let handle = handle.expect("a timer that is held");
        handle.pause();
        let now = self.now_on(self.timers.borrow()[index].surface);
        let timer = &mut self.timers.borrow_mut()[index];
        timer.handle = Some(handle);
        if let Some(firing) = self.firing.borrow_mut().as_mut() {
            firing.paused.push(index);
        }
        if let Wait::Until(due) = timer.wait {
            timer.wait = Wait::Paused {
                left: (due - now).max(0),
            };
        }
    }

    fn resume(&self, timer: usize) {
        let handle = self.timers.borrow_mut()[timer].handle.take();
        let handle = handle.expect("a timer that is held");
        handle.resume();
        let now = self.now_on(self.timers.borrow()[timer].surface);
        let timer = &mut self.timers.borrow_mut()[timer];
        timer.handle = Some(handle);
        if let Wait::Paused { left } = timer.wait {
            timer.wait = Wait::Until(now + left);
        }
    }

    fn run_work(&self, surface: usize) {
        let before = self.tasks.borrow().len();
        let surface = SURFACES[surface];
        let expected = {
            let tasks = self.tasks.borrow();
            let any_polls = tasks.iter().any(|task| self.awaits_a_poll(task, surface));
            let any_work = !self.kept.borrow()[index_of(surface)].is_empty();
            self.is_held(surface) && (any_work || any_polls)
        };
        self.in_turn(Turn::Held { surface, before }, || {
            let any = run_held_tasks(surface);
            self.expect(any == expected, || {
                format!("there was something to run: {any}")
            });
        });
        if !self.is_held(surface) {
            return;
        }
        let left = {
            let tasks = self.tasks.borrow();
            let kept = &mut self.kept.borrow_mut()[index_of(surface)];
            kept.retain(|job| !(job.is_step && tasks[job.task].ending.is_some()));
            let work = kept
                .iter()
                .map(|job| job.task)
                .filter(|&task| task < before);
            let polls = (0..before).filter(|&task| self.awaits_a_poll(&tasks[task], surface));
            work.chain(polls).next()
        };
        assert_eq!(left, None, "what {surface:?} kept and did not run");
    }

    /// Runs the model's side of `job`, as the code under test runs its own.
    fn runs_kept(&self, job: Job) {
        let turn = self.turn.borrow().last().copied();
        let Some(Turn::Held { surface, before }) = turn else {
            return self.expect(false, || format!("{job:?} ran out of turn"));
        };
        let (next, others) = {
            let tasks = self.tasks.borrow();
            let kept = &mut self.kept.borrow_mut()[index_of(surface)];
            let next = kept.iter().position(|job| match job.is_step {
                true => tasks[job.task].ending.is_none(),
                false => job.task < before,
            });
            (next.map(|at| kept.remove(at)), !kept.is_empty())
        };
        self.expect(next == Some(job), || {
            format!("{job:?} ran, and {next:?} was next")
        });
        if job.is_step {
            return;
        }
        let task = &mut self.tasks.borrow_mut()[job.task];
        let (sent, work) = match task.shape {
            Shape::Task { panics } => (u32::from(!panics), Work::Done { panicked: panics }),
            Shape::Stream { items, then } => (
                u32::from(items),
                match then {
                    Leaves::Open => Work::EndHeld,
                    Leaves::Closed => Work::Done { panicked: false },
                    Leaves::Panicking => Work::Done { panicked: true },
                },
            ),
            Shape::Future { .. } => unreachable!("a future is polled"),
        };
        if work == (Work::Done { panicked: true }) && others {
            self.reach(Reached::WorkThatPanickedBesideOther);
        }
        task.work = work;
        task.sent = sent;
        if task.ending.is_none() {
            let lost = u32::from(self.mistake == Mistake::TheFirstValueIsLost);
            task.waiting.extend(lost..sent);
        }
    }

    /// Has a worker do a step of the future `task`, in a surface that keeps it.
    fn has_worked(&self, task: usize, panics: bool) -> impl Future<Output = Came> + use<> {
        let surface = current_surface().unwrap_or(SURFACES[0]);
        self.hold(surface);
        let job = Job {
            task,
            is_step: true,
        };
        self.kept.borrow_mut()[index_of(surface)].push(job);
        let work = move |_: &Canceled| {
            let world = judged();
            world.runs_kept(job);
            if panics {
                world.comes(task, Came::Panicked);
                panic_any(WorkFailed(task));
            }
            world.comes(task, Came::Worked);
            Came::Worked
        };
        enter_surface(Some(surface), || run_on_worker(work))
    }

    /// Takes the panic that came out of a poll of `task` for its own, or for the one of the work it waited for.
    fn raises(&self, task: usize, payload: PanicPayload) -> ! {
        let WorkFailed(failed) = match payload.downcast() {
            Ok(failed) => *failed,
            Err(payload) => std::panic::resume_unwind(payload),
        };
        let came = self.progress(task, |progress| progress.came);
        self.expect(failed == task && came == Some(Came::Panicked), || {
            format!("{task} raised the panic of {failed}, and {came:?} was to come")
        });
        self.reach(Reached::AFutureThatRaisedThePanicOfItsWork);
        self.breaks(task, TaskEnding::WorkPanicked);
        let owner = self.tasks.borrow()[task].owner;
        self.raise(owner)
    }

    /// Holds what a wait of `task` answered to what was to come of it.
    fn has_waited(&self, task: usize, answered: Came) {
        if self.tasks.borrow()[task].ending.is_some() {
            return;
        }
        let came = self.progress(task, |progress| progress.came.take());
        self.expect(came == Some(answered), || {
            format!("a wait of {task} answered {answered:?}, not {came:?}")
        });
        self.progress(task, |progress| {
            progress.value = progress.value * 10 + came.map_or(0, |came| came as u32);
        });
    }

    /// Holds how far a poll of `task` came to how far it could.
    fn has_polled(&self, task: usize, polled: Poll<u32>) -> Poll<u32> {
        let has_ended = self.tasks.borrow()[task].ending.is_some();
        if has_ended {
            return polled;
        }
        if polled.is_pending() {
            let is_told = self.progress(task, |progress| progress.is_woken);
            let came = self.progress(task, |progress| progress.came);
            self.expect(came.is_none() || is_told, || {
                format!("{task} waits on, and {came:?} came")
            });
        }
        if polled.is_ready() {
            let value = self.progress(task, |progress| progress.value);
            self.tasks.borrow_mut()[task].waiting.push_back(value);
        }
        polled
    }

    fn fire(&self) {
        let count = self.timers.borrow().len();
        let mut due: Vec<usize> = (0..count)
            .filter(|&timer| self.due(timer).is_some_and(|due| due <= self.now.get()))
            .collect();
        due.sort_by_key(|&timer| self.due(timer));
        let waits: Vec<usize> = self
            .waits()
            .into_iter()
            .filter(|(_, due)| *due <= self.now.get())
            .map(|(task, _)| task)
            .collect();
        *self.firing.borrow_mut() = Some(Firing {
            due: due.clone(),
            waits: waits.clone(),
            last: None,
            paused: Vec::new(),
        });
        self.judging_panics(fire_timers);
        for task in waits {
            self.rings_already(task);
        }
        let firing = self.firing.borrow_mut().take().expect("what just ran");
        for timer in due {
            let waits = matches!(self.timers.borrow()[timer].wait, Wait::Until(_));
            assert!(
                !waits || firing.paused.contains(&timer),
                "a timer due did not fire"
            );
        }
    }

    fn fired(self: &Rc<Self>, timer: usize, behavior: &Behavior) {
        let (owner, surface) = {
            let timer = &self.timers.borrow()[timer];
            (timer.owner, timer.surface)
        };
        {
            let mut firing = self.firing.borrow_mut();
            let in_turn = firing.as_mut().is_some_and(|firing| {
                let turn = firing.due.iter().position(|&due| due == timer);
                let in_turn = turn > firing.last;
                firing.last = turn;
                in_turn
            });
            self.expect(in_turn && self.due(timer).is_some(), || {
                format!("the timer {timer} fired out of turn")
            });
        }
        self.timers.borrow_mut()[timer].wait = Wait::Over;
        self.expect(self.is_open(surface), || {
            format!("the timer {timer} fired for a closed surface")
        });
        if !self.stands(owner) {
            self.reach(Reached::ATimerFiredAfterItsOwner);
            self.expect(self.mistake != Mistake::ATimerEndsWithItsOwner, || {
                format!("the timer {timer} fired after its owner")
            });
        }
        self.is_home(owner, surface);
        self.under.borrow_mut().push(owner);
        for &act in &behavior.acts {
            self.act(act);
        }
        self.under.borrow_mut().pop();
        if behavior.panics {
            self.raise(owner);
        }
    }

    fn is_home(&self, owner: Option<usize>, surface: SurfaceHandle) {
        let expected = self.is_open(surface).then_some(surface);
        self.expect(current_surface() == expected, || {
            format!("it ran in {:?}, not {expected:?}", current_surface())
        });
        if let Some(owner) = owner.filter(|&owner| self.is_alive(owner)) {
            let id = self.owners.borrow()[owner].id;
            self.expect(current_owner() == Some(id), || {
                format!("it ran outside its owner {owner}")
            });
        }
    }

    fn ending(&self, index: usize) -> TaskEnding {
        let task = &self.tasks.borrow()[index];
        if let Some(ending) = task.ending {
            return ending;
        }
        // Only the innermost counts: what a callback led to is that callback's doing.
        match self.inside.borrow().last() {
            Some(Inside::AReset) => return TaskEnding::OwnerGone,
            Some(Inside::ATeardown) => match task.owner {
                Some(owner) => self.turn_comes(owner),
                None => self.expect(false, || format!("a teardown ended {index}, detached")),
            },
            Some(Inside::Callbacks) | None => {}
        }
        if !self.stands(task.owner) {
            return TaskEnding::OwnerGone;
        }
        self.expect(task.waiting.is_empty(), || {
            format!("{index} ended with {:?} waiting", task.waiting)
        });
        match task.work {
            Work::Done { panicked: true } => TaskEnding::WorkPanicked,
            _ => {
                self.expect(false, || format!("{index} ended, and nothing ended it"));
                TaskEnding::OwnerGone
            }
        }
    }

    fn told(&self, event: &TaskEvent) {
        let task_of = |id: TaskId| {
            let tasks = self.tasks.borrow();
            tasks.iter().position(|task| task.handle.id() == id)
        };
        match event {
            TaskEvent::Started(_) => {}
            TaskEvent::Described(info) => {
                self.expect(false, || format!("nothing says otherwise what {info:?} is"));
            }
            TaskEvent::Ended(info, how) => {
                let Some(task) = task_of(info.id) else {
                    return self.expect(false, || format!("{info:?} ended and never started"));
                };
                let expected = self.ending(task);
                self.expect(*how == expected, || {
                    format!("the task {task} ended {how:?}, not {expected:?}")
                });
                let task = &mut self.tasks.borrow_mut()[task];
                task.ending = Some(*how);
                task.told_ended += 1;
            }
            TaskEvent::WorkerDone(id) => match task_of(*id) {
                Some(task) => {
                    let task = &mut self.tasks.borrow_mut()[task];
                    let done = matches!(task.work, Work::Done { .. });
                    self.expect(done, || format!("{id:?} was said to be done"));
                    task.told_done += 1;
                }
                None => self.expect(false, || format!("{id:?} never started")),
            },
        }
    }

    fn drain(&self) {
        let waiting = || {
            let tasks = self.tasks.borrow();
            let left = tasks.iter().map(|task| {
                let undone = matches!(task.work, Work::Done { .. }) && task.told_done == 0;
                let asked_in = task.progress.as_ref().map(|progress| progress.asked_in);
                let may_go_on = asked_in.is_some_and(|surface| {
                    self.is_polled_by_drains(surface) && self.awaits_a_poll(task, surface)
                });
                let values = match task.ending {
                    Some(_) => 0,
                    None => task.waiting.len(),
                };
                values + usize::from(undone) + usize::from(may_go_on)
            });
            left.sum::<usize>()
        };
        loop {
            let handed_over = self.handed_over();
            self.take_a_turn();
            self.is_with_the_model();
            if waiting() == 0 {
                return;
            }
            assert!(
                self.handed_over() > handed_over,
                "what was sent never arrived"
            );
        }
    }

    fn handed_over(&self) -> u64 {
        let tasks = self.tasks.borrow();
        let handed = tasks.iter().map(|task| {
            let polls = task.progress.as_ref().map_or(0, |progress| progress.polls);
            task.delivered + task.told_done as u64 + polls
        });
        handed.sum()
    }

    fn is_with_the_model(&self) {
        if let Some(against) = self.against.borrow_mut().take() {
            panic!("{against}");
        }
    }

    fn agrees(&self) {
        self.is_with_the_model();
        let tasks = self.tasks.borrow();
        let running: Vec<_> = running_tasks()
            .into_iter()
            .map(|it| (it.id, it.kind, it.owner, it.surface, it.delivered))
            .collect();
        let expected: Vec<_> = tasks
            .iter()
            .filter(|task| task.ending.is_none())
            .map(|task| {
                let owner = task.owner.map(|owner| self.owners.borrow()[owner].id);
                let id = task.handle.id();
                (id, task.kind, owner, Some(task.surface), task.delivered)
            })
            .collect();
        assert_eq!(running, expected, "what runs");
        for (index, task) in tasks.iter().enumerate() {
            let ended = usize::from(task.ending.is_some());
            assert_eq!(task.told_ended, ended, "how often {index} was told to end");
            assert_eq!(task.let_go, ended, "whether what {index} held was dropped");
            if let Some(HeldEnd::Emitter(emitter)) = &*task.end.lock().unwrap() {
                let told = emitter.is_canceled();
                assert_eq!(
                    told,
                    ended == 1,
                    "whether the work of {index} is told to stop"
                );
            }
            assert!(task.told_done <= 1, "the work of {index} was done twice");
            assert!(
                task.progress.is_none() || ended == 1 || task.waiting.is_empty(),
                "{index} has a value nobody was handed"
            );
            if self.mistake != Mistake::ATaskOutlivesItsOwner {
                let gone = task.owner.is_some_and(|owner| !self.is_alive(owner));
                let left = task.ending.is_none() && gone;
                assert!(!left, "{index} runs on after its owner");
            } else if task.ending == Some(TaskEnding::OwnerGone) {
                panic!("{index} ended with its owner");
            }
        }
        for (index, timer) in self.timers.borrow().iter().enumerate() {
            let over = timer.wait == Wait::Over;
            assert_eq!(
                timer.let_go,
                usize::from(over),
                "what the timer {index} held"
            );
            if let Some(handle) = &timer.handle {
                assert_eq!(handle.is_pending(), !over);
                let paused = matches!(timer.wait, Wait::Paused { .. });
                assert_eq!(handle.is_paused(), paused);
            }
        }
        let count = self.timers.borrow().len();
        let timers = (0..count).filter_map(|timer| self.due(timer));
        let waits = self.waits().into_iter().map(|(_, due)| due);
        let earliest = timers.chain(waits).min();
        let earliest = earliest.map(|due| match due < 0 {
            true => self.began - millis(-due),
            false => self.began + millis(due),
        });
        assert_eq!(next_timer_due(), earliest, "when the next timer is due");
    }
}

fn millis(count: i64) -> Duration {
    Duration::from_millis(count.unsigned_abs())
}

#[derive(Clone)]
struct Callback {
    task: usize,
    behavior: Rc<Behavior>,
    has_run: Rc<Cell<bool>>,
    captured: Rc<Captured>,
}

impl Callback {
    fn value(&self, value: u32) {
        let (world, index) = (&self.captured.world, self.task);
        let (owner, surface, kind, ending, next) = {
            let task = &mut world.tasks.borrow_mut()[index];
            task.delivered += 1;
            let next = task.waiting.pop_front();
            (task.owner, task.surface, task.kind, task.ending, next)
        };
        world.expect(ending.is_none() && next == Some(value), || {
            format!("{index} was handed {value} for {next:?}, ended {ending:?}")
        });
        world.expect(world.stands(owner), || {
            format!("{index} outlived its owner")
        });
        if owner.is_some_and(|owner| !world.is_alive(owner)) {
            world.reach(Reached::AValueDeliveredWhileItsOwnerAwaitsItsTurn);
        }
        if owner.is_none() && !world.is_open(surface) {
            world.reach(Reached::DetachedWorkDeliveredAfterItsSurface);
        }
        world.is_home(owner, surface);
        if kind != TaskKind::Stream {
            world.tasks.borrow_mut()[index].ending = Some(TaskEnding::Delivered);
        }
        self.behave(owner);
    }

    /// What the future does: one wait after the other, with what is `between` them done in the poll that ends the first.
    async fn goes(
        self,
        awaits: [Await; 2],
        between: Between,
        end: Arc<Mutex<Option<HeldEnd>>>,
    ) -> u32 {
        let [first, second] = awaits;
        let first = self.waits_for(first, &end).await;
        self.captured.world.has_waited(self.task, first);
        self.does(between);
        let second = self.waits_for(second, &end).await;
        self.captured.world.has_waited(self.task, second);
        first as u32 * 10 + second as u32
    }

    async fn waits_for(&self, what: Await, end: &Mutex<Option<HeldEnd>>) -> Came {
        let (world, index) = (&self.captured.world, self.task);
        let came = match what {
            Await::Nothing => Some(Came::AtOnce),
            Await::Answer(Reply::AtOnce) => Some(Came::Answered),
            Await::Answer(Reply::Never) => Some(Came::Unanswered),
            _ => None,
        };
        world.progress(index, |progress| progress.came = came);
        match what {
            Await::Nothing => Came::AtOnce,
            Await::ATurn => {
                let mut asked = false;
                std::future::poll_fn(|context| {
                    if std::mem::replace(&mut asked, true) {
                        return Poll::Ready(Came::AtOnce);
                    }
                    world.comes(index, Came::AtOnce);
                    context.waker().wake_by_ref();
                    Poll::Pending
                })
                .await
            }
            Await::Worker { panics } => world.has_worked(index, panics).await,
            Await::Answer(reply) => {
                let (sender, answered) = answer();
                match reply {
                    Reply::AtOnce => sender.send(()),
                    Reply::Never => drop(sender),
                    Reply::Later => {
                        world.tasks.borrow_mut()[index].work = Work::EndHeld;
                        *end.lock().unwrap() = Some(HeldEnd::Answer(sender));
                    }
                }
                match answered.await {
                    Ok(()) => Came::Answered,
                    Err(Unanswered) => Came::Unanswered,
                }
            }
            Await::Time(delay) => {
                let surface = current_surface();
                let now = surface.map_or(world.now.get(), |surface| world.now_on(surface));
                let at = now + i64::from(delay);
                world.progress(index, |progress| {
                    progress.until = Some(Until { at, surface })
                });
                wait(millis(delay.into())).await;
                Came::InTime
            }
        }
    }

    fn does(&self, between: Between) {
        let (world, index) = (&self.captured.world, self.task);
        let owner = world.tasks.borrow()[index].owner;
        world.under.borrow_mut().push(owner);
        match between {
            Between::Nothing | Between::Panics => {}
            Between::DisposesItsOwner => world.act(Act::DisposeOwn),
            Between::CancelsItself => world.cancel(index, true),
            Between::Drains => world.act(Act::Drain),
        }
        world.under.borrow_mut().pop();
        if world.tasks.borrow()[index].ending.is_some() {
            world.reach(Reached::AFutureEndedInItsOwnPoll);
        }
        if matches!(between, Between::Panics) {
            world.reach(Reached::AFutureWhosePollPanicked);
            world.breaks(index, TaskEnding::WorkPanicked);
            world.raise(owner);
        }
    }

    fn end(&self) {
        let (world, index) = (&self.captured.world, self.task);
        let (owner, surface) = {
            let task = &mut world.tasks.borrow_mut()[index];
            let as_said = task.ending.is_none() && task.waiting.is_empty();
            let ending = match task.work {
                Work::Done { panicked: true } => TaskEnding::WorkPanicked,
                _ => TaskEnding::Delivered,
            };
            let done = matches!(task.work, Work::Done { .. });
            world.expect(as_said && done, || {
                format!("the stream {index} ended early")
            });
            task.ending = Some(ending);
            (task.owner, task.surface)
        };
        world.is_home(owner, surface);
        self.behave(owner);
    }

    fn behave(&self, owner: Option<usize>) {
        if self.has_run.replace(true) {
            return;
        }
        let world = &self.captured.world;
        let was_waiting = !world.tasks.borrow()[self.task].waiting.is_empty();
        world.under.borrow_mut().push(owner);
        world.delivering.borrow_mut().push(self.task);
        for &act in &self.behavior.acts {
            if matches!(act, Act::Drain) && was_waiting {
                world.reach(Reached::AStreamDrainedFromItsOwnItem);
            }
            world.act(act);
        }
        world.delivering.borrow_mut().pop();
        world.under.borrow_mut().pop();
        if self.behavior.panics {
            world.breaks(self.task, TaskEnding::CallbackPanicked);
            world.raise(owner);
        }
    }
}

/// Holds each poll of a future to the model.
struct Judged {
    future: Pin<Box<dyn Future<Output = u32>>>,
    callback: Callback,
}

impl Future for Judged {
    type Output = u32;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<u32> {
        let (world, index) = (Rc::clone(&self.callback.captured.world), self.callback.task);
        world.is_polled(index);
        let future = &mut self.future;
        let polled = catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(context)));
        let polled = polled.unwrap_or_else(|payload| world.raises(index, payload));
        world.has_polled(index, polled)
    }
}

fn spawn(shape: Shape, callback: Callback, end: Arc<Mutex<Option<HeldEnd>>>) -> Task {
    let task = callback.task;
    let job = Job {
        task,
        is_step: false,
    };
    let runs = move || judged().runs_kept(job);
    match shape {
        Shape::Task { panics } => spawn_task(
            move || {
                runs();
                if panics {
                    judged().raise(None);
                }
                0
            },
            move |value| callback.value(value),
        ),
        Shape::Future { awaits, between } => {
            let goes = callback.clone().goes(awaits, between, end);
            let future = Judged {
                future: Box::pin(goes),
                callback: callback.clone(),
            };
            spawn_future(future, move |value| callback.value(value))
        }
        Shape::Stream { items, then } => {
            let ends = callback.clone();
            spawn_stream(
                move |emitter: Emitter<u32>| {
                    runs();
                    for item in 0..u32::from(items) {
                        emitter.emit(item);
                    }
                    match then {
                        Leaves::Closed => {}
                        Leaves::Open => *end.lock().unwrap() = Some(HeldEnd::Emitter(emitter)),
                        Leaves::Panicking => judged().raise(None),
                    }
                },
                move |value| callback.value(value),
                move || ends.end(),
            )
        }
    }
}

struct Over(Rc<World>);

impl Drop for Over {
    fn drop(&mut self) {
        self.0.is_over.set(true);
    }
}

fn agrees_with(operations: Vec<Operation>, mistake: Mistake, reached: &Reaches) {
    let world = World::new(mistake, Rc::clone(reached));
    let _over = Over(Rc::clone(&world));
    let told = Rc::clone(&world);
    let observing = observe_tasks(move |event| told.told(event));
    for operation in operations {
        match operation {
            Operation::Open { parent, catches } => {
                let parent = world.pick_owner(parent, 0).expect("the first owner stays");
                world.open_child(parent, catches);
            }
            Operation::OpenRoot { surface, catches } => {
                let surface = world
                    .pick_surface(surface, 0)
                    .expect("the first stays open");
                world.open_root(index_of(surface), catches);
            }
            Operation::Start {
                shape,
                whose,
                from,
                behavior,
            } => world.start(shape, whose, from, behavior),
            Operation::Wait {
                delay,
                whose,
                from,
                behavior,
            } => world.wait(delay, whose, from, behavior),
            Operation::Cleanup { owner, act } => {
                let owner = world.pick_owner(owner, 0).expect("the first owner stays");
                let id = world.owners.borrow()[owner].id;
                let acts = Rc::clone(&world);
                let cleanup = move || {
                    acts.turn_comes(owner);
                    acts.act(act);
                };
                with_owner(Some(id), || on_cleanup(cleanup));
            }
            Operation::Act(Act::Drain) => world.drain(),
            Operation::Act(act) => world.act(act),
            Operation::RunWork(surface) => world.run_work(surface % SURFACES.len()),
            Operation::Advance(by) => {
                world.now.set(world.now.get() + i64::from(by));
                advance_clock(millis(by.into()));
            }
            Operation::AdvanceSurface(surface, by) => {
                let surface = surface % SURFACES.len();
                world.leads.borrow_mut()[surface] += i64::from(by);
                advance_surface_clock(SURFACES[surface], millis(by.into()));
            }
            Operation::Fire => world.fire(),
            Operation::HoldOrRelease(surface) => {
                world.hold_or_release(SURFACES[surface % SURFACES.len()]);
            }
            Operation::ForgetTimers(surface) => {
                let surface = SURFACES[surface % SURFACES.len()];
                if !world.is_open(surface) {
                    world.forget_timers(surface);
                }
            }
        }
        world.agrees();
    }
    while let Some(timer) = world.pick_timer(0) {
        world.drop_timer(timer);
    }
    for surface in 0..SURFACES.len() {
        world.run_work(surface);
    }
    world.drain();
    world.agrees();
    let inside = Entered::new(&world, Inside::AReset);
    reset_runtime();
    drop(inside);
    world.agrees();
    drop(observing);
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes Miri minutes, and what it runs the other tests run there too"
)]
fn whatever_starts_ends_and_goes_work_is_delivered_once_while_its_owner_lives_and_ends_once() {
    let reached = Reaches::default();
    law(1024, operations(), |operations| {
        agrees_with(operations, Mistake::None, &reached)
    });
    let reached = reached.borrow();
    let missed: Vec<Reached> = EVERY_STATE
        .into_iter()
        .filter(|state| !reached.contains(state))
        .collect();
    // Miri judges only a few of the inputs, too few to get everywhere.
    assert!(
        cfg!(miri) || missed.is_empty(),
        "the inputs never got to {missed:?}"
    );
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes Miri minutes, and what it runs the other tests run there too"
)]
#[should_panic(expected = "does not hold for this input")]
fn a_model_whose_tasks_outlive_their_owner_is_refuted() {
    law(256, operations(), |operations| {
        agrees_with(
            operations,
            Mistake::ATaskOutlivesItsOwner,
            &Reaches::default(),
        )
    });
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes Miri minutes, and what it runs the other tests run there too"
)]
#[should_panic(expected = "does not hold for this input")]
fn a_model_whose_timers_end_with_their_owner_is_refuted() {
    law(256, operations(), |operations| {
        agrees_with(
            operations,
            Mistake::ATimerEndsWithItsOwner,
            &Reaches::default(),
        )
    });
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes Miri minutes, and what it runs the other tests run there too"
)]
#[should_panic(expected = "does not hold for this input")]
fn a_model_that_loses_the_first_value_of_a_task_is_refuted() {
    law(256, operations(), |operations| {
        agrees_with(
            operations,
            Mistake::TheFirstValueIsLost,
            &Reaches::default(),
        )
    });
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes Miri minutes, and what it runs the other tests run there too"
)]
#[should_panic(expected = "does not hold for this input")]
fn a_model_whose_futures_are_never_told_to_go_on_is_refuted() {
    law(256, operations(), |operations| {
        agrees_with(
            operations,
            Mistake::AFutureIsNeverToldToGoOn,
            &Reaches::default(),
        )
    });
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes Miri minutes, and what it runs the other tests run there too"
)]
#[should_panic(expected = "does not hold for this input")]
fn a_model_whose_held_futures_go_on_in_any_turn_is_refuted() {
    law(256, operations(), |operations| {
        agrees_with(
            operations,
            Mistake::AHeldFutureGoesOnInAnyTurn,
            &Reaches::default(),
        )
    });
}

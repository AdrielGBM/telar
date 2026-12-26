use std::cell::{Cell, RefCell};
use std::rc::Rc;

use test_generated::{Strategy, any, collection, law, prop_oneof};

use super::*;
use crate::{Memo, RwSignal, Transaction, TransactionError, effect, memo, signal, untrack};

type Pick = usize;

const VALUES: u8 = 5;

#[derive(Clone, Copy, Debug)]
struct Formula {
    gate: Pick,
    odd: Pick,
    even: Pick,
}

impl Formula {
    fn work_out(self, mut read: impl FnMut(Pick) -> u8) -> u8 {
        let gate = read(self.gate);
        let other = read(if is_open(gate) { self.odd } else { self.even });
        (gate * 2 + other) % VALUES
    }
}

fn is_open(gate: u8) -> bool {
    gate % 2 == 1
}

/// A write from inside a read of `memo`, which then looks at `above` before that read returns.
#[derive(Clone, Copy, Debug)]
struct Lent {
    memo: Pick,
    above: Pick,
}

#[derive(Clone, Copy, Debug)]
enum Make {
    Signal(u8),
    Memo(Formula),
    /// A memo that takes one off `held` each time it is worked out with more than `bound` in it, and as it is made looks at `aside` after that.
    Bounder {
        held: Pick,
        bound: u8,
        aside: Pick,
        formula: Formula,
    },
    Reader(Formula),
    Writer {
        target: Pick,
        formula: Formula,
        lent: Option<Lent>,
    },
    CleanupThatWrites {
        target: Pick,
        value: u8,
    },
}

#[derive(Clone, Debug)]
enum Operation {
    Open {
        parent: Pick,
    },
    Dispose(Pick),
    Make {
        owner: Pick,
        make: Make,
    },
    Disposer {
        owner: Pick,
        gate: Pick,
        victim: Pick,
    },
    Branch {
        owner: Pick,
        gate: Pick,
        inside: Vec<Make>,
    },
    CleanupThatDisposes {
        owner: Pick,
        victim: Pick,
    },
    Write {
        target: Pick,
        value: u8,
    },
    WriteIfChanged {
        target: Pick,
        value: u8,
    },
    OpenBatch,
    CloseBatch,
    NewTransaction {
        owner: Pick,
        target: Pick,
    },
    Begin(Pick),
    Preview {
        transaction: Pick,
        value: u8,
    },
    Commit(Pick),
    Revert(Pick),
}

fn formulas() -> impl Strategy<Value = Formula> {
    (any::<Pick>(), any::<Pick>(), any::<Pick>()).prop_map(|(gate, odd, even)| Formula {
        gate,
        odd,
        even,
    })
}

fn lends() -> impl Strategy<Value = Option<Lent>> {
    (any::<bool>(), any::<Pick>(), any::<Pick>())
        .prop_map(|(lends, memo, above)| lends.then_some(Lent { memo, above }))
}

fn makes() -> impl Strategy<Value = Make> {
    prop_oneof![
        3 => (0..VALUES).prop_map(Make::Signal),
        4 => formulas().prop_map(Make::Memo),
        2 => (any::<Pick>(), 0..VALUES, any::<Pick>(), formulas())
            .prop_map(|(held, bound, aside, formula)| Make::Bounder { held, bound, aside, formula }),
        3 => formulas().prop_map(Make::Reader),
        2 => (any::<Pick>(), formulas(), lends())
            .prop_map(|(target, formula, lent)| Make::Writer { target, formula, lent }),
        1 => (any::<Pick>(), 0..VALUES)
            .prop_map(|(target, value)| Make::CleanupThatWrites { target, value }),
    ]
}

fn operations() -> impl Strategy<Value = Vec<Operation>> {
    let made = prop_oneof![
        3 => any::<Pick>().prop_map(|parent| Operation::Open { parent }),
        12 => (any::<Pick>(), makes()).prop_map(|(owner, make)| Operation::Make { owner, make }),
        2 => (any::<Pick>(), any::<Pick>(), any::<Pick>())
            .prop_map(|(owner, gate, victim)| Operation::Disposer { owner, gate, victim }),
        3 => (any::<Pick>(), any::<Pick>(), collection::vec(makes(), 1..4))
            .prop_map(|(owner, gate, inside)| Operation::Branch { owner, gate, inside }),
        3 => (any::<Pick>(), any::<Pick>())
            .prop_map(|(owner, victim)| Operation::CleanupThatDisposes { owner, victim }),
        2 => any::<Pick>().prop_map(Operation::Dispose),
    ];
    let written = prop_oneof![
        8 => (any::<Pick>(), 0..VALUES)
            .prop_map(|(target, value)| Operation::Write { target, value }),
        2 => (any::<Pick>(), 0..VALUES)
            .prop_map(|(target, value)| Operation::WriteIfChanged { target, value }),
        2 => any::<bool>()
            .prop_map(|open| if open { Operation::OpenBatch } else { Operation::CloseBatch }),
    ];
    let edited = prop_oneof![
        2 => (any::<Pick>(), any::<Pick>())
            .prop_map(|(owner, target)| Operation::NewTransaction { owner, target }),
        3 => any::<Pick>().prop_map(Operation::Begin),
        4 => (any::<Pick>(), 0..VALUES)
            .prop_map(|(transaction, value)| Operation::Preview { transaction, value }),
        1 => any::<Pick>().prop_map(Operation::Commit),
        1 => any::<Pick>().prop_map(Operation::Revert),
    ];
    collection::vec(prop_oneof![5 => made, 4 => written, 2 => edited], 0..200)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reached {
    AnOwnerDisposedWithAReaderDue,
    AnOwnerDisposedByItsOwnEffect,
    AnOwnerDisposedInATeardown,
    AReadOfAFreedSource,
    AMemoWorkedOutToTheSame,
    AMemoWorkedOutAsItIsRead,
    AMemoReadUntilItWritesNoMore,
    AMemoWorkedOutAgainInItsOwnFirstRun,
    AMemoLentWhileItsSourceMoves,
    AnEffectRunAgainByAnother,
    ATransactionRevertedByItsOwner,
}

const EVERY_STATE: [Reached; 11] = [
    Reached::AnOwnerDisposedWithAReaderDue,
    Reached::AnOwnerDisposedByItsOwnEffect,
    Reached::AnOwnerDisposedInATeardown,
    Reached::AReadOfAFreedSource,
    Reached::AMemoWorkedOutToTheSame,
    Reached::AMemoWorkedOutAsItIsRead,
    Reached::AMemoReadUntilItWritesNoMore,
    Reached::AMemoWorkedOutAgainInItsOwnFirstRun,
    Reached::AMemoLentWhileItsSourceMoves,
    Reached::AnEffectRunAgainByAnother,
    Reached::ATransactionRevertedByItsOwner,
];

#[derive(Clone, Copy, PartialEq)]
enum Mistake {
    None,
    DisposalStopsAtTheOwner,
    AWriteOfTheSameValueIsNone,
}

struct Owner {
    id: OwnerId,
    parent: Option<usize>,
    alive: bool,
}

#[derive(Clone, Copy)]
enum Node {
    Signal {
        handle: RwSignal<u8>,
        value: u8,
    },
    Memo {
        handle: Memo<u8>,
        formula: Formula,
        reader: usize,
    },
}

struct Source {
    owner: usize,
    node: Node,
    moves: u32,
}

#[derive(Clone, Copy)]
struct Seen {
    source: usize,
    value: Option<u8>,
    moves: u32,
}

struct Reader {
    owner: usize,
    is_memo: bool,
    seen: Vec<Seen>,
    ran_in: Option<usize>,
}

#[derive(Clone, Copy)]
struct Gesture {
    before: u8,
    shown: u8,
    touched: bool,
    /// While its own write runs, when what else changes the signal is its doing too.
    previewing: bool,
}

struct Edit {
    owner: usize,
    target: usize,
    handle: Transaction<u8>,
    open: Option<Gesture>,
    reverting: Option<u8>,
}

struct Cleanup {
    owner: usize,
    runs: usize,
}

struct World {
    owners: RefCell<Vec<Owner>>,
    sources: RefCell<Vec<Source>>,
    readers: RefCell<Vec<Reader>>,
    edits: RefCell<Vec<Edit>>,
    cleanups: RefCell<Vec<Cleanup>>,
    running: RefCell<Vec<usize>>,
    /// The owners whose scopes are open for something to be made in them.
    open: RefCell<Vec<usize>>,
    written_by_memos: Cell<usize>,
    batches: Cell<usize>,
    /// The reads under way that lend a memo, which keeps the value it lends until they return.
    lends: Cell<usize>,
    step: Cell<usize>,
    mistake: Mistake,
    reached: Reaches,
}

type Reaches = Rc<RefCell<Vec<Reached>>>;

fn pick(from: impl Iterator<Item = usize>, at: Pick) -> Option<usize> {
    let from: Vec<usize> = from.collect();
    let count = from.len();
    (count > 0).then(|| from[at % count])
}

impl World {
    fn new(mistake: Mistake, reached: Reaches) -> Rc<Self> {
        // Rather than a reset, which keeps the arenas: what is queued together runs in the order of its keys, so a run would answer for the ones before it.
        crate::thread_exit::release_thread();
        let root = Owner {
            id: owner_in_force().expect("the root of the ambient world"),
            parent: None,
            alive: true,
        };
        Rc::new(Self {
            owners: RefCell::new(vec![root]),
            sources: RefCell::default(),
            readers: RefCell::default(),
            edits: RefCell::default(),
            cleanups: RefCell::default(),
            running: RefCell::default(),
            open: RefCell::default(),
            written_by_memos: Cell::new(0),
            batches: Cell::new(0),
            lends: Cell::new(0),
            step: Cell::new(0),
            mistake,
            reached,
        })
    }

    fn reach(&self, state: Reached) {
        let mut reached = self.reached.borrow_mut();
        if !reached.contains(&state) {
            reached.push(state);
        }
    }

    fn is_alive(&self, owner: usize) -> bool {
        self.owners.borrow()[owner].alive
    }

    fn holds(&self, source: usize) -> bool {
        self.is_alive(self.sources.borrow()[source].owner)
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

    /// Whether code still runs under an owner disposed since, whose signals and memos stand until it returns.
    fn stands_in(&self) -> bool {
        let readers = self.readers.borrow();
        let running = self.running.borrow();
        let open = self.open.borrow();
        let mut owners = running
            .iter()
            .map(|&reader| readers[reader].owner)
            .chain(open.iter().copied());
        owners.any(|owner| !self.is_alive(owner))
    }

    fn pick_owner(&self, at: Pick) -> usize {
        let count = self.owners.borrow().len();
        pick((0..count).filter(|&owner| self.is_alive(owner)), at).expect("the root")
    }

    fn pick_victim(&self, at: Pick) -> Option<usize> {
        let count = self.owners.borrow().len();
        pick((1..count).filter(|&owner| self.is_alive(owner)), at)
    }

    fn pick_source(&self, at: Pick, before: usize) -> Option<usize> {
        let count = self.sources.borrow().len().min(before);
        pick((0..count).filter(|&source| self.holds(source)), at)
    }

    fn pick_signal(&self, at: Pick, after: Option<usize>) -> Option<usize> {
        let from = after.map_or(0, |after| after + 1);
        let sources = self.sources.borrow();
        let signals = (from..sources.len()).filter(|&source| {
            self.holds(source) && matches!(sources[source].node, Node::Signal { .. })
        });
        pick(signals, at)
    }

    fn pick_memo(&self, at: Pick) -> Option<usize> {
        let sources = self.sources.borrow();
        let memos = (0..sources.len()).filter(|&source| {
            self.holds(source) && matches!(sources[source].node, Node::Memo { .. })
        });
        pick(memos, at)
    }

    fn pick_formula(&self, formula: Formula, before: usize) -> Option<Formula> {
        Some(Formula {
            gate: self.pick_source(formula.gate, before)?,
            odd: self.pick_source(formula.odd, before)?,
            even: self.pick_source(formula.even, before)?,
        })
    }

    fn add_owner(&self, id: OwnerId, parent: usize) -> usize {
        let mut owners = self.owners.borrow_mut();
        owners.push(Owner {
            id,
            parent: Some(parent),
            alive: true,
        });
        owners.len() - 1
    }

    fn add_reader(&self, owner: usize, is_memo: bool) -> usize {
        let mut readers = self.readers.borrow_mut();
        readers.push(Reader {
            owner,
            is_memo,
            seen: Vec::new(),
            ran_in: None,
        });
        readers.len() - 1
    }

    fn add_source(&self, owner: usize, node: Node) -> usize {
        let mut sources = self.sources.borrow_mut();
        sources.push(Source {
            owner,
            node,
            moves: 0,
        });
        sources.len() - 1
    }

    fn add_cleanup(self: &Rc<Self>, owner: usize, body: impl FnOnce(&Rc<World>) + 'static) {
        let mut cleanups = self.cleanups.borrow_mut();
        cleanups.push(Cleanup { owner, runs: 0 });
        let cleanup = cleanups.len() - 1;
        drop(cleanups);
        let world = Rc::clone(self);
        on_cleanup(move || {
            world.cleanups.borrow_mut()[cleanup].runs += 1;
            body(&world);
        });
    }

    fn settled(&self, source: usize, known: &mut Vec<Option<u8>>) -> u8 {
        known.resize(self.sources.borrow().len(), None);
        if let Some(value) = known[source] {
            return value;
        }
        let node = self.sources.borrow()[source].node;
        let value = match node {
            Node::Signal { value, .. } => value,
            Node::Memo {
                formula, reader, ..
            } => formula.work_out(|read| {
                if self.holds(read) {
                    return self.settled(read, known);
                }
                // One that is gone changes nothing any more, so it counts as what it was last read as.
                let readers = self.readers.borrow();
                let mut seen = readers[reader].seen.iter();
                let last = seen.find(|seen| seen.source == read);
                last.and_then(|seen| seen.value).unwrap_or_default()
            }),
        };
        known[source] = Some(value);
        value
    }

    fn is_due(&self, reader: usize) -> bool {
        let sources = self.sources.borrow();
        self.readers.borrow()[reader].seen.iter().any(|seen| {
            sources[seen.source].moves != seen.moves
                && (self.holds(seen.source) || self.stands_in())
        })
    }

    fn run(&self, reader: usize, body: impl FnOnce()) {
        let (owner, is_memo, ran_in) = {
            let reader = &self.readers.borrow()[reader];
            (reader.owner, reader.is_memo, reader.ran_in)
        };
        assert!(
            self.is_alive(owner) || (is_memo && self.stands_in()),
            "what an owner disposed since had made ran"
        );
        assert!(
            ran_in.is_none() || self.is_due(reader),
            "it ran again though nothing it read moved"
        );
        if !is_memo && ran_in == Some(self.step.get()) {
            self.reach(Reached::AnEffectRunAgainByAnother);
        }
        {
            let reader = &mut self.readers.borrow_mut()[reader];
            reader.ran_in = Some(self.step.get());
            reader.seen.clear();
        }
        self.running.borrow_mut().push(reader);
        body();
        self.running.borrow_mut().pop();
    }

    fn read(&self, reader: usize, source: usize) -> u8 {
        let value = self.look(source);
        self.readers.borrow_mut()[reader].seen.push(Seen {
            source,
            value,
            moves: self.sources.borrow()[source].moves,
        });
        value.unwrap_or_default()
    }

    fn look(&self, source: usize) -> Option<u8> {
        let moves = || self.sources.borrow()[source].moves;
        let before = moves();
        let written = self.written_by_memos.get();
        let node = self.sources.borrow()[source].node;
        let value = match node {
            Node::Signal { handle, .. } => handle.try_get(),
            Node::Memo { handle, .. } => handle.try_get(),
        };
        if moves() != before {
            self.reach(Reached::AMemoWorkedOutAsItIsRead);
        }
        if self.written_by_memos.get() > written + 1 {
            self.reach(Reached::AMemoReadUntilItWritesNoMore);
        }
        if !self.holds(source) {
            assert!(
                value.is_none() || self.stands_in(),
                "a source was read after its owner went"
            );
            self.reach(Reached::AReadOfAFreedSource);
        } else if self.batches.get() == 0 && self.lends.get() == 0 {
            // Inside a batch, or a read that lends one, a memo keeps what it was last worked out to, so only here is it known.
            assert_eq!(
                value,
                Some(self.settled(source, &mut Vec::new())),
                "source {source} was read before it settled"
            );
        }
        value
    }

    fn signal(&self, source: usize) -> (RwSignal<u8>, u8) {
        match self.sources.borrow()[source].node {
            Node::Signal { handle, value } => (handle, value),
            Node::Memo { .. } => unreachable!("only a signal is written or edited"),
        }
    }

    fn write(&self, target: usize, value: u8) {
        self.record_write(target, value);
        self.signal(target).0.set(value);
    }

    fn write_from_within(&self, memo: usize, above: usize, target: usize, value: u8) {
        let Node::Memo { handle, .. } = self.sources.borrow()[memo].node else {
            unreachable!("only a memo is lent");
        };
        untrack(|| {
            let moves = self.sources.borrow()[memo].moves;
            self.lends.set(self.lends.get() + 1);
            handle.with(|_| {
                self.write(target, value);
                self.look(above);
                self.lends.set(self.lends.get() - 1);
            });
            self.look(memo);
            if self.sources.borrow()[memo].moves != moves {
                self.reach(Reached::AMemoLentWhileItsSourceMoves);
            }
        });
    }

    fn record_write(&self, target: usize, written: u8) {
        if self.mistake == Mistake::AWriteOfTheSameValueIsNone && self.signal(target).1 == written {
            return;
        }
        let source = &mut self.sources.borrow_mut()[target];
        source.moves += 1;
        if let Node::Signal { value, .. } = &mut source.node {
            *value = written;
        }
    }

    fn dispose(&self, victim: usize) {
        let owners = self.owners.borrow().len();
        let going: Vec<usize> = (0..owners)
            .filter(|&owner| self.is_alive(owner) && self.is_within(owner, victim))
            .collect();
        for reader in 0..self.readers.borrow().len() {
            if going.contains(&self.readers.borrow()[reader].owner) && self.is_due(reader) {
                self.reach(Reached::AnOwnerDisposedWithAReaderDue);
            }
        }
        for owner in going {
            if owner == victim || self.mistake != Mistake::DisposalStopsAtTheOwner {
                self.owners.borrow_mut()[owner].alive = false;
            }
        }
        let id = self.owners.borrow()[victim].id;
        dispose_owner(id);
    }

    /// Makes one thing of `owner`, whose scope is open; what it writes is later than `after`, so nothing made while a branch runs wakes that branch.
    fn make(self: &Rc<Self>, owner: usize, make: Make, after: Option<usize>) {
        let _made = match make {
            Make::Signal(value) => {
                let handle = signal(value);
                self.add_source(owner, Node::Signal { handle, value });
                Some(())
            }
            Make::Memo(formula) => self.make_memo(owner, formula, None),
            Make::Bounder {
                held,
                bound,
                aside,
                formula,
            } => self.pick_signal(held, after).and_then(|held| {
                let aside = self.pick_source(aside, usize::MAX)?;
                self.make_memo(owner, formula, Some((held, bound, aside)))
            }),
            Make::Reader(formula) => self.make_reader(owner, formula),
            Make::Writer {
                target,
                formula,
                lent,
            } => self.make_writer(owner, target, formula, lent, after),
            Make::CleanupThatWrites { target, value } => {
                self.pick_signal(target, after).map(|target| {
                    self.add_cleanup(owner, move |world| world.write(target, value));
                })
            }
        };
    }

    fn make_memo(
        self: &Rc<Self>,
        owner: usize,
        formula: Formula,
        bounded: Option<(usize, u8, usize)>,
    ) -> Option<()> {
        let formula = self.pick_formula(formula, usize::MAX)?;
        let reader = self.add_reader(owner, true);
        let world = Rc::clone(self);
        let source = Rc::new(Cell::new(None));
        let itself = Rc::clone(&source);
        let last = Cell::new(None);
        let runs = Cell::new(0);
        let handle = memo(move || {
            let mut value = 0;
            let run = runs.get() + 1;
            runs.set(run);
            world.run(reader, || {
                value = formula.work_out(|source| world.read(reader, source));
                if let Some((held, bound, aside)) = bounded {
                    let now = world.read(reader, held);
                    if now > bound && world.holds(held) {
                        world.written_by_memos.set(world.written_by_memos.get() + 1);
                        world.write(held, now - 1);
                        if itself.get().is_none() {
                            untrack(|| world.look(aside));
                        }
                    }
                }
            });
            if runs.get() > run {
                world.reach(Reached::AMemoWorkedOutAgainInItsOwnFirstRun);
                return value;
            }
            if let (Some(source), Some(last)) = (itself.get(), last.replace(Some(value))) {
                if last == value {
                    world.reach(Reached::AMemoWorkedOutToTheSame);
                } else {
                    let source: usize = source;
                    world.sources.borrow_mut()[source].moves += 1;
                }
            }
            value
        });
        let node = Node::Memo {
            handle,
            formula,
            reader,
        };
        source.set(Some(self.add_source(owner, node)));
        Some(())
    }

    fn make_reader(self: &Rc<Self>, owner: usize, formula: Formula) -> Option<()> {
        let formula = self.pick_formula(formula, usize::MAX)?;
        let reader = self.add_reader(owner, false);
        let world = Rc::clone(self);
        effect(move || {
            world.run(reader, || {
                formula.work_out(|source| world.read(reader, source));
            })
        });
        Some(())
    }

    fn make_writer(
        self: &Rc<Self>,
        owner: usize,
        target: Pick,
        formula: Formula,
        lent: Option<Lent>,
        after: Option<usize>,
    ) -> Option<()> {
        let target = self.pick_signal(target, after)?;
        let formula = self.pick_formula(formula, target)?;
        let lent = lent.and_then(|lent| {
            Some((
                self.pick_memo(lent.memo)?,
                self.pick_source(lent.above, usize::MAX)?,
            ))
        });
        let reader = self.add_reader(owner, false);
        let world = Rc::clone(self);
        effect(move || {
            world.run(reader, || {
                let value = formula.work_out(|source| world.read(reader, source));
                if !world.holds(target) {
                    return;
                }
                match lent.filter(|&(memo, _)| world.holds(memo)) {
                    Some((memo, above)) => world.write_from_within(memo, above, target, value),
                    None => world.write(target, value),
                }
            })
        });
        Some(())
    }

    fn make_disposer(self: &Rc<Self>, owner: usize, gate: Pick, victim: Pick) -> Option<()> {
        let gate = self.pick_source(gate, usize::MAX)?;
        let victim = self.pick_victim(victim)?;
        let reader = self.add_reader(owner, false);
        let world = Rc::clone(self);
        effect(move || {
            world.run(reader, || {
                if is_open(world.read(reader, gate)) && world.is_alive(victim) {
                    if world.is_within(owner, victim) {
                        world.reach(Reached::AnOwnerDisposedByItsOwnEffect);
                    }
                    world.dispose(victim);
                }
            })
        });
        Some(())
    }

    fn make_branch(self: &Rc<Self>, owner: usize, gate: Pick, inside: Vec<Make>) -> Option<()> {
        let gate = self.pick_source(gate, usize::MAX)?;
        let reader = self.add_reader(owner, false);
        let world = Rc::clone(self);
        let built = Cell::new(None);
        effect(move || {
            world.run(reader, || {
                let open = is_open(world.read(reader, gate));
                if let Some(built) = built.take().filter(|&built| world.is_alive(built)) {
                    world.dispose(built);
                }
                if !open || !world.is_alive(owner) {
                    return;
                }
                let scope = owner_scope();
                let content = world.add_owner(scope.id(), owner);
                built.set(Some(content));
                world.open.borrow_mut().push(content);
                for &make in &inside {
                    if world.is_alive(content) {
                        world.make(content, make, Some(gate));
                    }
                }
                world.open.borrow_mut().pop();
            })
        });
        Some(())
    }

    fn make_edit(self: &Rc<Self>, owner: usize, target: Pick) -> Option<()> {
        let target = self.pick_signal(target, None)?;
        let index = self.edits.borrow().len();
        let world = Rc::clone(self);
        let handle = Transaction::new(self.signal(target).0)
            .on_revert(move |before| world.reverted(index, *before));
        self.edits.borrow_mut().push(Edit {
            owner,
            target,
            handle,
            open: None,
            reverting: None,
        });
        Some(())
    }

    fn reverted(&self, index: usize, before: u8) {
        if let Some(asked) = self.edits.borrow_mut()[index].reverting.take() {
            assert_eq!(before, asked, "it was put back to something else");
            return;
        }
        let gesture = self
            .catch_up(index)
            .expect("only an open gesture is reverted");
        assert_eq!(before, gesture.before, "it was put back to something else");
        self.reach(Reached::ATransactionRevertedByItsOwner);
        let target = self.edits.borrow()[index].target;
        self.edits.borrow_mut()[index].open = None;
        if gesture.touched {
            self.record_write(target, before);
        }
    }

    fn catch_up(&self, index: usize) -> Result<Gesture, TransactionError> {
        let target = self.edits.borrow()[index].target;
        let (handle, now) = self.signal(target);
        let edit = &mut self.edits.borrow_mut()[index];
        let gesture = edit.open.as_mut().ok_or(TransactionError::NotOpen)?;
        if !handle.is_alive() {
            edit.open = None;
            return Err(TransactionError::Disposed);
        }
        if gesture.previewing {
            gesture.shown = now;
        }
        if gesture.shown != now {
            *gesture = Gesture {
                before: now,
                shown: now,
                touched: false,
                previewing: false,
            };
        }
        Ok(*gesture)
    }

    fn pick_edit(&self, at: Pick) -> Option<(usize, Transaction<u8>, usize)> {
        let edits = self.edits.borrow();
        let index = pick(0..edits.len(), at)?;
        Some((index, edits[index].handle, edits[index].target))
    }

    fn gesture_of(&self, index: usize) -> Result<Gesture, TransactionError> {
        let owner = self.edits.borrow()[index].owner;
        match self.is_alive(owner) {
            true => self.catch_up(index),
            false => Err(TransactionError::Disposed),
        }
    }

    fn begin(&self, at: Pick) -> Option<()> {
        let (index, handle, target) = self.pick_edit(at)?;
        let owner = self.edits.borrow()[index].owner;
        let mut edits = self.edits.borrow_mut();
        let expected = if !self.holds(target) || !self.is_alive(owner) {
            Err(TransactionError::Disposed)
        } else if edits
            .iter()
            .any(|edit| edit.target == target && edit.open.is_some())
        {
            Err(TransactionError::AlreadyOpen)
        } else {
            let now = self.signal(target).1;
            edits[index].open = Some(Gesture {
                before: now,
                shown: now,
                touched: false,
                previewing: false,
            });
            Ok(())
        };
        drop(edits);
        assert_eq!(handle.begin(), expected);
        Some(())
    }

    fn preview(&self, at: Pick, value: u8) -> Option<()> {
        let (index, handle, target) = self.pick_edit(at)?;
        let expected = self.gesture_of(index).map(|gesture| {
            self.edits.borrow_mut()[index].open = Some(Gesture {
                shown: value,
                touched: true,
                previewing: true,
                ..gesture
            });
            self.record_write(target, value);
        });
        assert_eq!(handle.preview(|held| *held = value), expected);
        if self.catch_up(index).is_ok()
            && let Some(gesture) = &mut self.edits.borrow_mut()[index].open
        {
            gesture.previewing = false;
        }
        Some(())
    }

    fn commit(&self, at: Pick) -> Option<()> {
        let (index, handle, target) = self.pick_edit(at)?;
        let expected = self.gesture_of(index).map(|gesture| {
            let after = self.signal(target).1;
            let edit = &mut self.edits.borrow_mut()[index];
            edit.open = None;
            edit.reverting = (gesture.before == after).then_some(after);
            (gesture.before, after)
        });
        assert_eq!(handle.commit(), expected);
        assert_eq!(
            self.edits.borrow()[index].reverting,
            None,
            "nobody was told that nothing changed"
        );
        Some(())
    }

    fn revert(&self, at: Pick) -> Option<()> {
        let (index, handle, target) = self.pick_edit(at)?;
        let expected = self.gesture_of(index).map(|gesture| {
            let edit = &mut self.edits.borrow_mut()[index];
            edit.open = None;
            edit.reverting = Some(gesture.before);
            if gesture.touched {
                self.record_write(target, gesture.before);
            }
        });
        assert_eq!(handle.revert(), expected);
        assert_eq!(
            self.edits.borrow()[index].reverting,
            None,
            "nobody was told"
        );
        Some(())
    }

    fn agrees(&self) {
        let owners = self.owners.borrow().len();
        let alive = (0..owners).filter(|&owner| self.is_alive(owner)).count();
        assert_eq!(live_owner_count(), alive, "owners held");

        let sources = self.sources.borrow().len();
        let held = (0..sources).filter(|&source| self.holds(source)).count();
        let edits = self.edits.borrow();
        let edited = edits.iter().filter(|edit| self.is_alive(edit.owner));
        assert_eq!(live_signal_count(), held + edited.count(), "signals held");

        let readers = self.readers.borrow();
        let followed = readers.iter().filter(|reader| {
            // An effect that read nothing there is has nothing to wake it, and is let go.
            let follows = reader.seen.iter().any(|seen| seen.value.is_some());
            self.is_alive(reader.owner) && (reader.is_memo || follows)
        });
        assert_eq!(
            live_effect_count(),
            followed.count(),
            "memos and effects held"
        );

        for cleanup in self.cleanups.borrow().iter() {
            let due = usize::from(!self.is_alive(cleanup.owner));
            assert_eq!(cleanup.runs, due, "a cleanup runs once, as its owner goes");
        }
        for edit in edits.iter() {
            if self.is_alive(edit.owner) {
                assert_eq!(edit.handle.is_open(), edit.open.is_some());
            } else if self.signal(edit.target).0.is_alive() {
                assert!(
                    edit.open.is_none(),
                    "nothing put back what it had previewed"
                );
            }
        }
        if self.batches.get() == 0 {
            self.has_settled(&readers);
        }
    }

    fn has_settled(&self, readers: &[Reader]) {
        let mut known = Vec::new();
        for (index, source) in self.sources.borrow().iter().enumerate() {
            let value = untrack(|| match source.node {
                Node::Signal { handle, .. } => handle.try_get(),
                Node::Memo { handle, .. } => handle.try_get(),
            });
            let expected = self.holds(index).then(|| self.settled(index, &mut known));
            assert_eq!(value, expected, "what source {index} holds");
        }
        for (index, reader) in readers.iter().enumerate() {
            if self.is_alive(reader.owner) {
                assert!(!self.is_due(index), "nothing ran again for a write");
            }
        }
    }
}

fn agrees_with(operations: Vec<Operation>, mistake: Mistake, reached: &Reaches) {
    let world = World::new(mistake, Rc::clone(reached));
    let mut batches = Vec::new();
    let in_scope_of = |owner: usize, f: &mut dyn FnMut()| {
        let id = world.owners.borrow()[owner].id;
        world.open.borrow_mut().push(owner);
        with_owner(Some(id), f);
        world.open.borrow_mut().pop();
    };
    for operation in operations {
        world.step.set(world.step.get() + 1);
        let _done = match operation {
            Operation::Open { parent } => {
                let parent = world.pick_owner(parent);
                in_scope_of(parent, &mut || {
                    let scope = owner_scope();
                    world.add_owner(scope.id(), parent);
                });
                Some(())
            }
            Operation::Dispose(victim) => world.pick_victim(victim).map(|it| world.dispose(it)),
            Operation::Make { owner, make } => {
                let owner = world.pick_owner(owner);
                in_scope_of(owner, &mut || world.make(owner, make, None));
                Some(())
            }
            Operation::Disposer {
                owner,
                gate,
                victim,
            } => {
                let owner = world.pick_owner(owner);
                in_scope_of(owner, &mut || {
                    world.make_disposer(owner, gate, victim);
                });
                Some(())
            }
            Operation::Branch {
                owner,
                gate,
                inside,
            } => {
                let owner = world.pick_owner(owner);
                in_scope_of(owner, &mut || {
                    world.make_branch(owner, gate, inside.clone());
                });
                Some(())
            }
            Operation::CleanupThatDisposes { owner, victim } => {
                let owner = world.pick_owner(owner);
                world.pick_victim(victim).map(|victim| {
                    in_scope_of(owner, &mut || {
                        world.add_cleanup(owner, move |world| {
                            if world.is_alive(victim) {
                                world.reach(Reached::AnOwnerDisposedInATeardown);
                                world.dispose(victim);
                            }
                        });
                    })
                })
            }
            Operation::Write { target, value } => world
                .pick_signal(target, None)
                .map(|target| world.write(target, value)),
            Operation::WriteIfChanged { target, value } => {
                world.pick_signal(target, None).map(|target| {
                    let (handle, held) = world.signal(target);
                    if held != value {
                        world.record_write(target, value);
                    }
                    assert_eq!(handle.set_if_changed(value), held != value);
                })
            }
            Operation::OpenBatch => {
                batches.push(OpenBatch::open());
                world.batches.set(batches.len());
                Some(())
            }
            Operation::CloseBatch => batches.pop().map(|batch| {
                world.batches.set(batches.len());
                batch.close();
            }),
            Operation::NewTransaction { owner, target } => {
                let owner = world.pick_owner(owner);
                in_scope_of(owner, &mut || {
                    world.make_edit(owner, target);
                });
                Some(())
            }
            Operation::Begin(edit) => world.begin(edit),
            Operation::Preview { transaction, value } => world.preview(transaction, value),
            Operation::Commit(edit) => world.commit(edit),
            Operation::Revert(edit) => world.revert(edit),
        };
        world.agrees();
    }
    while let Some(batch) = batches.pop() {
        world.batches.set(batches.len());
        batch.close();
    }
    world.agrees();
    world.dispose(0);
    world.agrees();
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes Miri minutes, and what it runs the other tests run there too"
)]
fn whatever_is_made_written_and_disposed_every_memo_and_effect_follows_what_it_reads() {
    let reached = Reaches::default();
    law(2048, operations(), |operations| {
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
fn a_model_that_takes_a_write_of_the_same_value_for_none_is_refuted() {
    law(256, operations(), |operations| {
        agrees_with(
            operations,
            Mistake::AWriteOfTheSameValueIsNone,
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
fn a_model_whose_disposal_leaves_the_owners_below_is_refuted() {
    law(256, operations(), |operations| {
        agrees_with(
            operations,
            Mistake::DisposalStopsAtTheOwner,
            &Reaches::default(),
        )
    });
}

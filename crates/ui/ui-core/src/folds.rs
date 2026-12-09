//! [`Folds`]: the runs of rows a windowed list gains or loses next to each other, a tree's branch opened or shut, each opening from no height and shutting back to none as one block, played row by row: a row stands whole above the edge its run has opened to and at no height below it, keeping its own box, measured whole, while where every row stands by index is told as if each run had played, the folds saying how far each moves what follows it, which is what finds the rows on screen and sizes the spacers for the rest.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::{Rc, Weak};

use motion_core::{Animated, Tween, plays_instantly};
use reactive_core::{
    OwnerId, RwSignal, current_owner, dispose_owner, effect, on_cleanup, owner_scope, signal,
    untrack, with_owner,
};

use crate::height_index::HeightIndex;
use crate::presence::{Departure, Mount, Transition};

/// Where the rows of a list stand by index, built or not, as if every run had played.
pub(crate) trait Heights {
    /// Where row `index` starts; `index` equal to the count is where the last row ends.
    fn offset_of(&self, index: usize) -> f32;
    /// How tall row `index` is.
    fn height(&self, index: usize) -> f32;
}

impl Heights for HeightIndex {
    fn offset_of(&self, index: usize) -> f32 {
        HeightIndex::offset_of(self, index)
    }

    fn height(&self, index: usize) -> f32 {
        HeightIndex::height(self, index)
    }
}

/// Rows all this tall.
pub(crate) struct Uniform(pub(crate) f32);

impl Heights for Uniform {
    fn offset_of(&self, index: usize) -> f32 {
        index as f32 * self.0
    }

    fn height(&self, _: usize) -> f32 {
        self.0
    }
}

/// What one change of a list's items gained and lost, as runs of rows next to each other.
pub(crate) struct Change {
    /// The runs of rows that came into the list, by their indexes among the items now.
    arrived: Vec<Range<usize>>,
    removed: Vec<Removed>,
}

/// A run of rows taken out of a list.
struct Removed {
    ids: Vec<u64>,
    /// How tall each of them stood.
    heights: Vec<f32>,
    /// The row it followed, `None` for a run at the top.
    after: Option<u64>,
}

impl Change {
    /// What changed from the rows `old` names to those `new` names, each by its identity, `height` telling how tall a row of `old` stood by its index there.
    pub(crate) fn between(old: &[u64], new: &[u64], height: impl Fn(usize) -> f32) -> Self {
        let was: HashSet<u64> = old.iter().copied().collect();
        let is: HashSet<u64> = new.iter().copied().collect();
        let removed = runs(old.len(), |at| !is.contains(&old[at]))
            .into_iter()
            .map(|run| Removed {
                ids: old[run.clone()].to_vec(),
                heights: run.clone().map(&height).collect(),
                after: run.start.checked_sub(1).map(|at| old[at]),
            })
            .collect();
        Self {
            arrived: runs(new.len(), |at| !was.contains(&new[at])),
            removed,
        }
    }
}

/// The runs of indexes below `count` that `member` holds, each as long as it goes.
fn runs(count: usize, member: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for at in (0..count).filter(|&at| member(at)) {
        match runs.last_mut() {
            Some(run) if run.end == at => run.end = at + 1,
            _ => runs.push(at..at + 1),
        }
    }
    runs
}

/// One run opening or shutting.
struct Fold {
    /// The identities of its rows, top to bottom.
    ids: Vec<u64>,
    /// Where each of its rows is among them, by identity.
    places: HashMap<u64, usize>,
    stand: Stand,
    /// The most of its height it plays: from its top to the view's bottom edge when it started, so a run running past the view opens what shows of it over the whole motion, and the rest of it comes at once.
    cap: f32,
    progress: Animated<f32>,
    /// What its progress and the mounts of its rows live in, disposed once it has played.
    owner: OwnerId,
}

enum Stand {
    /// Its rows are among the list's, from index `at` on.
    Arriving { at: usize },
    /// Its rows are out of the list, drawn before the row now at index `at`, after the row `after` names, each at the height it stood at and `offsets` below the run's top.
    Leaving {
        at: usize,
        after: Option<u64>,
        heights: Vec<f32>,
        offsets: Vec<f32>,
        whole: f32,
    },
}

impl Stand {
    /// A run of rows `heights` tall taken out of a list from after the row `after` names, whose rows now stand where `placed` says, or `None` where that row is no longer there.
    fn leaving(
        after: Option<u64>,
        heights: Vec<f32>,
        placed: &HashMap<u64, usize>,
    ) -> Option<Self> {
        let at = anchor(after, placed)?;
        let mut offsets = Vec::with_capacity(heights.len());
        let mut whole = 0.0;
        for height in &heights {
            offsets.push(whole);
            whole += height;
        }
        Some(Self::Leaving {
            at,
            after,
            heights,
            offsets,
            whole,
        })
    }
}

/// Where a run following the row `after` names stands among rows placed as `placed` says: right after it, or first.
fn anchor(after: Option<u64>, placed: &HashMap<u64, usize>) -> Option<usize> {
    match after {
        None => Some(0),
        Some(id) => placed.get(&id).map(|at| at + 1),
    }
}

/// Where the rows `ids` names start among rows placed as `placed` says, while they still stand together in order.
fn contiguous(ids: &[u64], placed: &HashMap<u64, usize>) -> Option<usize> {
    let first = *placed.get(ids.first()?)?;
    ids.iter()
        .enumerate()
        .all(|(k, id)| placed.get(id) == Some(&(first + k)))
        .then_some(first)
}

impl Fold {
    fn at(&self) -> usize {
        match self.stand {
            Stand::Arriving { at } | Stand::Leaving { at, .. } => at,
        }
    }

    fn arriving(&self) -> bool {
        matches!(self.stand, Stand::Arriving { .. })
    }

    /// Moves a leaving run to stand after the row it followed among rows placed as `placed` says, answering whether that row is still there.
    fn follow(&mut self, placed: &HashMap<u64, usize>) -> bool {
        let Stand::Leaving { at, after, .. } = &mut self.stand else {
            return false;
        };
        match anchor(*after, placed) {
            Some(now) => {
                *at = now;
                true
            }
            None => false,
        }
    }

    /// How tall its rows stand together once open.
    fn whole(&self, rows: &dyn Heights) -> f32 {
        match &self.stand {
            Stand::Arriving { at } => rows.offset_of(at + self.ids.len()) - rows.offset_of(*at),
            Stand::Leaving { whole, .. } => *whole,
        }
    }

    /// How tall it stands open `progress` of the way.
    fn open(&self, rows: &dyn Heights, progress: f32) -> f32 {
        progress * self.whole(rows).min(self.cap)
    }

    /// Where its row `k` starts below its top, and how tall it is.
    fn row(&self, rows: &dyn Heights, k: usize) -> (f32, f32) {
        match &self.stand {
            Stand::Arriving { at } => (
                rows.offset_of(at + k) - rows.offset_of(*at),
                rows.height(at + k),
            ),
            Stand::Leaving {
                heights, offsets, ..
            } => (offsets[k], heights[k]),
        }
    }
}

/// The runs of a windowed list opening and shutting now.
pub(crate) struct Folds {
    tween: Tween,
    /// The list's owner, which each run's own owner is made under.
    owner: Option<OwnerId>,
    folds: RefCell<Vec<Fold>>,
    /// Bumped whenever a run starts, turns back, or has played.
    revision: RwSignal<u64>,
    /// The departure of each row built now, by its identity, which a run it leaves with plays out.
    cells: RefCell<HashMap<u64, Departure>>,
}

impl Folds {
    /// Runs that open and shut over `tween`, each let go once it has played.
    pub(crate) fn new(tween: Tween) -> Rc<Self> {
        let folds = Rc::new(Self {
            tween,
            owner: current_owner(),
            folds: RefCell::default(),
            revision: signal(0),
            cells: RefCell::default(),
        });
        let watched: Weak<Self> = Rc::downgrade(&folds);
        effect(move || {
            let Some(folds) = watched.upgrade() else {
                return;
            };
            folds.revision.get();
            let played: Vec<OwnerId> = folds
                .folds
                .borrow()
                .iter()
                .filter(|fold| {
                    fold.progress.get();
                    fold.progress.is_settled()
                })
                .map(|fold| fold.owner)
                .collect();
            if !played.is_empty() {
                untrack(|| folds.finish(|fold| played.contains(&fold.owner)));
            }
        });
        folds
    }

    /// Takes in `change`, after which the list's rows are `new` by identity and stand as `rows` says by index, with `band`, from its top to its bottom edge, on screen: each run of it whose top is on screen opens or shuts from there, a run turning back the way it came where the change undoes it.
    pub(crate) fn apply(
        &self,
        change: Change,
        new: &[u64],
        rows: &dyn Heights,
        band: Option<(f32, f32)>,
    ) {
        if change.arrived.is_empty() && change.removed.is_empty() && self.folds.borrow().is_empty()
        {
            return;
        }
        let changed: f32 = change
            .arrived
            .iter()
            .map(|run| rows.offset_of(run.end) - rows.offset_of(run.start))
            .chain(
                change
                    .removed
                    .iter()
                    .flat_map(|run| run.heights.iter().copied()),
            )
            .sum();
        let still = self.tween.duration.is_zero() || plays_instantly();
        // A change taller than the view, every branch of a tree opened at once say, fills the view in a fraction of the motion and would keep every row it touched in the runs' books on every frame: it comes and goes at once instead.
        let band = band.filter(|(top, bottom)| !still && changed <= bottom - top);
        let Some((top, bottom)) = band else {
            self.finish(|_| true);
            return;
        };
        let placed: HashMap<u64, usize> =
            new.iter().enumerate().map(|(at, id)| (*id, at)).collect();
        let mut arrived: Vec<Option<Range<usize>>> = change.arrived.into_iter().map(Some).collect();
        let mut removed: Vec<Option<Removed>> = change.removed.into_iter().map(Some).collect();
        let mut folds = Vec::new();
        let previous = std::mem::take(&mut *self.folds.borrow_mut());
        for mut fold in previous {
            let stays = match fold.arriving() {
                true => match take(&mut removed, |run| run.ids == fold.ids) {
                    Some(run) => Stand::leaving(run.after, run.heights, &placed)
                        .map(|stand| {
                            fold.stand = stand;
                            fold.progress.retarget(0.0);
                        })
                        .is_some(),
                    None => contiguous(&fold.ids, &placed)
                        .map(|at| fold.stand = Stand::Arriving { at })
                        .is_some(),
                },
                false => match take(&mut arrived, |run| new[run.clone()] == fold.ids[..]) {
                    Some(run) => {
                        fold.stand = Stand::Arriving { at: run.start };
                        fold.progress.retarget(1.0);
                        true
                    }
                    None => {
                        fold.ids.iter().all(|id| !placed.contains_key(id)) && fold.follow(&placed)
                    }
                },
            };
            match stays {
                true => folds.push(fold),
                false => dispose_owner(fold.owner),
            }
        }
        let mut fresh: Vec<(usize, Fresh)> = arrived
            .into_iter()
            .flatten()
            .map(|run| (run.start, Fresh::Arriving(run)))
            .chain(removed.into_iter().flatten().filter_map(|run| {
                let at = anchor(run.after, &placed)?;
                Some((at, Fresh::Leaving(run)))
            }))
            .collect();
        fresh.sort_by_key(|(at, fresh)| (*at, matches!(fresh, Fresh::Arriving(_))));
        for (at, run) in fresh {
            sort(&mut folds);
            let start = drawn_at(&folds, rows, rows.offset_of(at));
            if !(top..bottom).contains(&start) {
                continue;
            }
            let fold = match run {
                Fresh::Arriving(run) => {
                    self.begin(new[run].to_vec(), Stand::Arriving { at }, bottom - start)
                }
                Fresh::Leaving(Removed {
                    ids,
                    heights,
                    after,
                }) => {
                    let Some(stand) = Stand::leaving(after, heights, &placed) else {
                        continue;
                    };
                    let fold = self.begin(ids, stand, bottom - start);
                    self.play_out(&fold);
                    fold
                }
            };
            folds.push(fold);
        }
        sort(&mut folds);
        *self.folds.borrow_mut() = folds;
        self.revision.update(|n| *n = n.wrapping_add(1));
    }

    /// A run of the rows `ids`, standing as `stand` says, playing at most `cap` of its height, opening from shut or shutting from open.
    fn begin(&self, ids: Vec<u64>, stand: Stand, cap: f32) -> Fold {
        let (from, to) = match stand {
            Stand::Arriving { .. } => (0.0, 1.0),
            Stand::Leaving { .. } => (1.0, 0.0),
        };
        let (owner, progress) = with_owner(self.owner, || {
            let scope = owner_scope();
            (scope.id(), Animated::new(from, self.tween))
        });
        progress.retarget(to);
        Fold {
            places: ids.iter().enumerate().map(|(k, id)| (*id, k)).collect(),
            ids,
            stand,
            cap,
            progress,
            owner,
        }
    }

    /// Has each row of the leaving `fold` that is built and that it plays wait for it before it goes, out of reach meanwhile.
    fn play_out(&self, fold: &Fold) {
        let cells = self.cells.borrow();
        for (k, id) in fold.ids.iter().enumerate() {
            if fold_plays(fold, k)
                && let Some(departure) = cells.get(id)
            {
                departure.declare(self.mount(fold));
            }
        }
    }

    /// The mount a row of `fold` plays with it, living as long as the run.
    fn mount(&self, fold: &Fold) -> Mount {
        with_owner(Some(fold.owner), || {
            Mount::following(Transition::collapse(self.tween), fold.progress)
        })
    }

    /// Lets go every run `done` picks, its rows standing whole if it opened and gone if it shut.
    fn finish(&self, done: impl Fn(&Fold) -> bool) {
        let gone: Vec<Fold> = {
            let mut folds = self.folds.borrow_mut();
            let (gone, kept) = std::mem::take(&mut *folds).into_iter().partition(&done);
            *folds = kept;
            gone
        };
        if gone.is_empty() {
            return;
        }
        for fold in gone {
            dispose_owner(fold.owner);
        }
        self.revision.update(|n| *n = n.wrapping_add(1));
    }

    /// The stretches, by where rows stand by index, of the rows drawn between `top` and `height` below it: the whole of it while nothing plays, and otherwise the pieces of it the runs leave open, read reactively.
    pub(crate) fn bands(&self, rows: &dyn Heights, top: f32, height: f32) -> Vec<(f32, f32)> {
        self.revision.get();
        let folds = self.folds.borrow();
        if folds.is_empty() {
            return vec![(top, height)];
        }
        let bottom = top + height;
        let mut bands = Vec::new();
        let mut take = |from: f32, to: f32, shift: f32| {
            let (low, high) = (from.max(top + shift), to.min(bottom + shift));
            if high > low {
                bands.push((low, high - low));
            }
        };
        let (mut from, mut shift) = (f32::NEG_INFINITY, 0.0);
        for fold in folds.iter() {
            let start = rows.offset_of(fold.at());
            take(from, start, shift);
            let open = fold.open(rows, fold.progress.get());
            if fold.arriving() {
                let whole = fold.whole(rows);
                take(start, start + open, shift);
                shift += whole - open;
                from = start + whole;
            } else {
                shift -= open;
                from = start;
            }
        }
        take(from, f32::INFINITY, shift);
        bands
    }

    /// How much less than their whole height the rows `run` stand now, the parts of opening runs not open yet, read reactively.
    pub(crate) fn collapsed(&self, rows: &dyn Heights, run: Range<usize>) -> f32 {
        self.revision.get();
        let (from, to) = (rows.offset_of(run.start), rows.offset_of(run.end));
        self.folds
            .borrow()
            .iter()
            .filter(|fold| fold.arriving())
            .map(|fold| {
                let start = rows.offset_of(fold.at());
                let shut = (start + fold.open(rows, fold.progress.get())).max(from);
                let end = (start + fold.whole(rows)).min(to);
                (end - shut).max(0.0)
            })
            .sum()
    }

    /// The rows each leaving run follows, which stay built while it plays so it shuts in its place.
    pub(crate) fn anchors(&self) -> Vec<usize> {
        self.revision.get();
        self.folds
            .borrow()
            .iter()
            .filter(|fold| !fold.arriving())
            .filter_map(|fold| fold.at().checked_sub(1))
            .collect()
    }

    /// Whether the row `id`, taken out of the list, shuts with a run rather than going at once.
    pub(crate) fn plays_exit(&self, id: u64) -> bool {
        self.folds.borrow().iter().any(|fold| {
            !fold.arriving() && fold.places.get(&id).is_some_and(|&k| fold_plays(fold, k))
        })
    }

    /// Whether the row `id` is in a run playing now, read reactively.
    pub(crate) fn holds(&self, id: u64) -> bool {
        self.revision.get();
        self.folds
            .borrow()
            .iter()
            .any(|fold| fold.places.contains_key(&id))
    }

    /// The share of its height the row `id` stands at while a run it is in plays, `None` otherwise, read reactively.
    pub(crate) fn share(&self, id: u64, rows: &dyn Heights) -> Option<f32> {
        self.revision.get();
        let folds = self.folds.borrow();
        let fold = folds.iter().find(|fold| fold.places.contains_key(&id))?;
        let (offset, height) = fold.row(rows, fold.places[&id]);
        let open = fold.open(rows, fold.progress.get());
        Some(match height > 0.0 {
            true => ((open - offset) / height).clamp(0.0, 1.0),
            false => f32::from(u8::from(open > offset)),
        })
    }

    /// Notes the row `id`, built now under `departure`, until it is disposed: a row of an opening run plays that run if it leaves, and any row plays a run it later leaves with.
    pub(crate) fn enroll(self: &Rc<Self>, id: u64, departure: Departure) {
        if let Some(fold) = self
            .folds
            .borrow()
            .iter()
            .find(|fold| fold.arriving() && fold.places.contains_key(&id))
        {
            departure.declare(self.mount(fold));
        }
        self.cells.borrow_mut().insert(id, departure.clone());
        let folds = Rc::downgrade(self);
        on_cleanup(move || {
            let Some(folds) = folds.upgrade() else {
                return;
            };
            let mut cells = folds.cells.borrow_mut();
            if cells.get(&id).is_some_and(|held| held.is(&departure)) {
                cells.remove(&id);
            }
        });
    }
}

/// A run a change brought, not yet playing.
enum Fresh {
    Arriving(Range<usize>),
    Leaving(Removed),
}

/// Whether the row `k` of the leaving `fold` is within what it plays.
fn fold_plays(fold: &Fold, k: usize) -> bool {
    match &fold.stand {
        Stand::Leaving { offsets, whole, .. } => offsets[k] < whole.min(fold.cap),
        Stand::Arriving { .. } => false,
    }
}

/// Takes out of `runs` the first one `matches` holds.
fn take<T>(runs: &mut [Option<T>], matches: impl Fn(&T) -> bool) -> Option<T> {
    runs.iter_mut()
        .find(|run| run.as_ref().is_some_and(&matches))
        .and_then(Option::take)
}

/// Puts `folds` in the order they stand, a run leaving before a run arriving at the same place, as a list puts the rows it is taking out before those it brings.
fn sort(folds: &mut [Fold]) {
    folds.sort_by_key(|fold| (fold.at(), fold.arriving()));
}

/// Where the row standing at `y` by index is drawn, every run in `folds`, which stand in order, open as far as it is now.
fn drawn_at(folds: &[Fold], rows: &dyn Heights, y: f32) -> f32 {
    let mut shift = 0.0;
    for fold in folds {
        let start = rows.offset_of(fold.at());
        if start > y {
            break;
        }
        let open = fold.open(rows, fold.progress.read().peek());
        if fold.arriving() {
            let whole = fold.whole(rows);
            if y < start + whole {
                return start - shift + (y - start).min(open);
            }
            shift += whole - open;
        } else {
            shift -= open;
        }
    }
    y - shift
}

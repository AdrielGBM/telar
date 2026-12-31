//! What an entry hears by itself: the future that follows it while it is read, started again when it is cut off, and the edits it tells of.

use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::rc::{Rc, Weak};

use reactive_core::{
    Moment, Task, Timer, accepts_tasks, batch, run_after, spawn_future, with_owner,
};

use super::{Edit, Entry, Inner};
use crate::asking::{Asking, Tries};
use crate::feed::Channel;
use crate::life::Event;
use crate::{Failure, LocalFuture};

type Followed<E> = Option<LocalFuture<Result<(), E>>>;

/// What follows a key, `None` for one that says nothing by itself.
pub(crate) type Follow<K, T, E> = Rc<dyn Fn(K, Channel<T>) -> Followed<E>>;

/// Where the following of one entry stands.
pub(super) struct Following<T> {
    /// How many of its observers have it followed.
    followers: Cell<usize>,
    asking: Cell<Asking>,
    task: Cell<Option<Task>>,
    /// Which future is the one that follows, so one before it says nothing.
    turn: Cell<u64>,
    rest: RefCell<Option<Timer>>,
    started_at: Cell<Option<Moment>>,
    /// What was heard since the data was last asked for, or is not to be shown yet.
    heard: RefCell<Vec<Edit<T>>>,
}

impl<T> Following<T> {
    pub(super) fn new(is_offline: bool) -> Self {
        Self {
            followers: Cell::new(0),
            asking: Cell::new(Asking::new(is_offline)),
            task: Cell::new(None),
            turn: Cell::new(0),
            rest: RefCell::new(None),
            started_at: Cell::new(None),
            heard: RefCell::default(),
        }
    }

    pub(super) fn is_wanted(&self) -> bool {
        self.followers.get() > 0
    }

    /// Whether there is one, or there will be by itself.
    pub(super) fn is_under_way(&self) -> bool {
        self.asking.get().is_asking()
    }

    pub(super) fn one_more(&self) {
        self.followers.set(self.followers.get() + 1);
    }

    pub(super) fn one_less(&self) {
        self.followers.set(self.followers.get() - 1);
    }

    pub(super) fn go_offline(&self) {
        self.change(Asking::go_offline);
    }

    fn change<R>(&self, change: impl FnOnce(&mut Asking) -> R) -> R {
        let mut asking = self.asking.get();
        let answer = change(&mut asking);
        self.asking.set(asking);
        answer
    }

    /// Makes to `data`, which just arrived, what was heard since it was asked for.
    pub(super) fn make_heard(&self, data: &mut T) {
        for edit in self.heard.take() {
            edit.make_to(data);
        }
    }

    pub(super) fn forget_heard(&self) {
        let heard = self.heard.take();
        drop(heard);
    }

    /// Ends the one there is.
    pub(super) fn stop(&self) {
        self.change(Asking::end);
        self.turn.set(self.turn.get() + 1);
        self.rest.take();
        self.forget_heard();
        if let Some(task) = self.task.take() {
            task.cancel();
        }
    }
}

impl<K, T, E> Inner<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    /// Has `entry` followed if something wants it and nothing does it yet. Answers whether it is from now on, when what it holds may be missing what happened before.
    pub(super) fn follow(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) -> bool {
        let following = &entry.following;
        let is_missing = following.is_wanted() && !following.is_under_way();
        is_missing && following.change(Asking::start) && self.open(entry)
    }

    /// Follows from now on what waited for a network, or for a while to pass.
    pub(super) fn follow_online(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) {
        let following = &entry.following;
        following.change(Asking::go_online);
        if following.is_under_way() && following.task_is_gone() {
            following.rest.take();
            following.change(Asking::start);
            self.resume(entry);
        }
    }

    /// Ends what follows `entry` and starts again, answering as [`follow`](Self::follow) does.
    pub(super) fn follow_anew(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) -> bool {
        entry.following.stop();
        self.follow(entry)
    }

    /// Starts again, and asks for what was missed.
    fn resume(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) {
        if self.open(entry) {
            self.tell(entry, Event::Invalidated);
        }
    }

    fn open(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>) -> bool {
        let following = &entry.following;
        let turn = following.turn.get() + 1;
        following.turn.set(turn);
        let follow = self.follow.borrow().clone();
        let follow = follow.filter(|_| !crate::page::is_written());
        let opened = follow.and_then(|follow| {
            let channel = self.channel(entry, turn);
            self.home.enter(|| follow(entry.key.clone(), channel))
        });
        let Some(future) = opened else {
            following.change(Asking::end);
            return false;
        };
        following.started_at.set(Some(self.home.enter(Moment::now)));
        let open = Open {
            family: Rc::downgrade(self),
            entry: Rc::downgrade(entry),
            turn,
        };
        let task = self.home.enter(|| {
            with_owner(Some(entry.owner), || {
                spawn_future(future, move |outcome| open.end(outcome))
            })
        });
        let task = task.named(self.name).with_origin(entry.asked_at.get());
        following.task.set(Some(task));
        true
    }

    fn channel(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>, turn: u64) -> Channel<T> {
        let (family, followed) = (Rc::downgrade(self), Rc::downgrade(entry));
        let heard = move || {
            let (family, entry) = (family.upgrade()?, followed.upgrade()?);
            (entry.following.turn.get() == turn).then_some((family, entry))
        };
        let asks = heard.clone();
        Channel {
            edit: Rc::new(move |edit| {
                if let Some((family, entry)) = heard() {
                    family.hear_edit(&entry, edit);
                }
            }),
            refresh: Rc::new(move || {
                if let Some((family, entry)) = asks() {
                    entry.following.change(Asking::succeed);
                    family.tell(&entry, Event::Invalidated);
                }
            }),
        }
    }

    fn hear_edit(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>, edit: Edit<T>) {
        entry.following.change(Asking::succeed);
        let is_drafted = !entry.drafts.borrow().is_empty();
        if !is_drafted {
            let edited = entry.data.borrow().as_ref().map(|data| edit.made_to(data));
            if let Some(edited) = edited {
                entry.put(Rc::new(edited));
                let life = entry.life.get();
                self.home.enter(|| batch(|| entry.show(life)));
                self.leave(entry);
            }
        }
        if is_drafted || entry.life.get().is_asking() {
            entry.following.heard.borrow_mut().push(edit);
        }
    }

    fn end_following(self: &Rc<Self>, entry: &Rc<Entry<K, T, E>>, outcome: Result<(), E>) {
        let following = &entry.following;
        following.task.take();
        let tries = Tries {
            limit: None,
            ..self.rules.tries
        };
        let lasted = following.started_at.get().map(|at| at.elapsed());
        if lasted.is_some_and(|lasted| lasted >= tries.longest_rest) {
            following.change(Asking::succeed);
        }
        let rest = match outcome {
            Ok(()) => {
                following.change(Asking::end);
                None
            }
            Err(error) => following.change(|asking| asking.fail(error.retry(), &tries)),
        };
        let Some(rest) = rest else {
            return;
        };
        let (family, entry) = (Rc::downgrade(self), Rc::downgrade(entry));
        let over = move || {
            if let (Some(family), Some(entry)) = (family.upgrade(), entry.upgrade())
                && entry.following.change(Asking::end_rest)
            {
                family.resume(&entry);
            }
        };
        following.rest.replace(Some(run_after(rest, over)));
    }
}

impl<T> Following<T> {
    /// Whether it rests or waits for a network, with nothing following meanwhile.
    fn task_is_gone(&self) -> bool {
        let task = self.task.take();
        let is_gone = task.is_none();
        self.task.set(task);
        is_gone
    }
}

/// One future that follows, held by what hears its end: it is dropped however that comes.
struct Open<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    family: Weak<Inner<K, T, E>>,
    entry: Weak<Entry<K, T, E>>,
    turn: u64,
}

impl<K, T, E> Open<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    fn end(self, outcome: Result<(), E>) {
        if let Some((family, entry)) = self.take_entry() {
            let home = family.home;
            home.enter(|| family.end_following(&entry, outcome));
        }
    }

    /// The entry it is still what follows, once.
    fn take_entry(&self) -> Option<super::Asked<K, T, E>> {
        let (family, entry) = (self.family.upgrade()?, self.entry.upgrade()?);
        if entry.following.turn.get() != self.turn {
            return None;
        }
        entry.following.turn.set(self.turn + 1);
        Some((family, entry))
    }
}

impl<K, T, E> Drop for Open<K, T, E>
where
    K: Clone + Eq + Hash + 'static,
    T: PartialEq + 'static,
    E: Failure,
{
    fn drop(&mut self) {
        if !accepts_tasks() {
            return;
        }
        if let Some((_, entry)) = self.take_entry() {
            entry.following.stop();
        }
    }
}

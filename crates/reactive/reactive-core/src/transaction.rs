//! [`Transaction`]: one gesture's edit of a bound value, previewed live and then committed or reverted as a whole.

use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use crate::Binding;
use crate::runtime::{self, SignalId};

/// Why a [`Transaction`] call did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionError {
    /// A transaction is already open on this signal, this one or another. Transactions do not nest: the outer one owns the snapshot, and a second snapshot taken mid-preview would make "revert" mean two different states.
    AlreadyOpen,
    /// Nothing is open to preview into, commit or revert. A second `commit` or `revert` lands here, which is what makes each one happen exactly once.
    NotOpen,
    /// The signal, or the owner the transaction belongs to, has been disposed.
    Disposed,
}

impl fmt::Display for TransactionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::AlreadyOpen => "a transaction is already open on this signal",
            Self::NotOpen => "no transaction is open",
            Self::Disposed => "the transaction or its signal has been disposed",
        })
    }
}

impl std::error::Error for TransactionError {}

struct Open<T> {
    id: u64,
    before: T,
    shown: T,
    seen: u64,
    touched: bool,
    /// While a preview writes, when what else changes the value, an effect it woke included, is the preview's own doing.
    previewing: bool,
    /// What each gesture that joined this one found as it began.
    joined: Vec<(u64, T)>,
    restores: Vec<Restore<T>>,
}

type CommitListener<T> = Rc<dyn Fn(&T, &T)>;
type RevertListener<T> = Rc<dyn Fn(&T)>;
type RestoreMaker<T> = Rc<dyn Fn() -> Box<dyn FnOnce(&T)>>;

/// What puts back something a gesture moved besides the bound value, under the id of the listener that made it.
type Restore<T> = (u64, Box<dyn FnOnce(&T)>);

struct State<T: 'static> {
    target: Binding<T>,
    /// The transaction this one is a part of, which decides everything for it.
    whole: Option<Rc<dyn Whole<T>>>,
    open: Option<Open<T>>,
    last_id: u64,
    on_commit: Vec<(u64, CommitListener<T>)>,
    on_revert: Vec<(u64, RevertListener<T>)>,
    restore_makers: Vec<(u64, RestoreMaker<T>)>,
}

impl<T> State<T> {
    fn over(target: Binding<T>, whole: Option<Rc<dyn Whole<T>>>) -> Self {
        Self {
            target,
            whole,
            open: None,
            last_id: 0,
            on_commit: Vec::new(),
            on_revert: Vec::new(),
            restore_makers: Vec::new(),
        }
    }

    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
}

/// The transaction a [part](Transaction::bind) belongs to, as the part drives it.
trait Whole<P> {
    fn is_open(&self) -> bool;
    fn before(&self) -> Option<P>;
    fn begin(&self) -> Result<(), TransactionError>;
    fn preview(&self, change: &mut dyn FnMut(&mut P)) -> Result<(), TransactionError>;
    fn commit(&self) -> Result<(P, P), TransactionError>;
    fn revert(&self) -> Result<(), TransactionError>;
    fn gesture(&self) -> Result<TransactionGesture, TransactionError>;
    fn on_commit(&self, listener: CommitListener<P>);
    fn on_revert(&self, listener: RevertListener<P>);
    fn restore_with(&self, make: RestoreMaker<P>);
}

struct PartOf<T: 'static, P> {
    whole: Transaction<T>,
    read: Rc<dyn Fn(&T) -> P>,
    write: Rc<dyn Fn(&mut T, P)>,
}

impl<T: Clone + PartialEq + 'static, P: Clone + PartialEq + 'static> Whole<P> for PartOf<T, P> {
    fn is_open(&self) -> bool {
        self.whole.is_open()
    }

    fn before(&self) -> Option<P> {
        self.whole.before().map(|before| (self.read)(&before))
    }

    fn begin(&self) -> Result<(), TransactionError> {
        self.whole.begin()
    }

    fn preview(&self, change: &mut dyn FnMut(&mut P)) -> Result<(), TransactionError> {
        self.whole.preview(|value| {
            let mut part = (self.read)(value);
            change(&mut part);
            (self.write)(value, part);
        })
    }

    fn commit(&self) -> Result<(P, P), TransactionError> {
        let (before, after) = self.whole.commit()?;
        Ok(((self.read)(&before), (self.read)(&after)))
    }

    fn revert(&self) -> Result<(), TransactionError> {
        self.whole.revert()
    }

    fn gesture(&self) -> Result<TransactionGesture, TransactionError> {
        self.whole.gesture()
    }

    fn on_commit(&self, listener: CommitListener<P>) {
        let read = Rc::clone(&self.read);
        self.whole.on_commit(move |before, after| {
            let (before, after) = (read(before), read(after));
            if before != after {
                listener(&before, &after);
            }
        });
    }

    fn on_revert(&self, listener: RevertListener<P>) {
        let (read, told) = (Rc::clone(&self.read), Rc::clone(&listener));
        self.whole.on_revert(move |before| told(&read(before)));
        let read = Rc::clone(&self.read);
        self.whole.on_commit(move |before, after| {
            let before = read(before);
            if before == read(after) {
                listener(&before);
            }
        });
    }

    fn restore_with(&self, make: RestoreMaker<P>) {
        let read = Rc::clone(&self.read);
        self.whole.restore_with(move || {
            let (restore, read) = (make(), Rc::clone(&read));
            move |before: &T| restore(&read(before))
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    Commit,
    Revert,
}

/// One gesture on a [`Transaction`], from [`Transaction::gesture`]: [committed](Self::commit) as it is let go, [reverted](Self::revert) as it is given up, or as this is dropped with neither said.
#[must_use = "a gesture dropped undecided is reverted"]
pub struct TransactionGesture {
    end: Option<Box<dyn FnOnce(End)>>,
}

impl TransactionGesture {
    fn ending(end: impl FnOnce(End) + 'static) -> Self {
        Self {
            end: Some(Box::new(end)),
        }
    }

    /// Keeps what the gesture changed: it commits the transaction it opened, and leaves one it joined to whoever opened it.
    pub fn commit(mut self) {
        self.end_as(End::Commit);
    }

    /// Puts back what the gesture changed, and nothing that a transaction it joined had changed before it.
    pub fn revert(mut self) {
        self.end_as(End::Revert);
    }

    fn end_as(&mut self, how: End) {
        if let Some(end) = self.end.take() {
            end(how);
        }
    }
}

impl Drop for TransactionGesture {
    fn drop(&mut self) {
        self.end_as(End::Revert);
    }
}

/// A gesture's edit of a [`Binding`], a signal or a part of one, previewed live via [`preview`](Self::preview) and closed by exactly one [`commit`](Self::commit) or [`revert`](Self::revert): only one may be open per signal at a time, a write from elsewhere that changes the bound value while it's open moves the snapshot forward instead of being clobbered, while one that leaves it as previewed, such as a write to another part of the same signal, does not, and disposing the owner active at [`new`](Self::new) reverts it mid-gesture.
pub struct Transaction<T: 'static> {
    source: SignalId,
    state: SignalId,
    _marker: PhantomData<T>,
}

impl<T: 'static> Clone for Transaction<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Transaction<T> {}

impl<T: Clone + PartialEq + 'static> Transaction<T> {
    /// A transaction over `target` with nothing open yet. Disposing the owner active here reverts any gesture still open.
    pub fn new(target: impl Into<Binding<T>>) -> Self {
        let transaction = Self::over(target.into(), None);
        crate::on_cleanup(move || {
            let _ = transaction.revert();
        });
        transaction
    }

    fn over(target: Binding<T>, whole: Option<Rc<dyn Whole<T>>>) -> Self {
        Self {
            source: target.source(),
            state: runtime::create_signal_storage(State::over(target, whole)),
            _marker: PhantomData,
        }
    }

    /// This transaction as an edit of one part of its value, or of a value worked out of it, as [`Binding::bind`] binds one: `read` takes it from the value and `write` puts a new one into it. It is the same transaction, so controls that each edit a field of one record make their gestures on the record, and what is committed or reverted is the whole of it.
    ///
    /// What is added to the part hears how each gesture ended for the part: a commit that changed it, as it was before and after, and one that changed only the rest of the value as a revert.
    pub fn bind<P: Clone + PartialEq + 'static>(
        &self,
        read: impl Fn(&T) -> P + 'static,
        write: impl Fn(&mut T, P) + 'static,
    ) -> Transaction<P> {
        let whole = PartOf {
            whole: *self,
            read: Rc::new(read),
            write: Rc::new(write),
        };
        let (read, write) = (Rc::clone(&whole.read), Rc::clone(&whole.write));
        let target = self.target().bind(
            move |value| read(value),
            move |value, part| write(value, part),
        );
        Transaction::over(target, Some(Rc::new(whole)))
    }

    /// Adds a listener called with `(before, after)` on every commit that changed the value, whoever asked for it: a drag's release, a popover's outside click, or a direct [`commit`](Self::commit). One that ends where it began is heard by [`on_revert`](Self::on_revert) instead, so what is opened as a gesture begins is closed in both. It is heard beside every other listener until the owner active here goes. Untracked, so reading signals here subscribes nothing.
    pub fn on_commit(self, f: impl Fn(&T, &T) + 'static) -> Self {
        let f: CommitListener<T> = Rc::new(f);
        match self.whole() {
            Some(whole) => whole.on_commit(f),
            None => drop(self.listen(|s| &mut s.on_commit, f)),
        }
        self
    }

    /// Adds a listener called with the value as it was found each time the transaction closes leaving it as it was, whoever asked for it: given up, by Escape, another button mid-drag, a popover canceled or the owner going away, or [committed](Self::commit) with nothing changed. The signal is back by then. Every transaction that opens is heard to end once, here or by [`on_commit`](Self::on_commit), unless its signal is disposed first, which leaves no value to tell of; a gesture that joined one and is given up alone does not end it. Heard beside every other listener until the owner active here goes. Untracked, like [`on_commit`](Self::on_commit).
    pub fn on_revert(self, f: impl Fn(&T) + 'static) -> Self {
        let f: RevertListener<T> = Rc::new(f);
        match self.whole() {
            Some(whole) => whole.on_revert(f),
            None => drop(self.listen(|s| &mut s.on_revert, f)),
        }
        self
    }

    /// Puts back what a gesture moves besides the bound value. `f` runs as each gesture begins, the one that opens the transaction and each that [joins](Self::gesture) it, and at once where the transaction is open already, and answers what undoes it: run with the restored value once it is back, if that gesture is reverted. Heard until the owner active here goes. Untracked, like [`on_commit`](Self::on_commit).
    pub fn restore_with<R: FnOnce(&T) + 'static>(self, f: impl Fn() -> R + 'static) -> Self {
        let make: RestoreMaker<T> = Rc::new(move || Box::new(f()));
        match self.whole() {
            Some(whole) => whole.restore_with(make),
            None => {
                let id = self.listen(|s| &mut s.restore_makers, Rc::clone(&make));
                // Added to a transaction already open, as by a control a popover builds, it has missed the beginning.
                if self.is_open() {
                    let restore = runtime::untracked(|| make());
                    let _ = self.with_state(|s| {
                        if let (Some(id), Some(open)) = (id, &mut s.open) {
                            open.restores.push((id, restore));
                        }
                    });
                }
            }
        }
        self
    }

    fn listen<L: 'static>(
        &self,
        of: fn(&mut State<T>) -> &mut Vec<(u64, L)>,
        listener: L,
    ) -> Option<u64> {
        let transaction = *self;
        let id = self.with_state(|s| {
            let id = s.next_id();
            of(s).push((id, listener));
            id
        })?;
        crate::on_cleanup(move || {
            let forgotten = transaction.with_state(|s| {
                let listeners = of(s);
                let at = listeners.iter().position(|(at, _)| *at == id)?;
                Some(listeners.remove(at))
            });
            drop(forgotten);
        });
        Some(id)
    }

    fn whole(&self) -> Option<Rc<dyn Whole<T>>> {
        self.with_state(|s| s.whole.clone()).flatten()
    }

    /// What the transaction edits.
    pub fn target(&self) -> Binding<T> {
        self.bound()
            .expect("a transaction is used only while the owner it was made under lives")
    }

    /// Whether a gesture is currently open on it.
    pub fn is_open(&self) -> bool {
        match self.whole() {
            Some(whole) => whole.is_open(),
            None => self.opened().is_some(),
        }
    }

    /// The snapshot a preview is measured from, or `None` when nothing is open.
    pub fn before(&self) -> Option<T> {
        if let Some(whole) = self.whole() {
            return whole.before();
        }
        self.sync().ok()?;
        self.with_state(|s| s.open.as_ref().map(|o| o.before.clone()))
            .flatten()
    }

    /// Snapshots the bound value and opens the transaction.
    pub fn begin(&self) -> Result<(), TransactionError> {
        if let Some(whole) = self.whole() {
            return whole.begin();
        }
        let seen = runtime::signal_version(self.source).ok_or(TransactionError::Disposed)?;
        if self
            .with_state(|s| s.open.is_some())
            .ok_or(TransactionError::Disposed)?
            || !runtime::claim_transaction(self.source)
        {
            return Err(TransactionError::AlreadyOpen);
        }
        let before = self.bound()?.peek();
        let restores = self.restores();
        self.with_state(|s| {
            s.open = Some(Open {
                id: s.next_id(),
                shown: before.clone(),
                before,
                seen,
                touched: false,
                previewing: false,
                joined: Vec::new(),
                restores,
            })
        })
        .ok_or(TransactionError::Disposed)
    }

    /// Begins a gesture, a drag's or any other that is let go of or given up: it opens the transaction, or joins it where it is open already, as in a popover that edits the same value.
    ///
    /// Reverting a gesture that joined puts the value back where that gesture found it and leaves the transaction open, for whoever opened it to decide; committing one decides nothing. A gesture that begins while another transaction holds the signal ends the same way.
    pub fn gesture(&self) -> Result<TransactionGesture, TransactionError> {
        if let Some(whole) = self.whole() {
            return whole.gesture();
        }
        match self.begin() {
            Ok(()) => {
                let transaction = *self;
                let opened = self.opened();
                Ok(TransactionGesture::ending(move |how| {
                    if transaction.opened() != opened {
                        return;
                    }
                    let _ = match how {
                        End::Commit => transaction.commit().map(drop),
                        End::Revert => transaction.revert(),
                    };
                }))
            }
            Err(TransactionError::AlreadyOpen) if self.is_open() => self.join(),
            Err(TransactionError::AlreadyOpen) => self.beside_another(),
            Err(error) => Err(error),
        }
    }

    fn join(&self) -> Result<TransactionGesture, TransactionError> {
        self.sync()?;
        let transaction = *self;
        let found = self.bound()?.peek();
        let restores = self.restores();
        let joined = self
            .with_state(|s| {
                let id = s.next_id();
                s.open.as_mut()?.joined.push((id, found));
                Some(id)
            })
            .flatten()
            .ok_or(TransactionError::NotOpen)?;
        Ok(TransactionGesture::ending(move |how| {
            let _ = transaction.sync();
            let found = transaction.with_state(|s| {
                let joined_here = &mut s.open.as_mut()?.joined;
                let at = joined_here.iter().position(|(id, _)| *id == joined)?;
                Some(joined_here.remove(at).1)
            });
            let (End::Revert, Some(found)) = (how, found.flatten()) else {
                return;
            };
            runtime::batch(|| {
                if transaction.bound().is_ok_and(|now| now.peek() != found) {
                    let _ = transaction.preview(|value| *value = found.clone());
                }
                transaction.restore(restores, &found);
            });
        }))
    }

    /// A gesture while another transaction holds the signal, which it writes straight to.
    fn beside_another(&self) -> Result<TransactionGesture, TransactionError> {
        let transaction = *self;
        let found = self.bound()?.peek();
        let restores = self.restores();
        Ok(TransactionGesture::ending(move |how| {
            if how == End::Commit || runtime::signal_version(transaction.source).is_none() {
                return;
            }
            let Ok(target) = transaction.bound() else {
                return;
            };
            runtime::batch(|| {
                target.set_if_changed(found.clone());
                transaction.restore(restores, &found);
            });
        }))
    }

    fn opened(&self) -> Option<u64> {
        self.with_state(|s| s.open.as_ref().map(|open| open.id))
            .flatten()
    }

    fn restores(&self) -> Vec<Restore<T>> {
        let makers = self
            .with_state(|s| s.restore_makers.clone())
            .unwrap_or_default();
        runtime::untracked(|| makers.iter().map(|(id, make)| (*id, make())).collect())
    }

    /// Runs `restores`, the latest first, but for those whose listener went while the gesture ran.
    fn restore(&self, restores: Vec<Restore<T>>, before: &T) {
        for (id, restore) in restores.into_iter().rev() {
            let heard = self.with_state(|s| s.restore_makers.iter().any(|(at, _)| *at == id));
            if heard == Some(true) {
                runtime::untracked(|| restore(before));
            }
        }
    }

    /// Writes `f`'s change through the binding, live and unrecorded.
    pub fn preview(&self, f: impl FnOnce(&mut T)) -> Result<(), TransactionError> {
        if let Some(whole) = self.whole() {
            let mut f = Some(f);
            return whole.preview(&mut |part| {
                if let Some(f) = f.take() {
                    f(part);
                }
            });
        }
        self.sync()?;
        let target = self.bound()?;
        let mut value = target.peek();
        f(&mut value);
        // Marked before the write, whose effects may revert, commit or dispose this very transaction.
        let outer = self.mark_previewing(true);
        let mut panicked = None;
        runtime::contain(&mut panicked, || target.set(value));
        // Taken in before what follows counts as somebody else's. Held until then, as an effect the panic left queued may panic too.
        let held = runtime::OpenBatch::open();
        runtime::contain(&mut panicked, || {
            let _closed = self.sync();
        });
        self.mark_previewing(outer);
        if panicked.is_none() {
            runtime::contain(&mut panicked, || held.close());
        }
        runtime::resume_unless_unwinding(panicked);
        Ok(())
    }

    /// Closes the transaction keeping what was previewed, and answers `(before, after)`. One that ends where it began is told to [`on_revert`](Self::on_revert), as nothing changed.
    pub fn commit(&self) -> Result<(T, T), TransactionError> {
        if let Some(whole) = self.whole() {
            return whole.commit();
        }
        let open = self.close()?;
        let after = self.bound()?.peek();
        if open.before == after {
            self.tell_unchanged(&open.before);
            return Ok((open.before, after));
        }
        let listeners = self.with_state(|s| s.on_commit.clone()).unwrap_or_default();
        for (_, listener) in listeners {
            runtime::untracked(|| listener(&open.before, &after));
        }
        Ok((open.before, after))
    }

    /// Closes the transaction putting the snapshot back.
    pub fn revert(&self) -> Result<(), TransactionError> {
        if let Some(whole) = self.whole() {
            return whole.revert();
        }
        let open = self.close()?;
        let target = self.bound()?;
        // Everybody is told before an effect of the write runs, as one may dispose this transaction and with it whom to tell.
        runtime::batch(|| {
            if open.touched {
                target.set(open.before.clone());
            }
            self.restore(open.restores, &open.before);
            self.tell_unchanged(&open.before);
        });
        Ok(())
    }

    fn tell_unchanged(&self, before: &T) {
        let listeners = self.with_state(|s| s.on_revert.clone()).unwrap_or_default();
        for (_, listener) in listeners {
            runtime::untracked(|| listener(before));
        }
    }

    /// Says whether a preview is writing the open gesture, answering whether another was already, one whose effects made this one.
    fn mark_previewing(&self, previewing: bool) -> bool {
        self.with_state(|s| {
            s.open.as_mut().is_some_and(|open| {
                open.touched |= previewing;
                std::mem::replace(&mut open.previewing, previewing)
            })
        })
        .unwrap_or(false)
    }

    fn close(&self) -> Result<Open<T>, TransactionError> {
        self.sync()?;
        let open = self
            .with_state(|s| s.open.take())
            .flatten()
            .ok_or(TransactionError::NotOpen)?;
        runtime::release_transaction(self.source);
        Ok(open)
    }

    /// Rebases the snapshot onto a write to the signal this transaction did not make that changed the bound value, and closes it when the signal is gone.
    fn sync(&self) -> Result<(), TransactionError> {
        let open = self
            .with_state(|s| s.open.as_ref().map(|o| o.seen))
            .ok_or(TransactionError::Disposed)?;
        let Some(seen) = open else {
            return Err(TransactionError::NotOpen);
        };
        let Some(version) = runtime::signal_version(self.source) else {
            let abandoned = self.with_state(|s| s.open.take());
            runtime::release_transaction(self.source);
            drop(abandoned);
            return Err(TransactionError::Disposed);
        };
        if version != seen {
            let now = self.bound()?.peek();
            let stale = self.with_state(|s| {
                s.open.as_mut().and_then(|open| {
                    open.seen = version;
                    if open.shown == now {
                        return None;
                    }
                    if open.previewing {
                        return Some(vec![std::mem::replace(&mut open.shown, now)]);
                    }
                    open.touched = false;
                    let found = open.joined.iter_mut().map(|(_, found)| found);
                    Some(
                        found
                            .chain([&mut open.shown, &mut open.before])
                            .map(|held| std::mem::replace(held, now.clone()))
                            .collect(),
                    )
                })
            });
            drop(stale);
        }
        Ok(())
    }

    fn bound(&self) -> Result<Binding<T>, TransactionError> {
        self.with_state(|s| s.target)
            .ok_or(TransactionError::Disposed)
    }

    /// Values are handed out rather than dropped in here: this runs under the state signal's own borrow, and a value whose drop reaches this transaction again would collide with it.
    fn with_state<R>(&self, f: impl FnOnce(&mut State<T>) -> R) -> Option<R> {
        runtime::try_update_signal_value::<State<T>, R>(self.state, f)
    }
}

#[cfg(test)]
#[path = "transaction.test.rs"]
mod tests;

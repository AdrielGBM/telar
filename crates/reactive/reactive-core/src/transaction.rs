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
    before: T,
    shown: T,
    seen: u64,
    touched: bool,
    /// While a preview writes, when what else changes the value, an effect it woke included, is the preview's own doing.
    previewing: bool,
}

type CommitListener<T> = Rc<dyn Fn(&T, &T)>;
type RevertListener<T> = Rc<dyn Fn(&T)>;

struct State<T: 'static> {
    target: Binding<T>,
    open: Option<Open<T>>,
    on_commit: Option<CommitListener<T>>,
    on_revert: Option<RevertListener<T>>,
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
        let target = target.into();
        let source = target.source;
        let state = runtime::create_signal_storage(State::<T> {
            target,
            open: None,
            on_commit: None,
            on_revert: None,
        });
        let transaction = Self {
            source,
            state,
            _marker: PhantomData,
        };
        crate::on_cleanup(move || {
            let _ = transaction.revert();
        });
        transaction
    }

    /// Called with `(before, after)` on every commit, whoever asked for it — a drag's release, a popover's outside click, or a direct [`commit`](Self::commit). Untracked, so reading signals here subscribes nothing.
    pub fn on_commit(self, f: impl Fn(&T, &T) + 'static) -> Self {
        let f: CommitListener<T> = Rc::new(f);
        let replaced = self.with_state(|s| s.on_commit.replace(f));
        drop(replaced);
        self
    }

    /// Called with the restored snapshot on every revert, whoever asked for it — Escape, another button mid-drag, a popover canceled, the owner going away — once the signal is back. For a gesture that moves more than its own signal and has to put the rest back too. Untracked, like [`on_commit`](Self::on_commit).
    pub fn on_revert(self, f: impl Fn(&T) + 'static) -> Self {
        let f: RevertListener<T> = Rc::new(f);
        let replaced = self.with_state(|s| s.on_revert.replace(f));
        drop(replaced);
        self
    }

    /// What the transaction edits.
    pub fn target(&self) -> Binding<T> {
        self.bound()
            .expect("a transaction is used only while the owner it was made under lives")
    }

    /// Whether a gesture is currently open on it.
    pub fn is_open(&self) -> bool {
        self.with_state(|s| s.open.is_some()).unwrap_or(false)
    }

    /// The snapshot a preview is measured from, or `None` when nothing is open.
    pub fn before(&self) -> Option<T> {
        self.sync().ok()?;
        self.with_state(|s| s.open.as_ref().map(|o| o.before.clone()))
            .flatten()
    }

    /// Snapshots the bound value and opens the transaction.
    pub fn begin(&self) -> Result<(), TransactionError> {
        let seen = runtime::signal_version(self.source).ok_or(TransactionError::Disposed)?;
        if self
            .with_state(|s| s.open.is_some())
            .ok_or(TransactionError::Disposed)?
            || !runtime::claim_transaction(self.source)
        {
            return Err(TransactionError::AlreadyOpen);
        }
        let before = self.bound()?.peek();
        self.with_state(|s| {
            s.open = Some(Open {
                shown: before.clone(),
                before,
                seen,
                touched: false,
                previewing: false,
            })
        })
        .ok_or(TransactionError::Disposed)
    }

    /// Writes `f`'s change through the binding, live and unrecorded.
    pub fn preview(&self, f: impl FnOnce(&mut T)) -> Result<(), TransactionError> {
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

    /// Closes the transaction keeping what was previewed, and answers `(before, after)`.
    pub fn commit(&self) -> Result<(T, T), TransactionError> {
        let open = self.close()?;
        let after = self.bound()?.peek();
        if let Some(listener) = self.with_state(|s| s.on_commit.clone()).flatten() {
            runtime::untracked(|| listener(&open.before, &after));
        }
        Ok((open.before, after))
    }

    /// Closes the transaction putting the snapshot back.
    pub fn revert(&self) -> Result<(), TransactionError> {
        let open = self.close()?;
        let listener = self.with_state(|s| s.on_revert.clone()).flatten();
        match (open.touched, listener) {
            (true, Some(listener)) => {
                self.bound()?.set(open.before.clone());
                runtime::untracked(|| listener(&open.before));
            }
            (true, None) => self.bound()?.set(open.before),
            (false, Some(listener)) => runtime::untracked(|| listener(&open.before)),
            (false, None) => {}
        }
        Ok(())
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
                        return Some(std::mem::replace(&mut open.shown, now));
                    }
                    open.touched = false;
                    open.shown = now.clone();
                    Some(std::mem::replace(&mut open.before, now))
                })
            });
            drop(stale);
        }
        Ok(())
    }

    fn bound(&self) -> Result<Binding<T>, TransactionError> {
        self.with_state(|s| s.target.clone())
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

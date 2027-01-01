//! What a panel says has happened: [`Log`], the entries written to it and the work it times.

use std::fmt::Display;
use std::marker::PhantomData;
use std::time::Duration;

use ui_tree::{PanelCourse, PanelEntry, PanelTone};

use super::registry::{self, EntryId, PanelId};

/// Where a panel's history is written, which [`register`](super::register) answers. A copy writes to the same one.
///
/// A panel keeps its last 256 entries, from when it is registered until it goes, whether or not anybody is looking, and across a rebuild that is swapped in while the app runs. Once the panel is gone, and in a build without the devtools, writing does nothing, and what builds an entry is not even called.
#[derive(Clone, Copy)]
pub struct Log {
    panel: PanelId,
    on_this_thread: PhantomData<*const ()>,
}

impl Log {
    pub(super) fn of(panel: PanelId) -> Self {
        Self {
            panel,
            on_this_thread: PhantomData,
        }
    }

    /// Writes down something that has just happened: a page opened, a message received. Reading a signal in `entry` follows nothing.
    pub fn record(self, entry: impl FnOnce() -> Entry) {
        registry::record(self.panel, entry);
    }

    /// Writes down something that takes time as it starts, for [`Work::finish`] to say how it went. Reading a signal in `entry` follows nothing.
    pub fn begin(self, entry: impl FnOnce() -> Entry) -> Work {
        Work {
            entry: registry::begin(self.panel, entry),
            tone: PanelTone::Neutral,
            on_this_thread: PhantomData,
        }
    }
}

/// One thing a panel's history tells of.
pub struct Entry(pub(super) PanelEntry);

impl Entry {
    /// What happened, in a word or two: `"Pushed"`, `"Load"`.
    pub fn new(what: impl Into<String>) -> Self {
        Self(PanelEntry {
            what: what.into(),
            with: None,
            about: None,
            at: Duration::ZERO,
            course: PanelCourse::Moment,
        })
    }

    /// What it was done with or to, in words.
    pub fn with(self, with: impl Into<String>) -> Self {
        Self(PanelEntry {
            with: Some(with.into()),
            ..self.0
        })
    }

    /// The row it is about, by the key [`Rows::row`](super::Rows::row) was given, whose detail then tells of it.
    pub fn about(self, row: impl Display) -> Self {
        Self(PanelEntry {
            about: Some(row.to_string()),
            ..self.0
        })
    }
}

/// Work a panel's history shows as running. Dropped without [`finish`](Self::finish), it ends there as neutral, as a load that is canceled does.
#[must_use = "dropping it ends the work"]
pub struct Work {
    entry: EntryId,
    tone: PanelTone,
    on_this_thread: PhantomData<*const ()>,
}

impl Work {
    /// Says otherwise what the work is, for what is known only once it is under way or over.
    #[cfg(feature = "panels")]
    pub(crate) fn retell(&self, said: impl FnOnce() -> Entry) {
        registry::retell(self.entry, said);
    }

    /// Ends the work, and says how it went.
    pub fn finish(mut self, tone: PanelTone) {
        self.tone = tone;
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        registry::end(self.entry, self.tone);
    }
}

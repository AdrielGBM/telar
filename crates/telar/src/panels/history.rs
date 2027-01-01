//! What has happened in one panel, as far back as is kept.

use std::collections::VecDeque;
use std::time::Duration;

use ui_tree::{PanelCourse, PanelEntry, PanelHistory, PanelTone};

/// How many entries a panel keeps.
const MAX_ENTRIES: usize = 256;

#[derive(Default)]
pub(super) struct History {
    /// The oldest first, each under a number of its own.
    entries: VecDeque<(u64, PanelEntry)>,
    last_id: u64,
    dropped: usize,
}

impl History {
    /// One that goes on from `earlier`.
    pub(super) fn after(earlier: PanelHistory) -> Self {
        let mut history = Self::default();
        history.go_on_from(earlier, Duration::ZERO);
        history
    }

    /// Adds an entry at the end, answering its number.
    pub(super) fn add(&mut self, entry: PanelEntry) -> u64 {
        self.last_id += 1;
        self.entries.push_back((self.last_id, entry));
        self.let_go_of_the_oldest();
        self.last_id
    }

    /// Ends the entry numbered `id` at `now`, unless it is one let go of.
    pub(super) fn end(&mut self, id: u64, now: Duration, tone: PanelTone) {
        if let Some((_, entry)) = self.entries.iter_mut().rev().find(|(of, _)| *of == id) {
            end(entry, now, tone);
        }
    }

    /// Puts the words of `said` on the entry numbered `id`, unless it is one let go of.
    pub(super) fn retell(&mut self, id: u64, said: PanelEntry) {
        if let Some((_, entry)) = self.entries.iter_mut().rev().find(|(of, _)| *of == id) {
            *entry = PanelEntry {
                at: entry.at,
                course: entry.course,
                ..said
            };
        }
    }

    pub(super) fn told(&self) -> PanelHistory {
        PanelHistory {
            entries: self
                .entries
                .iter()
                .map(|(_, entry)| entry.clone())
                .collect(),
            dropped: self.dropped,
        }
    }

    /// What it tells once the build it is in goes, with what is still running in it ended at `now`.
    #[cfg(feature = "dev")]
    pub(super) fn settled(&self, now: Duration) -> PanelHistory {
        let mut told = self.told();
        for entry in &mut told.entries {
            if entry.course == PanelCourse::Running {
                end(entry, now, PanelTone::Neutral);
            }
        }
        told
    }

    /// Puts `earlier` ahead of what is here, whose times count from `later` on.
    pub(super) fn go_on_from(&mut self, earlier: PanelHistory, later: Duration) {
        for (_, entry) in &mut self.entries {
            entry.at += later;
        }
        for entry in earlier.entries.into_iter().rev() {
            self.last_id += 1;
            self.entries.push_front((self.last_id, entry));
        }
        self.dropped += earlier.dropped;
        self.let_go_of_the_oldest();
    }

    fn let_go_of_the_oldest(&mut self) {
        while self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
            self.dropped += 1;
        }
    }
}

fn end(entry: &mut PanelEntry, now: Duration, tone: PanelTone) {
    entry.course = PanelCourse::Ended {
        lasted: now.saturating_sub(entry.at),
        tone,
    };
}

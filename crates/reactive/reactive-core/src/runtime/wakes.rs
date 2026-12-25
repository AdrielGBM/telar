//! What a flush that does not end reports: the effects that ran in its last rounds and the signals that woke them, by the place in the source each was made at.

use std::fmt;
#[cfg(debug_assertions)]
use std::panic::Location;

use slotmap::SlotMap;

use super::{EffectEntry, SignalId, SignalStorage};

/// How many rounds are watched before a flush gives up, enough for a loop that goes through several effects to close.
pub(super) const WATCHED_ROUNDS: usize = 16;

const SHOWN: usize = 12;

/// Where a signal, a memo or an effect was made. Kept in a development build alone, so a shipping one pays nothing for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct MadeAt {
    #[cfg(debug_assertions)]
    at: &'static Location<'static>,
}

impl MadeAt {
    #[cfg_attr(debug_assertions, track_caller)]
    pub(crate) fn here() -> Self {
        Self {
            #[cfg(debug_assertions)]
            at: Location::caller(),
        }
    }
}

impl fmt::Display for MadeAt {
    #[cfg(debug_assertions)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.at.fmt(f)
    }

    #[cfg(not(debug_assertions))]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a place only a development build keeps")
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Node {
    kind: &'static str,
    made_at: MadeAt,
}

/// The nodes that woke one another in the rounds watched, each pair once, in the order it was first seen.
#[derive(Default)]
pub(crate) struct Wakes(Vec<(Node, Node)>);

impl Wakes {
    /// Notes that `woken` runs, and which of its sources moved since it last did.
    pub(super) fn note(&mut self, woken: &EffectEntry, signals: &SlotMap<SignalId, SignalStorage>) {
        let node = Node {
            kind: match woken.produces {
                Some(_) => "memo",
                None => "effect",
            },
            made_at: woken.made_at,
        };
        for (&source, &seen) in woken.sources.iter().zip(&woken.source_versions) {
            let Some(source) = signals.get(source).filter(|now| now.version != seen) else {
                continue;
            };
            let waker = Node {
                kind: match source.producer {
                    Some(_) => "memo",
                    None => "signal",
                },
                made_at: source.made_at,
            };
            if !self.0.contains(&(node, waker)) {
                self.0.push((node, waker));
            }
        }
    }
}

impl fmt::Display for Wakes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\nIn its last {WATCHED_ROUNDS} rounds:")?;
        for (woken, waker) in self.0.iter().take(SHOWN) {
            write!(
                f,
                "\n  the {} made at {} was woken by the {} made at {}",
                woken.kind, woken.made_at, waker.kind, waker.made_at
            )?;
        }
        match self.0.len().saturating_sub(SHOWN) {
            0 => Ok(()),
            more => write!(f, "\n  and {more} more"),
        }
    }
}

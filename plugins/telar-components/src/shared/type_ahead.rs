//! Type-ahead: the letters typed at a list or a tree, and the row they name.

use std::time::Duration;
use web_time::Instant;

use crate::shared::letters::{Letter, Likeness, letters};

/// Whether `c` was typed as a character: Ctrl or Meta makes it a command rather than a query, so Ctrl+S never walks to the first row starting with "s". Alt is left out: on many layouts it is how a character is typed.
pub(crate) fn is_typed(c: char) -> bool {
    let mods = telar::modifiers();
    !c.is_control() && !mods.is_ctrl && !mods.is_meta
}

/// How long a pause ends a query: past it the next character starts a fresh search, the same second every native list allows.
const TIMEOUT: Duration = Duration::from_millis(1000);

fn since(at: Instant) -> Duration {
    telar::event_time().saturating_duration_since(at)
}

/// The query typed so far and when it was last typed into.
#[derive(Default)]
pub(crate) struct TypeAhead {
    query: String,
    typed_at: Option<Instant>,
}

/// What one keystroke asks for, taken out of the [`TypeAhead`] so the rows can be read without holding it: reading a label can flush effects that reach the query again.
pub(crate) struct Needle {
    letters: Vec<Letter>,
    skip_current: bool,
}

impl TypeAhead {
    /// Whether a query is still running, which is what makes a space a character rather than a key.
    pub(crate) fn is_searching(&self) -> bool {
        !self.query.is_empty() && self.typed_at.is_some_and(|t| since(t) < TIMEOUT)
    }

    /// Appends `c`, starting a new query if the last keystroke has gone stale.
    ///
    /// A repeated character cycles: `d`, `d`, `d` walks the rows starting with *d* rather than searching for "ddd", which is the only way to reach the second of two rows sharing a first letter. A refined query holds still: `de` after `d` may keep the row `d` landed on, so only a one-character needle skips the current row.
    pub(crate) fn extend(&mut self, c: char) -> Needle {
        if self.typed_at.is_none_or(|t| since(t) >= TIMEOUT) {
            self.query.clear();
        }
        self.query.extend(c.to_lowercase());
        self.typed_at = Some(telar::event_time());
        let first = self.query.chars().next().unwrap_or(c);
        let repeated = self.query.chars().count() > 1 && self.query.chars().all(|q| q == first);
        let text = if repeated {
            first.to_string()
        } else {
            self.query.clone()
        };
        let skip_current = text.chars().count() == 1;
        Needle {
            letters: letters(&text),
            skip_current,
        }
    }
}

impl Needle {
    /// The first of `count` rows from `from`, once round, whose label starts with the query, whatever its case and its diacritics, or, where none does, with letters the language in force only counts as others, an "ñ" for an "n" in Spanish; `label_of` answers `None` for a row the cursor may not stop on.
    pub(crate) fn find(
        &self,
        from: Option<usize>,
        count: usize,
        label_of: impl Fn(usize) -> Option<String>,
    ) -> Option<usize> {
        let start = from.unwrap_or(0);
        let mut alike = None;
        for i in (0..count).map(|k| (start + k) % count) {
            if self.skip_current && Some(i) == from {
                continue;
            }
            match label_of(i).and_then(|label| self.starts(&letters(&label))) {
                Some(Likeness::Same) => return Some(i),
                Some(Likeness::Alike) => {
                    alike.get_or_insert(i);
                }
                None => {}
            }
        }
        alike
    }

    fn starts(&self, label: &[Letter]) -> Option<Likeness> {
        let label = label.get(..self.letters.len())?;
        self.letters
            .iter()
            .zip(label)
            .try_fold(Likeness::Same, |so_far, (typed, letter)| {
                match (typed.likeness(letter)?, so_far) {
                    (Likeness::Same, Likeness::Same) => Some(Likeness::Same),
                    (Likeness::Alike, _) | (_, Likeness::Alike) => Some(Likeness::Alike),
                }
            })
    }
}

#[cfg(test)]
#[path = "type_ahead.test.rs"]
mod tests;

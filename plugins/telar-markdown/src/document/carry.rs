//! Which block of a text read again each of its blocks was before, so that one that is still there keeps its id, and one that says the same is the same block to whoever holds it.

use std::ops::Range;
use std::rc::Rc;

use super::{Block, BlockKind, Blocks, Item, Row};

/// What changed between the text blocks were read from and the one they are read from now.
#[derive(Clone, Copy)]
pub(super) struct Change {
    /// How many bytes both start with alike.
    pub(super) before: usize,
    /// How many bytes both end with alike, past those.
    pub(super) after: usize,
    pub(super) was: usize,
    pub(super) now: usize,
}

impl Change {
    pub(super) fn between(was: &str, now: &str) -> Self {
        let before = match now.starts_with(was) {
            true => was.len(),
            false => alike(was.bytes(), now.bytes()),
        };
        let after = alike(
            was[was.floor_char_boundary(before)..].bytes().rev(),
            now.bytes().rev(),
        );
        Self {
            before: now.floor_char_boundary(before),
            after: after.min(now.len() - before),
            was: was.len(),
            now: now.len(),
        }
    }

    /// The same text of `length` bytes read again, for what else changed.
    pub(super) fn none(length: usize) -> Self {
        Self {
            before: length,
            after: 0,
            was: length,
            now: length,
        }
    }

    /// Where the byte at `now` was, for one after what changed.
    fn moved_from(&self, now: usize) -> Option<usize> {
        let from_end = self.now - now;
        (from_end <= self.after).then(|| self.was - from_end)
    }
}

fn alike(was: impl Iterator<Item = u8>, now: impl Iterator<Item = u8>) -> usize {
    was.zip(now).take_while(|(was, now)| was == now).count()
}

/// Something of a document that has an id.
trait Held {
    fn source(&self) -> &Range<usize>;
    fn is_same_kind(&self, other: &Self) -> bool;
    fn says_the_same(&self, other: &Self) -> bool;
}

impl Held for Rc<Block> {
    fn source(&self) -> &Range<usize> {
        &self.source
    }

    fn is_same_kind(&self, other: &Self) -> bool {
        std::mem::discriminant(&self.kind) == std::mem::discriminant(&other.kind)
    }

    fn says_the_same(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (
                BlockKind::Quote { alert, blocks },
                BlockKind::Quote {
                    alert: was_alert,
                    blocks: were,
                },
            ) => alert == was_alert && all_the_same(blocks, were),
            (
                BlockKind::Footnote { label, blocks },
                BlockKind::Footnote {
                    label: was_label,
                    blocks: were,
                },
            ) => label == was_label && all_the_same(blocks, were),
            (
                BlockKind::List {
                    first,
                    loose,
                    items,
                },
                BlockKind::List {
                    first: was_first,
                    loose: was_loose,
                    items: were,
                },
            ) => (first, loose) == (was_first, was_loose) && all_the_same(items, were),
            (
                BlockKind::Table {
                    columns,
                    head,
                    rows,
                },
                BlockKind::Table {
                    columns: were_columns,
                    head: was_head,
                    rows: were,
                },
            ) => (columns, head) == (were_columns, was_head) && all_the_same(rows, were),
            (now, was) => now == was,
        }
    }
}

impl Held for Item {
    fn source(&self) -> &Range<usize> {
        &self.source
    }

    fn is_same_kind(&self, _: &Self) -> bool {
        true
    }

    fn says_the_same(&self, other: &Self) -> bool {
        let checked = |item: &Self| item.task.as_ref().map(|task| task.checked);
        checked(self) == checked(other) && all_the_same(&self.blocks, &other.blocks)
    }
}

impl Held for Row {
    fn source(&self) -> &Range<usize> {
        &self.source
    }

    fn is_same_kind(&self, _: &Self) -> bool {
        true
    }

    fn says_the_same(&self, other: &Self) -> bool {
        self.cells == other.cells
    }
}

fn all_the_same<T: Held>(now: &[T], were: &[T]) -> bool {
    let mut both = now.iter().zip(were);
    now.len() == were.len() && both.all(|(now, was)| now.says_the_same(was))
}

/// For each of `now`, the one of `were` it was: the one of its kind that starts at the same byte, or for one past what changed the one that says the same as far from the end, else the one of its kind at the same place.
fn carried_from<'a, T: Held>(now: &[T], were: &'a [T], change: Change) -> Vec<Option<&'a T>> {
    let in_place = now.iter().zip(were).take_while(|(now, was)| {
        let start = now.source().start;
        start <= change.before && start == was.source().start && now.is_same_kind(was)
    });
    let mut from: Vec<Option<&T>> = in_place.map(|(_, was)| Some(was)).collect();
    if from.len() < now.len() {
        let rest = from.len()..;
        from.extend(matched(&now[rest.clone()], &were[rest], change));
    }
    from
}

/// The same for what is left where the first of `now` is no longer the first of `were`.
fn matched<'a, T: Held>(now: &[T], were: &'a [T], change: Change) -> Vec<Option<&'a T>> {
    let mut left = vec![true; were.len()];
    let mut from = vec![None; now.len()];
    let starting = |byte: usize| {
        let first = were.partition_point(|was| was.source().start < byte);
        first..first + were[first..].partition_point(|was| was.source().start == byte)
    };
    let mut give = |places: Vec<(usize, Range<usize>)>, matches: fn(&T, &T) -> bool| {
        for (at, places) in places {
            let mut places = places.filter(|&was| left[was] && matches(&now[at], &were[was]));
            if from[at].is_none()
                && let Some(was) = places.next()
            {
                drop(places);
                left[was] = false;
                from[at] = Some(&were[was]);
            }
        }
    };
    let start = |at: usize| now[at].source().start;
    let ats = 0..now.len();
    let unmoved = ats.clone().filter(|&at| start(at) <= change.before);
    give(
        unmoved.map(|at| (at, starting(start(at)))).collect(),
        T::is_same_kind,
    );
    let moved = ats.clone().filter_map(|at| {
        let was = change.moved_from(start(at))?;
        Some((at, starting(was)))
    });
    give(moved.collect(), T::says_the_same);
    give(
        ats.clone().map(|at| (at, starting(start(at)))).collect(),
        T::is_same_kind,
    );
    let beside = ats.filter(|&at| at < were.len());
    give(beside.map(|at| (at, at..at + 1)).collect(), T::is_same_kind);
    from
}

/// `now`, blocks just read, each with the id of the one of `were` it was, and in its place where nothing of it changed.
pub(super) fn carry(now: &[Rc<Block>], were: &[Rc<Block>], change: Change) -> Vec<Rc<Block>> {
    let from = carried_from(now, were, change);
    let both = now.iter().zip(from);
    both.map(|(now, was)| match was {
        Some(was) => carry_block(now, was, change),
        None => Rc::clone(now),
    })
    .collect()
}

fn carry_blocks(now: &Blocks, were: &Blocks, change: Change) -> Blocks {
    unless_same(carry(now, were, change).into(), were)
}

/// `were` where `now` is equal to it, so whoever holds it finds it the same without reading it.
fn unless_same<T: PartialEq + ?Sized>(now: Rc<T>, were: &Rc<T>) -> Rc<T> {
    match now == *were {
        true => Rc::clone(were),
        false => now,
    }
}

fn carry_block(now: &Rc<Block>, was: &Rc<Block>, change: Change) -> Rc<Block> {
    let kind = match (&now.kind, &was.kind) {
        (BlockKind::Quote { alert, blocks }, BlockKind::Quote { blocks: were, .. }) => {
            BlockKind::Quote {
                alert: *alert,
                blocks: carry_blocks(blocks, were, change),
            }
        }
        (BlockKind::Footnote { label, blocks }, BlockKind::Footnote { blocks: were, .. }) => {
            BlockKind::Footnote {
                label: label.clone(),
                blocks: carry_blocks(blocks, were, change),
            }
        }
        (
            BlockKind::List {
                first,
                loose,
                items,
            },
            BlockKind::List { items: were, .. },
        ) => {
            let from = carried_from(items, were, change);
            let items = items.iter().zip(from).map(|(now, was)| match was {
                Some(was) => Item {
                    id: was.id,
                    source: now.source.clone(),
                    task: now.task.clone(),
                    blocks: carry_blocks(&now.blocks, &was.blocks, change),
                },
                None => now.clone(),
            });
            BlockKind::List {
                first: *first,
                loose: *loose,
                items: unless_same(items.collect(), were),
            }
        }
        (
            BlockKind::Table {
                columns,
                head,
                rows,
            },
            BlockKind::Table { rows: were, .. },
        ) => {
            let from = carried_from(rows, were, change);
            let rows = rows.iter().zip(from).map(|(now, was)| match was {
                Some(was) => Row {
                    id: was.id,
                    source: now.source.clone(),
                    cells: unless_same(Rc::clone(&now.cells), &was.cells),
                },
                None => now.clone(),
            });
            BlockKind::Table {
                columns: Rc::clone(columns),
                head: Rc::clone(head),
                rows: unless_same(rows.collect(), were),
            }
        }
        (now, _) => now.clone(),
    };
    let carried = Block {
        id: was.id,
        source: now.source.clone(),
        settled: now.settled,
        kind,
    };
    unless_same(Rc::new(carried), was)
}

//! The rows of a [`table`](crate::table) gathered under what they hold in the columns it groups them by: which groups there are, in which order, and the rows of each.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use telar::{Memo, after_settle, memo, untrack};

use crate::collections::table::aggregate::Aggregate;
use crate::collections::table::content::{CellValue, Declared, TableLine};
use crate::collections::table::pipeline::{Lines, SortValue};
use crate::collections::table::table_state::{Table, TableSort};
use crate::shared::rows::RowKey;
use crate::strings;

/// Which group of a [`table`](crate::table)'s rows, by what its rows hold in each column they are grouped by, the outermost first: what its [`collapsed_groups`](crate::TableProps::collapsed_groups) names them by. What holds nothing, a blank text and a number that is none are one value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupPath<C>(Rc<[(C, CellValue)]>);

impl<C: RowKey> GroupPath<C> {
    /// The group of the rows that hold `value` in `column`, among those at the top. The value is given as their cells hold it: a cell that says `2001` and no [`value`](crate::CellProps::value) of its own holds the number, not the words.
    pub fn new(column: C, value: impl Into<CellValue>) -> Self {
        Self(Rc::new([(column, value.into().settled())]))
    }

    /// The group of the rows that hold `value` in `column`, inside this one.
    pub fn inside(&self, column: C, value: impl Into<CellValue>) -> Self {
        let last = (column, value.into().settled());
        Self(self.0.iter().cloned().chain([last]).collect())
    }

    /// Each column with what the group's rows hold in it, the outermost first.
    pub fn steps(&self) -> &[(C, CellValue)] {
        &self.0
    }
}

/// Rows of a table that stand together, in order.
pub(crate) type Gathered<K, C> = Rc<[Rc<TableLine<K, C>>]>;

/// The rows that hold one value in a column, and the groups they stand in, in turn.
pub(crate) struct Group<K: 'static, C: RowKey> {
    pub(crate) path: GroupPath<C>,
    value: CellValue,
    /// Every row in it, those in the groups inside it too, in the order they are shown.
    pub(crate) rows: Gathered<K, C>,
    /// The groups inside it, none where its rows stand right under it.
    pub(crate) inside: Vec<Rc<Group<K, C>>>,
}

/// The groups at the top of a table, `None` in one that groups nothing. Equal only to itself.
pub(crate) struct Groups<K: 'static, C: RowKey>(Option<Rc<[Rc<Group<K, C>>]>>);

impl<K, C: RowKey> Clone for Groups<K, C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K, C: RowKey> PartialEq for Groups<K, C> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(groups), Some(others)) => Rc::ptr_eq(groups, others),
            (None, None) => true,
            _ => false,
        }
    }
}

impl<K: RowKey, C: RowKey> Groups<K, C> {
    /// Those at the top, `None` where the table groups nothing.
    pub(crate) fn top(&self) -> Option<&[Rc<Group<K, C>>]> {
        self.0.as_deref()
    }

    /// The groups the row `holds` picks stands in, the outermost first.
    pub(crate) fn over(&self, holds: &dyn Fn(&TableLine<K, C>) -> bool) -> Vec<GroupPath<C>> {
        let mut over = Vec::new();
        let mut among = self.top().unwrap_or_default();
        while let Some(group) = among
            .iter()
            .find(|group| group.rows.iter().any(|row| holds(row)))
        {
            over.push(group.path.clone());
            among = &group.inside;
        }
        over
    }
}

/// How groups are put in order: by what each comes to in the columns the rows are sorted by.
struct Order<'a, K: RowKey, C: RowKey> {
    sort: &'a [TableSort<C>],
    /// What the columns shown come to, those that come to something.
    aggregates: HashMap<C, Aggregate>,
    listed: &'a Lines<K, C>,
}

impl<K: RowKey, C: RowKey> Order<'_, K, C> {
    /// `rows` gathered by each of `columns` in turn, inside `over`.
    fn gather(
        &self,
        rows: &[Rc<TableLine<K, C>>],
        places: &[usize],
        columns: &[C],
        over: Option<&GroupPath<C>>,
    ) -> Vec<Rc<Group<K, C>>> {
        let Some((column, rest)) = columns.split_first() else {
            return Vec::new();
        };
        let mut at: HashMap<CellValue, usize> = HashMap::new();
        // For each group, where the first of its rows was listed, which orders them while nothing else does.
        let mut held: Vec<(CellValue, usize, Vec<usize>)> = Vec::new();
        for (nth, row) in rows.iter().enumerate() {
            let value = row.held_in(column);
            let group = *at.entry(value).or_insert_with_key(|value| {
                held.push((value.clone(), usize::MAX, Vec::new()));
                held.len() - 1
            });
            held[group].1 = held[group].1.min(places[nth]);
            held[group].2.push(nth);
        }
        held.sort_by_key(|(_, first, _)| *first);
        let groups = held.into_iter().map(|(value, _, members)| {
            let path = match over {
                Some(over) => over.inside(column.clone(), value.clone()),
                None => GroupPath::new(column.clone(), value.clone()),
            };
            let of_it = Gathered::from_iter(members.iter().map(|&at| Rc::clone(&rows[at])));
            let places = Vec::from_iter(members.iter().map(|&at| places[at]));
            Group {
                inside: self.gather(&of_it, &places, rest, Some(&path)),
                path,
                value,
                rows: of_it,
            }
        });
        let by = Vec::from_iter(self.sort.iter().filter_map(
            |TableSort {
                 column: by,
                 direction,
             }| {
                match (by == column, self.aggregates.get(by)) {
                    (false, None) => None,
                    (true, _) => Some((None, *direction)),
                    (false, Some(aggregate)) => Some((Some((by, aggregate)), *direction)),
                }
            },
        ));
        let mut groups = Vec::from_iter(groups.map(|group| {
            let sorts_by = by.iter().map(|(of, _)| {
                SortValue::from(match of {
                    None => group.value.clone(),
                    Some((column, aggregate)) => {
                        aggregate.of(group.rows.iter().map(|row| row.held_in(column)))
                    }
                })
            });
            (Vec::from_iter(sorts_by), Rc::new(group))
        }));
        groups.sort_by(|(a, of_a), (b, of_b)| {
            let nothing = |group: &Group<K, C>| group.value == CellValue::Empty;
            let mut compared = by
                .iter()
                .zip(a.iter().zip(b))
                .map(|((_, direction), (a, b))| a.compare(b, *direction));
            nothing(of_a).cmp(&nothing(of_b)).then_with(|| {
                compared
                    .find(|order| order.is_ne())
                    .unwrap_or(Ordering::Equal)
            })
        });
        groups.into_iter().map(|(_, group)| group).collect()
    }

    /// Where each of `rows` was listed.
    fn places(&self, rows: &Lines<K, C>) -> Vec<usize> {
        match rows == self.listed {
            true => (0..rows.len()).collect(),
            false => rows
                .iter()
                .filter_map(|row| self.listed.position(&row.id))
                .collect(),
        }
    }
}

/// `columns` without those named again, which group nothing more.
fn named_once<C: RowKey>(columns: &[C]) -> Vec<C> {
    let mut named = Vec::with_capacity(columns.len());
    for column in columns {
        if !named.contains(column) {
            named.push(column.clone());
        }
    }
    named
}

impl<K: RowKey, C: RowKey> Table<K, C> {
    /// Whether the rows can be grouped by the column a header's menu was asked for on, followed.
    pub(crate) fn asked_groups(&self) -> bool {
        self.asked_column()
            .is_some_and(|column| column.is_groupable())
    }

    /// Whether the rows are grouped by the column a header's menu was asked for on, followed.
    pub(crate) fn groups_by_asked(&self) -> bool {
        let asked = self.asked_about.get();
        asked.is_some_and(|asked| self.grouped_by.with(|columns| columns.contains(&asked)))
    }

    /// Gathers the rows by the column a header's menu was asked for on too, inside the groups there are, or no longer by it, telling a reader which.
    pub(crate) fn group_by_asked(&self, groups: bool) {
        let Some(column) = untrack(|| self.asked_column()) else {
            return;
        };
        let mut columns = self.grouped_by.peek_with(|columns| named_once(columns));
        columns.retain(|other| *other != column.key);
        if groups {
            columns.push(column.key.clone());
        }
        let (label, level) = (untrack(|| column.label()), columns.len().to_string());
        let words = match groups {
            true => {
                strings::text_with(strings::GROUPED_BY, &[("label", &label), ("level", &level)])
            }
            false => strings::text_with(strings::NO_LONGER_GROUPED_BY, &[("label", &label)]),
        };
        let table = *self;
        // The first groups build the grid anew, which hands the keyboard on only once the closing menu has given it back.
        after_settle(move || {
            table.grouped_by.set(columns);
            table.said.update(|said| said.say(words));
        });
    }
}

/// The rows of `ordered` gathered by what they hold in each of `groups`, one inside another, in the order their first rows are listed or as `sort` puts what each group comes to; none while `groups` names no column.
pub(crate) fn grouped<K: RowKey, C: RowKey>(
    listed: Memo<Declared<K, C>>,
    ordered: Memo<Lines<K, C>>,
    groups: impl Fn() -> Vec<C> + 'static,
    sort: impl Fn() -> Vec<TableSort<C>> + 'static,
) -> Memo<Groups<K, C>> {
    let columns = memo(move || named_once(&groups()));
    memo(move || {
        columns.with(|columns| {
            if columns.is_empty() {
                return Groups(None);
            }
            listed.with(|listed| {
                let aggregates = listed
                    .columns
                    .iter()
                    .filter_map(|column| Some((column.key.clone(), column.aggregate.clone()?)));
                let order = Order {
                    sort: &sort(),
                    aggregates: aggregates.collect(),
                    listed: &listed.rows,
                };
                let rows = ordered.get();
                let places = order.places(&rows);
                Groups(Some(order.gather(&rows, &places, columns, None).into()))
            })
        })
    })
}

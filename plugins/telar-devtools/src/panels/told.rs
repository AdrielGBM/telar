//! What the state panel writes of a report: each value in words, its tables and its history as lines of one shape, and its values as trees.

use std::sync::Arc;
use std::time::Duration;

use telar::backend::{
    PanelBlock, PanelCell, PanelControl, PanelCourse, PanelData, PanelEntry, PanelHistory,
    PanelText, PanelTone,
};
use telar::{Align, Tone};
use telar_components::{CellValue, TreeNode};

use super::tree_menu::with_any;
use crate::state::{Kept, Opened, Panels};
use crate::strings::{
    self, BYTES_LEFT_OUT, DECIMAL_SEPARATOR, FLAG_OFF, FLAG_ON, LASTED, MILLISECONDS,
    PARTS_LEFT_OUT, ROWS_LEFT_OUT, SECONDS, WHAT, WHEN, WITH, WORK_FAILED, WORK_RUNNING,
    WORK_WARNED,
};

/// The narrowest a column that shares the width stands, under which a table scrolls sideways instead.
const NARROWEST_COLUMN: u32 = 80;
/// What is written for a value with no words, which a reader would otherwise hear no name for.
const NOTHING: &str = "–";
const WHEN_WIDTH: u32 = 72;
const LASTED_WIDTH: u32 = 124;

/// One value as it is written: its words, what it sorts by, and the color of a state.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Said {
    pub text: String,
    pub sort: CellValue,
    pub tone: Option<Tone>,
}

impl Said {
    fn words(text: String) -> Self {
        Self {
            sort: text.clone().into(),
            text,
            tone: None,
        }
    }

    /// What stands for a value that is not there.
    pub(crate) fn nothing() -> Self {
        Self {
            sort: CellValue::Empty,
            ..Self::words(NOTHING.to_owned())
        }
    }

    fn timed(text: String, time: Duration) -> Self {
        Self {
            text,
            sort: time.as_secs_f64().into(),
            tone: None,
        }
    }

    pub(crate) fn of(cell: &PanelCell) -> Self {
        match cell {
            PanelCell::Text(text) if text.shown.is_empty() => Self::nothing(),
            PanelCell::Text(text) => Self::words(told(text)),
            PanelCell::Number(number) => Self {
                text: number.to_string(),
                sort: (*number).into(),
                tone: None,
            },
            PanelCell::Lasted(time) => Self::timed(lasted(*time), *time),
            PanelCell::Flag(flag) => {
                Self::words(strings::text(if *flag { FLAG_ON } else { FLAG_OFF }))
            }
            PanelCell::State(name, tone) => Self {
                tone: Some(tone_of(*tone)),
                ..Self::words(name.clone())
            },
        }
    }

    /// How long what happened took, with how it went, or has been going on for.
    fn course(entry: &PanelEntry, elapsed: Duration) -> Self {
        let (time, how, tone) = match entry.course {
            PanelCourse::Moment => return Self::nothing(),
            PanelCourse::Running => (
                elapsed.saturating_sub(entry.at),
                Some(WORK_RUNNING),
                PanelTone::Info,
            ),
            PanelCourse::Ended { lasted, tone } => (lasted, outcome(tone), tone),
        };
        let time_text = lasted(time);
        Self {
            text: match how {
                Some(how) => format!("{time_text} · {}", strings::text(how)),
                None => time_text,
            },
            tone: Some(tone_of(tone)),
            ..Self::timed(String::new(), time)
        }
    }
}

/// A value and what it is called.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fact {
    pub label: String,
    pub value: Said,
}

impl Fact {
    fn new(label: String, value: Said) -> Self {
        Self { label, value }
    }
}

/// One line of a table, of a report's own or of its history: what choosing it opens, and a value a column.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub opens: Opened,
    pub cells: Vec<Said>,
}

impl Line {
    fn holds(&self, query: &str) -> bool {
        self.cells
            .iter()
            .any(|cell| cell.text.to_lowercase().contains(query))
    }
}

/// How wide a column is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Width {
    Shared,
    Fixed(u32),
}

/// One column of a table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Column {
    pub label: String,
    pub width: Width,
    /// Whether its cells sit at its end, as numbers do.
    pub at_end: bool,
    /// Whether its cells name their lines.
    pub heads_rows: bool,
}

impl Column {
    fn shared(label: String, at_end: bool) -> Self {
        Self {
            label,
            width: Width::Shared,
            at_end,
            heads_rows: false,
        }
    }

    fn of_width(label: &str, width: u32) -> Self {
        Self {
            label: strings::text(label),
            width: Width::Fixed(width),
            at_end: false,
            heads_rows: false,
        }
    }

    fn heading_rows(self) -> Self {
        Self {
            heads_rows: true,
            ..self
        }
    }
}

impl Column {
    /// Its width where it has one of its own.
    pub(crate) fn fixed(&self) -> Option<f32> {
        match self.width {
            Width::Shared => None,
            Width::Fixed(width) => Some(width as f32),
        }
    }

    pub(crate) fn align(&self) -> Align {
        match self.at_end {
            true => Align::End,
            false => Align::Start,
        }
    }
}

/// `columns` as they stand in `room`, which is none before the first layout: where those that share the width would be too narrow to read, each is given the least it reads at.
pub(crate) fn fitted(columns: Vec<Column>, room: f32) -> Vec<Column> {
    let least: u32 = columns
        .iter()
        .map(|column| match column.width {
            Width::Shared => NARROWEST_COLUMN,
            Width::Fixed(width) => width,
        })
        .sum();
    if room == 0.0 || least as f32 <= room {
        return columns;
    }
    let widened = columns.into_iter().map(|column| Column {
        width: match column.width {
            Width::Shared => Width::Fixed(NARROWEST_COLUMN),
            fixed => fixed,
        },
        ..column
    });
    widened.collect()
}

pub(crate) fn heading(block: &PanelBlock) -> String {
    match block {
        PanelBlock::Heading(text) => text.clone(),
        _ => String::new(),
    }
}

pub(crate) fn running_text(block: &PanelBlock) -> String {
    match block {
        PanelBlock::Text(text) => text.shown.clone(),
        _ => String::new(),
    }
}

pub(crate) fn facts(block: &PanelBlock) -> Vec<Fact> {
    let PanelBlock::Facts(facts) = block else {
        return Vec::new();
    };
    let facts = facts.iter();
    facts
        .map(|fact| Fact::new(fact.label.clone(), Said::of(&fact.value)))
        .collect()
}

pub(crate) fn controls(block: &PanelBlock) -> Vec<PanelControl> {
    match block {
        PanelBlock::Controls(controls) => controls.clone(),
        _ => Vec::new(),
    }
}

/// What says how much of a part was too much to be told, `None` where all of it is.
pub(crate) fn left_out(block: &PanelBlock) -> Option<String> {
    let (key, count) = match block {
        PanelBlock::Text(text) => (BYTES_LEFT_OUT, text.omitted),
        PanelBlock::Data(data) => (PARTS_LEFT_OUT, data.omitted),
        PanelBlock::Table(table) => (ROWS_LEFT_OUT, table.omitted),
        _ => return None,
    };
    (count > 0).then(|| strings::text_with(key, &count.to_string()))
}

/// A table's columns, those of numbers with them at their end.
pub(crate) fn table_columns(block: &PanelBlock) -> Vec<Column> {
    let PanelBlock::Table(table) = block else {
        return Vec::new();
    };
    let counts = |at: usize| {
        let mut cells = table.rows.iter().filter_map(|row| row.cells.get(at));
        matches!(
            cells.next(),
            Some(PanelCell::Number(_) | PanelCell::Lasted(_))
        )
    };
    let headers = table.headers.iter().enumerate();
    headers
        .map(|(at, label)| {
            let column = Column::shared(label.clone(), counts(at));
            match at {
                0 => column.heading_rows(),
                _ => column,
            }
        })
        .collect()
}

pub(crate) fn table_lines(block: &PanelBlock) -> Vec<Line> {
    let PanelBlock::Table(table) = block else {
        return Vec::new();
    };
    let rows = table.rows.iter();
    rows.map(|row| Line {
        opens: Opened::Row(row.key.clone()),
        cells: row.cells.iter().map(Said::of).collect(),
    })
    .collect()
}

/// The columns of what happened, with one for how long it took only where some of it took any time.
pub(crate) fn history_columns(panels: Panels) -> Vec<Column> {
    let took_time = panels.history.with(|history| {
        let mut entries = history.entries.iter();
        entries.any(|entry| entry.course != PanelCourse::Moment)
    });
    let lasted = took_time.then(|| Column::of_width(LASTED, LASTED_WIDTH));
    [
        Column::of_width(WHEN, WHEN_WIDTH),
        Column::shared(strings::text(WHAT), false).heading_rows(),
    ]
    .into_iter()
    .chain(lasted)
    .collect()
}

/// What happened, newest first, all of it or what is about one row. Only while some of it is still running does it follow the time.
pub(crate) fn history_lines(panels: Panels, about: Option<&str>) -> Vec<Line> {
    let history = panels.history.get();
    let entries = history.entries.iter().enumerate().rev();
    entries
        .filter(|(_, entry)| about.is_none() || entry.about.as_deref() == about)
        .map(|(at, entry)| Line {
            opens: Opened::Entry(history.dropped + at),
            cells: vec![
                Said::timed(clock(entry.at), entry.at),
                Said::words(what(entry)),
                course(panels, entry),
            ],
        })
        .collect()
}

fn course(panels: Panels, entry: &PanelEntry) -> Said {
    let elapsed = match entry.course {
        PanelCourse::Running => panels.elapsed.get(),
        _ => Duration::ZERO,
    };
    Said::course(entry, elapsed)
}

fn what(entry: &PanelEntry) -> String {
    match &entry.with {
        Some(with) => format!("{} · {with}", entry.what),
        None => entry.what.clone(),
    }
}

/// The lines that hold what is searched for, whatever its case.
pub(crate) fn found(lines: Vec<Line>, search: &str) -> Vec<Line> {
    let query = search.trim().to_lowercase();
    if query.is_empty() {
        return lines;
    }
    lines
        .into_iter()
        .filter(|line| line.holds(&query))
        .collect()
}

/// What the open row holds whole: its cells under their headers and its controls, `None` while it is in no table.
pub(crate) fn open_row(
    blocks: &[Kept<PanelBlock>],
    key: &str,
) -> Option<(Vec<Fact>, Vec<PanelControl>)> {
    let tables = blocks.iter().filter_map(|block| match &**block {
        PanelBlock::Table(table) => Some(table),
        _ => None,
    });
    tables.into_iter().find_map(|table| {
        let row = table.rows.iter().find(|row| row.key == key)?;
        let cells = table.headers.iter().zip(&row.cells);
        let facts = cells.map(|(label, cell)| Fact::new(label.clone(), Said::of(cell)));
        Some((facts.collect(), row.controls.clone()))
    })
}

/// The `nth` thing that happened, `None` once it is let go of.
pub(crate) fn entry(history: &PanelHistory, nth: usize) -> Option<PanelEntry> {
    let at = nth.checked_sub(history.dropped)?;
    history.entries.get(at).cloned()
}

pub(crate) fn entry_facts(panels: Panels, entry: &PanelEntry) -> Vec<Fact> {
    let fact = |label, value| Fact::new(strings::text(label), value);
    let mut facts = vec![fact(WHAT, Said::words(entry.what.clone()))];
    if let Some(with) = &entry.with {
        facts.push(fact(WITH, Said::words(with.clone())));
    }
    facts.push(fact(WHEN, Said::timed(clock(entry.at), entry.at)));
    if entry.course != PanelCourse::Moment {
        facts.push(fact(LASTED, course(panels, entry)));
    }
    facts
}

/// What a part of a report is, which its place among those of its kind tells from the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Heading,
    Facts,
    Text,
    Data,
    Table,
    Controls,
}

impl Kind {
    fn of(block: &PanelBlock) -> Self {
        match block {
            PanelBlock::Heading(_) => Self::Heading,
            PanelBlock::Facts(_) => Self::Facts,
            PanelBlock::Text(_) => Self::Text,
            PanelBlock::Data(_) => Self::Data,
            PanelBlock::Table(_) => Self::Table,
            PanelBlock::Controls(_) => Self::Controls,
        }
    }
}

/// A part of a report where it stands: the one drawn for it stays while there are as many of its kind before it.
#[derive(Clone, PartialEq)]
pub(crate) struct Part {
    pub kind: Kind,
    pub nth: usize,
    pub block: Kept<PanelBlock>,
    /// The heading it stands under.
    pub under: Option<String>,
}

pub(crate) fn parts(blocks: &[Kept<PanelBlock>]) -> Vec<Part> {
    let mut under = None;
    let mut parts: Vec<Part> = Vec::with_capacity(blocks.len());
    for block in blocks {
        let kind = Kind::of(block);
        if let PanelBlock::Heading(text) = &**block {
            under = Some(text.clone());
        }
        parts.push(Part {
            kind,
            nth: parts.iter().filter(|part| part.kind == kind).count(),
            block: block.clone(),
            under: under.clone(),
        });
    }
    parts
}

/// A value's parts nested by depth, each named by the way to it, so one stays open while others come and go around it.
pub(crate) fn tree_items(block: &PanelBlock) -> Vec<TreeNode<Arc<str>>> {
    let PanelBlock::Data(data) = block else {
        return Vec::new();
    };
    level(data, &mut 0, 0, "")
}

fn level(data: &PanelData, at: &mut usize, depth: usize, way: &str) -> Vec<TreeNode<Arc<str>>> {
    let mut siblings = Vec::new();
    while let Some(node) = data.nodes.get(*at).filter(|node| node.depth == depth) {
        *at += 1;
        let name = match depth {
            0 => &data.label,
            _ => &node.name,
        };
        let id = format!("{way}/{}.{name}", siblings.len());
        let children = level(data, at, depth + 1, &id);
        let value = told(&node.value);
        let label = match value.is_empty() {
            true => name.clone(),
            false => format!("{name}: {value}"),
        };
        siblings.push(with_any(TreeNode::new(Arc::from(id), label), children));
    }
    siblings
}

pub(crate) fn tone_of(tone: PanelTone) -> Tone {
    match tone {
        PanelTone::Neutral => Tone::Neutral,
        PanelTone::Info => Tone::Info,
        PanelTone::Success => Tone::Success,
        PanelTone::Warning => Tone::Warning,
        PanelTone::Danger => Tone::Danger,
    }
}

/// The word for an ending that color alone would tell from one that went well.
fn outcome(tone: PanelTone) -> Option<&'static str> {
    match tone {
        PanelTone::Neutral | PanelTone::Info | PanelTone::Success => None,
        PanelTone::Warning => Some(WORK_WARNED),
        PanelTone::Danger => Some(WORK_FAILED),
    }
}

fn told(text: &PanelText) -> String {
    match text.omitted {
        0 => text.shown.clone(),
        _ => format!("{}…", text.shown),
    }
}

/// How long something took, in the unit it reads best in.
fn lasted(time: Duration) -> String {
    match time.as_millis() {
        millis @ 0..1_000 => strings::text_with(MILLISECONDS, &millis.to_string()),
        1_000..60_000 => strings::text_with(SECONDS, &strings::tenths(time.as_secs_f64())),
        _ => minutes(time.as_secs()),
    }
}

/// When something happened, counted from when the panels began to be kept.
fn clock(at: Duration) -> String {
    format!(
        "{}{}{}",
        minutes(at.as_secs()),
        strings::text(DECIMAL_SEPARATOR),
        at.subsec_millis() / 100
    )
}

fn minutes(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

#[cfg(test)]
#[path = "told.test.rs"]
mod tests;

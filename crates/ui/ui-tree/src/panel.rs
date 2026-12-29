//! What a devtools panel of an application's or a plugin's own is told in: neutral blocks, filled where the state lives and drawn by whoever shows them.
//!
//! A panel is asked for rather than pushed: [`PanelAsk`] names the one shown and the row open in it, and [`PanelAnswer`] is how things stand then. All of it is plain data, so it reads the same in this process and across a hot-reload boundary; a control crosses as the number of the act the application kept for it.

use std::time::Duration;

/// How many bytes of a text are kept.
const MAX_TEXT: usize = 64 * 1024;

/// Which panel, among those registered: the same one for the same type and number, across a rebuild of the application too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelKey {
    /// The panel's type, as a hash of its name.
    pub kind: u64,
    /// Which of the panels of that type.
    pub nth: u32,
}

/// What whoever shows the panels wants to know.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanelAsk {
    /// The panel to describe, `None` for only the list of them.
    pub shown: Option<PanelKey>,
    /// The key of the row of that panel to open to its detail.
    pub open_row: Option<String>,
}

/// The panels there are, and the one asked for as it stands now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelAnswer {
    /// Every panel registered, in the order they were.
    pub panels: Vec<PanelInfo>,
    /// The panel asked for, `None` when none was or it is gone.
    pub shown: Option<PanelReport>,
    /// How long the panels have been kept, which the times of a history count on: what work still running is aged by. Beside the report rather than in it, so one nothing changed in compares equal.
    pub elapsed: Duration,
}

/// One panel, as a list of them shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelInfo {
    /// Which it is.
    pub key: PanelKey,
    /// What it is called.
    pub title: String,
}

/// What one panel says.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelReport {
    /// Which it is.
    pub key: PanelKey,
    /// Its state, in the order it was described.
    pub blocks: Vec<PanelBlock>,
    /// The row open, `None` when none was asked for, or it is gone, or it opens to nothing.
    pub detail: Option<PanelDetail>,
    /// What happened in it.
    pub history: PanelHistory,
}

/// What an open row shows.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelDetail {
    /// The row's key.
    pub row: String,
    /// What it opens to.
    pub blocks: Vec<PanelBlock>,
}

/// One part of a panel. The order they stand in is all that ties them: a heading starts what comes after it.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelBlock {
    /// What the blocks up to the next heading are about.
    Heading(String),
    /// Named values, one a line.
    Facts(Vec<PanelFact>),
    /// Running text, as an error is.
    Text(PanelText),
    /// A value folded into the parts it is made of.
    Data(PanelData),
    /// Rows of cells.
    Table(PanelTable),
    /// What can be done from here.
    Controls(Vec<PanelControl>),
}

/// A value and what it is called.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelFact {
    /// What it is called.
    pub label: String,
    /// The value.
    pub value: PanelCell,
}

/// Text that may have been cut short.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanelText {
    /// The text, or as much of its start as is kept.
    pub shown: String,
    /// How many bytes of it were left out.
    pub omitted: usize,
}

impl PanelText {
    /// Where to cut `text`: at the last character that ends within what is kept.
    fn end_of(text: &str) -> usize {
        text.floor_char_boundary(MAX_TEXT)
    }
}

impl From<String> for PanelText {
    fn from(mut text: String) -> Self {
        let whole = text.len();
        text.truncate(Self::end_of(&text));
        Self {
            omitted: whole - text.len(),
            shown: text,
        }
    }
}

impl From<&str> for PanelText {
    fn from(text: &str) -> Self {
        let shown = &text[..Self::end_of(text)];
        Self {
            shown: shown.to_owned(),
            omitted: text.len() - shown.len(),
        }
    }
}

/// A value of the application's own, as the parts it is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelData {
    /// What the value is called.
    pub label: String,
    /// Its parts, each before those inside it.
    pub nodes: Vec<PanelNode>,
    /// How many parts were left out.
    pub omitted: usize,
}

/// One part of a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelNode {
    /// How many parts it is inside of.
    pub depth: usize,
    /// Its field, its key or its place in the part it is in; empty for the whole value.
    pub name: String,
    /// The value, or for one made of parts what it is: `Settings`, `[3]`.
    pub value: PanelText,
}

/// Rows under a row of headers.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelTable {
    /// What each column holds.
    pub headers: Vec<String>,
    /// The rows, each with a cell a header.
    pub rows: Vec<PanelRow>,
    /// How many rows were left out.
    pub omitted: usize,
}

/// One row of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelRow {
    /// What tells it from every other row of the panel, whatever its place.
    pub key: String,
    /// What it says under each header.
    pub cells: Vec<PanelCell>,
    /// What can be done to it.
    pub controls: Vec<PanelControl>,
    /// Whether it opens to a detail.
    pub opens: bool,
}

/// One value, kept as what it is so a table can align and sort it.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelCell {
    /// Words.
    Text(PanelText),
    /// A number, exact up to 2^53: an identifier is words.
    Number(f64),
    /// How long something took, or has been.
    Lasted(Duration),
    /// Yes or no.
    Flag(bool),
    /// A state by its name, and what that state means.
    State(String, PanelTone),
}

impl PanelCell {
    /// A state by its name, colored for what it means.
    pub fn state(name: impl Into<String>, tone: PanelTone) -> Self {
        Self::State(name.into(), tone)
    }
}

impl From<String> for PanelCell {
    fn from(text: String) -> Self {
        Self::Text(text.into())
    }
}

impl From<&str> for PanelCell {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<bool> for PanelCell {
    fn from(flag: bool) -> Self {
        Self::Flag(flag)
    }
}

impl From<Duration> for PanelCell {
    fn from(time: Duration) -> Self {
        Self::Lasted(time)
    }
}

macro_rules! number_cells {
    ($($number:ty),+) => {
        $(impl From<$number> for PanelCell {
            fn from(number: $number) -> Self {
                Self::Number(number as f64)
            }
        })+
    };
}

number_cells!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64);

/// What a state, an ending or a control means, for whoever draws it to color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PanelTone {
    /// Nothing in particular.
    #[default]
    Neutral,
    /// Worth knowing.
    Info,
    /// As it should be.
    Success,
    /// Worth a look.
    Warning,
    /// Wrong, or not to be undone.
    Danger,
}

/// Something that can be done from a panel. Its act stays with the application, under the number `action` holds until the panel is read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelControl {
    /// Does something once a press.
    Button {
        /// The number of what a press does.
        action: u32,
        /// What it does, in words.
        label: String,
        /// What doing it means.
        tone: PanelTone,
        /// Whether it cannot be pressed now.
        disabled: bool,
    },
    /// Holds a condition on or off.
    Switch {
        /// The number of what turning it over does.
        action: u32,
        /// What is held, in words.
        label: String,
        /// Whether it is held now.
        on: bool,
    },
}

/// What happened in a panel, the oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanelHistory {
    /// What happened.
    pub entries: Vec<PanelEntry>,
    /// How many older ones were let go of to keep these.
    pub dropped: usize,
}

/// One thing that happened, or is happening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelEntry {
    /// What it was.
    pub what: String,
    /// What it was done with or to, in words.
    pub with: Option<String>,
    /// The key of the row it is about.
    pub about: Option<String>,
    /// When, counted from when the panels began to be kept.
    pub at: Duration,
    /// Whether it took time, and how it ended.
    pub course: PanelCourse,
}

/// How something that happened ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelCourse {
    /// It took no time.
    Moment,
    /// It has not ended.
    Running,
    /// It ended.
    Ended {
        /// How long it took.
        lasted: Duration,
        /// How it went.
        tone: PanelTone,
    },
}

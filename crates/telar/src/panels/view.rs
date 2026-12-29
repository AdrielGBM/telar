//! What a panel fills to say how it stands: [`View`] and the tables, rows and buttons in it.

use std::fmt::Display;

use serde::Serialize;
use ui_tree::{
    PanelBlock, PanelCell, PanelControl, PanelDetail, PanelFact, PanelRow, PanelTable, PanelText,
    PanelTone,
};

use super::value;

/// How many rows of a table are kept.
const MAX_ROWS: usize = 2_000;

/// What a press of a control does.
pub(super) type Act = Box<dyn Fn()>;

/// What a panel says, one part after another. A [`heading`](Self::heading) starts a part, facts and controls written one after another stand together, and the rest stands alone.
pub struct View {
    pub(super) blocks: Vec<PanelBlock>,
    pub(super) acts: Vec<Act>,
    pub(super) detail: Option<PanelDetail>,
    open_row: Option<String>,
    /// Whether a row in it can open, as one in a detail cannot.
    opens_rows: bool,
}

impl View {
    pub(super) fn new(open_row: Option<String>) -> Self {
        Self {
            blocks: Vec::new(),
            acts: Vec::new(),
            detail: None,
            open_row,
            opens_rows: true,
        }
    }

    /// Starts a part of the panel, up to the next heading.
    pub fn heading(&mut self, text: impl Into<String>) {
        self.blocks.push(PanelBlock::Heading(text.into()));
    }

    /// One value and what it is called.
    pub fn fact(&mut self, label: impl Into<String>, value: impl Into<PanelCell>) {
        let fact = PanelFact {
            label: label.into(),
            value: value.into(),
        };
        match self.blocks.last_mut() {
            Some(PanelBlock::Facts(facts)) => facts.push(fact),
            _ => self.blocks.push(PanelBlock::Facts(vec![fact])),
        }
    }

    /// Running text: an error, or what there is only a `Debug` of. Of a text longer than 64 KiB its start is kept, and how much is left out is said.
    pub fn text(&mut self, text: impl Into<PanelText>) {
        self.blocks.push(PanelBlock::Text(text.into()));
    }

    /// A value folded into its fields, its items and their own. Of one with more than 2,000 parts the first are kept, and how many are left out is said.
    pub fn data(&mut self, label: impl Into<String>, value: &(impl Serialize + ?Sized)) {
        let data = value::folded(label.into(), value);
        self.blocks.push(PanelBlock::Data(data));
    }

    /// Rows under `headers`, each written by `fill` with as many cells as there are headers, the first of them what the row is called. Of more than 2,000 rows the first are kept, and how many are left out is said.
    pub fn table<const COLUMNS: usize>(
        &mut self,
        headers: [&str; COLUMNS],
        fill: impl FnOnce(&mut Rows<'_, COLUMNS>),
    ) {
        let mut rows = Rows {
            table: PanelTable {
                headers: headers.map(str::to_owned).into(),
                rows: Vec::new(),
                omitted: 0,
            },
            view: self,
        };
        fill(&mut rows);
        let table = rows.table;
        self.blocks.push(PanelBlock::Table(table));
    }

    /// Something a press does, in the surface the panel is registered on, as one batch.
    pub fn button(
        &mut self,
        label: impl Into<String>,
        on_press: impl Fn() + 'static,
    ) -> Button<'_> {
        let control = button(self.act(on_press), label.into());
        Button::last_of(Some(added(self.controls(), control)))
    }

    /// A condition that is `on` now and that turning the switch over hands the other state of to `on_toggle`: offline, paused.
    pub fn switch(
        &mut self,
        label: impl Into<String>,
        on: bool,
        on_toggle: impl Fn(bool) + 'static,
    ) {
        let control = switch(self.act(move || on_toggle(!on)), label.into(), on);
        self.controls().push(control);
    }

    fn act(&mut self, act: impl Fn() + 'static) -> u32 {
        self.acts.push(Box::new(act));
        u32::try_from(self.acts.len() - 1).expect("fewer controls than a u32 counts")
    }

    fn controls(&mut self) -> &mut Vec<PanelControl> {
        if !matches!(self.blocks.last(), Some(PanelBlock::Controls(_))) {
            self.blocks.push(PanelBlock::Controls(Vec::new()));
        }
        match self.blocks.last_mut() {
            Some(PanelBlock::Controls(controls)) => controls,
            _ => unreachable!("the last block is one of controls"),
        }
    }

    fn is_open(&self, key: &str) -> bool {
        self.open_row.as_deref() == Some(key)
    }

    /// Fills the detail of the open row, whose controls are numbered on from the panel's own.
    fn open(&mut self, row: String, fill: impl FnOnce(&mut View)) {
        let mut inside = View {
            acts: std::mem::take(&mut self.acts),
            opens_rows: false,
            ..View::new(None)
        };
        fill(&mut inside);
        self.acts = inside.acts;
        self.detail = Some(PanelDetail {
            row,
            blocks: inside.blocks,
        });
    }
}

/// The rows of a [`View::table`] of `COLUMNS` columns.
pub struct Rows<'a, const COLUMNS: usize> {
    view: &'a mut View,
    table: PanelTable,
}

impl<const COLUMNS: usize> Rows<'_, COLUMNS> {
    /// A row, with a cell a header. Its `key` tells it from every other row of the panel, whichever table it is in, and stays its own wherever it moves to: the row a person opened stays open by it.
    pub fn row(&mut self, key: impl Display, cells: [PanelCell; COLUMNS]) -> Row<'_> {
        let key = key.to_string();
        let shown = if self.table.rows.len() < MAX_ROWS {
            let row = PanelRow {
                key: key.clone(),
                cells: cells.into(),
                controls: Vec::new(),
                opens: false,
            };
            Some(added(&mut self.table.rows, row))
        } else {
            self.table.omitted += 1;
            None
        };
        Row {
            view: self.view,
            key,
            shown,
        }
    }
}

/// One row of a [`View::table`], for what can be done to it and what it opens to.
pub struct Row<'a> {
    view: &'a mut View,
    key: String,
    /// `None` for one past what the table keeps, which has nothing to press.
    shown: Option<&'a mut PanelRow>,
}

impl Row<'_> {
    /// Something a press does to this row, as [`View::button`] does it.
    pub fn button(
        &mut self,
        label: impl Into<String>,
        on_press: impl Fn() + 'static,
    ) -> Button<'_> {
        let control = self.shown.as_deref_mut().map(|row| {
            let control = button(self.view.act(on_press), label.into());
            added(&mut row.controls, control)
        });
        Button::last_of(control)
    }

    /// A condition of this row's, as [`View::switch`] holds it.
    pub fn switch(
        &mut self,
        label: impl Into<String>,
        on: bool,
        on_toggle: impl Fn(bool) + 'static,
    ) {
        if let Some(row) = self.shown.as_deref_mut() {
            let act = self.view.act(move || on_toggle(!on));
            row.controls.push(switch(act, label.into(), on));
        }
    }

    /// What the row opens to, which `fill` says only while it is open: what is large, or slow to work out, costs nothing until it is looked at. A row in it opens to nothing itself.
    pub fn detail(self, fill: impl FnOnce(&mut View)) {
        if let Some(row) = self.shown {
            row.opens = self.view.opens_rows;
        }
        if self.view.is_open(&self.key) {
            self.view.open(self.key, fill);
        }
    }
}

/// A button just written, for saying more of it.
pub struct Button<'a> {
    said: Option<(&'a mut PanelTone, &'a mut bool)>,
}

impl<'a> Button<'a> {
    fn last_of(control: Option<&'a mut PanelControl>) -> Self {
        let said = control.and_then(|control| match control {
            PanelControl::Button { tone, disabled, .. } => Some((tone, disabled)),
            PanelControl::Switch { .. } => None,
        });
        Self { said }
    }

    /// What doing it means: [`PanelTone::Danger`] for what cannot be undone.
    pub fn tone(mut self, tone: PanelTone) -> Self {
        if let Some((said, _)) = &mut self.said {
            **said = tone;
        }
        self
    }

    /// Whether it cannot be pressed now, for one that is shown all the same.
    pub fn disabled(mut self, disabled: bool) -> Self {
        if let Some((_, said)) = &mut self.said {
            **said = disabled;
        }
        self
    }
}

fn button(action: u32, label: String) -> PanelControl {
    PanelControl::Button {
        action,
        label,
        tone: PanelTone::default(),
        disabled: false,
    }
}

fn switch(action: u32, label: String, on: bool) -> PanelControl {
    PanelControl::Switch { action, label, on }
}

fn added<T>(items: &mut Vec<T>, item: T) -> &mut T {
    items.push(item);
    items.last_mut().expect("an item was just added")
}

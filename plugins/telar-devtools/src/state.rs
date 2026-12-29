//! What the state panel shows, the panels a plugin or the application registered through [`telar::panels`], and the one model both tools keep it in.
//!
//! A [`Panels`] is asked what it wants to know with [`Panels::ask`] and handed the answer with [`Panels::show`], which is how the overlay fills it from what the runner reads; [`Panels::follow`] does both from a [`PanelSource`], a canvas a workshop shows ([`CanvasPanels`]) among them.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use std::time::Duration;

use telar::backend::{
    PanelActions, PanelAnswer, PanelAsk, PanelBlock, PanelHistory, PanelInfo, PanelKey,
    SurfaceHandle, read_panels_in,
};
use telar::{RelayoutHook, RwSignal, SurfaceCanvas, effect, on_relayout, signal, untrack};

/// Somewhere panels are registered that can be read, and whose controls can be pressed.
pub trait PanelSource {
    /// The panels as they stand, and the one `ask` names described; `None` where they cannot be read, which the panel says.
    fn read(&self, ask: &PanelAsk) -> Option<PanelAnswer>;

    /// Does what the control numbered `action` does, in the panel last [`read`](Self::read).
    fn press(&self, action: u32);
}

/// The panels registered on one canvas and on the surfaces inside it, none of its neighbors'. Keeps the canvas no longer than its own holder does.
pub struct CanvasPanels {
    surface: SurfaceHandle,
    actions: RefCell<PanelActions>,
}

impl CanvasPanels {
    /// The panels of `canvas`.
    pub fn of(canvas: &SurfaceCanvas) -> Self {
        Self {
            surface: canvas.surface().handle(),
            actions: RefCell::default(),
        }
    }
}

impl PanelSource for CanvasPanels {
    fn read(&self, ask: &PanelAsk) -> Option<PanelAnswer> {
        let read = read_panels_in(self.surface, ask);
        self.actions.replace(read.actions);
        Some(read.answer)
    }

    fn press(&self, action: u32) {
        let actions = self.actions.take();
        actions.run(action);
        self.actions.replace(actions);
    }
}

/// A part of what was read, equal only to itself: [`Panels::show`] keeps the one it has while a reading says the same, so whoever draws it compares no rows.
#[derive(Debug)]
pub(crate) struct Kept<T>(Rc<T>);

impl<T> Kept<T> {
    pub(crate) fn new(value: T) -> Self {
        Self(Rc::new(value))
    }
}

impl<T> Clone for Kept<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> PartialEq for Kept<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> Deref for Kept<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

/// How the last ask went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// Nothing has been answered since the panels were asked for or let go of, so no control in them can be pressed.
    Unread,
    Unreadable,
    Read,
}

/// What the open row of the panel shown says, with the row it is of.
#[derive(Clone, PartialEq)]
pub(crate) struct RowDetail {
    pub row: String,
    pub blocks: Vec<Kept<PanelBlock>>,
}

/// The panels a plugin or the application registered, the one a person chose among them and what they opened and searched for in it, as signals owned by the tree the panel is built in. A cheap `Copy` handle.
#[derive(Clone, Copy)]
pub struct Panels {
    standing: RwSignal<Standing>,
    listed: RwSignal<Vec<PanelInfo>>,
    pub(crate) chosen: RwSignal<Option<PanelKey>>,
    /// What the panel chosen was last called, kept while it is not running.
    title: RwSignal<String>,
    /// Whether the choice is this source's own, and so stands when its panel goes.
    settled: RwSignal<bool>,
    pub(crate) blocks: RwSignal<Vec<Kept<PanelBlock>>>,
    pub(crate) detail: RwSignal<Option<RowDetail>>,
    pub(crate) history: RwSignal<Kept<PanelHistory>>,
    pub(crate) elapsed: RwSignal<Duration>,
    /// The key of the row open in the panel chosen.
    pub(crate) open_row: RwSignal<Option<String>>,
    pressed: RwSignal<Option<u32>>,
    /// How many state panels are mounted: panels are read only while one is.
    pub(crate) mounted: RwSignal<u32>,
}

impl Panels {
    /// A handle that has read nothing yet, with no panel chosen: the first one read is.
    pub fn new() -> Self {
        Self {
            standing: signal(Standing::Unread),
            listed: signal(Vec::new()),
            chosen: signal(None),
            title: signal(String::new()),
            settled: signal(false),
            blocks: signal(Vec::new()),
            detail: signal(None),
            history: signal(Kept::new(PanelHistory::default())),
            elapsed: signal(Duration::ZERO),
            open_row: signal(None),
            pressed: signal(None),
            mounted: signal(0),
        }
    }

    /// What to read for the panel to show, following nothing: the panel chosen, open at the row chosen in it. `None` while no state panel is mounted, when there is no need to read anything.
    pub fn ask(&self) -> Option<PanelAsk> {
        (self.mounted.peek() > 0).then(|| PanelAsk {
            shown: self.chosen.peek(),
            open_row: self.open_row.peek(),
        })
    }

    /// Shows what was read for an [`ask`](Self::ask), `None` where panels cannot be read. Only what differs from the last answer reaches the panel, so a row that says what it said keeps its place and its focus.
    ///
    /// The panel chosen stays so when it is not in the answer, to come back by itself.
    pub fn show(&self, answer: Option<PanelAnswer>) {
        telar::batch(|| {
            let Some(answer) = answer else {
                self.standing.set_if_changed(Standing::Unreadable);
                return;
            };
            self.standing.set_if_changed(Standing::Read);
            self.settle_on_one_of(&answer.panels);
            self.listed.set_if_changed(answer.panels);
            self.elapsed.set_if_changed(answer.elapsed);
            let Some(report) = answer
                .shown
                .filter(|shown| Some(shown.key) == self.chosen.peek())
            else {
                return;
            };
            let blocks = self.blocks.peek_with(|kept| merged(kept, report.blocks));
            self.blocks.set_if_changed(blocks);
            let detail = report.detail.map(|detail| RowDetail {
                blocks: self.detail.peek_with(|kept| {
                    let kept = kept.as_ref().filter(|kept| kept.row == detail.row);
                    merged(kept.map_or(&[], |kept| &kept.blocks), detail.blocks)
                }),
                row: detail.row,
            });
            self.detail.set_if_changed(detail);
            if self.history.peek_with(|kept| **kept != report.history) {
                self.history.set(Kept::new(report.history));
            }
        });
    }

    /// The number of the control a person pressed since this was last called, for whoever reads the panels to run, once.
    pub fn take_pressed(&self) -> Option<u32> {
        let pressed = self.pressed.peek();
        self.pressed.set_if_changed(None);
        pressed
    }

    /// Runs in `source` the control pressed since the last refresh, and reads it again. Reads nothing while no state panel is mounted.
    pub fn refresh(&self, source: &dyn PanelSource) {
        if let Some(action) = self.take_pressed() {
            source.press(action);
        }
        while let Some(ask) = self.ask() {
            self.show(source.read(&ask));
            if self.ask().as_ref() == Some(&ask) {
                return;
            }
        }
    }

    /// Keeps reading `source` for as long as the returned hook lives: after every layout pass of the tree this is called in, and at once after a control or a change of what is asked.
    ///
    /// A panel chosen in the last source stays chosen where `source` has it, and gives way to the first of its own where it has not.
    pub fn follow(self, source: impl PanelSource + 'static) -> RelayoutHook {
        self.forget();
        self.settled.set(false);
        let source = Rc::new(source);
        let asked = Rc::downgrade(&source);
        effect(move || {
            self.pressed.get();
            self.chosen.get();
            self.open_row.get();
            self.mounted.get();
            if let Some(source) = asked.upgrade() {
                untrack(|| self.refresh(&*source));
            }
        });
        on_relayout(move || self.refresh(&*source))
    }

    /// Chooses the panel shown, or none, with nothing opened in it.
    pub fn choose(&self, key: Option<PanelKey>) {
        telar::batch(|| {
            if self.chosen.set_if_changed(key) {
                self.leave_the_last();
            }
        });
    }

    /// Lets go of the controls last read, whose numbers name nothing in the next build, keeping what is chosen and opened, and what is shown until it is read again.
    pub(crate) fn forget(&self) {
        self.standing.set_if_changed(Standing::Unread);
        self.pressed.set_if_changed(None);
    }

    /// Presses the control numbered `action` in what was read last, for [`take_pressed`](Self::take_pressed) to hand on; nothing while that is not known to stand, as after a rebuild.
    pub fn press(&self, action: u32) {
        if self.standing.peek() == Standing::Read {
            self.pressed.set(Some(action));
        }
    }

    /// The panels there are to choose from, the one chosen among them though it is not running.
    pub fn choices(&self) -> Vec<PanelInfo> {
        let mut choices = self.listed.get();
        if let Some(key) = self.chosen.get()
            && !choices.iter().any(|panel| panel.key == key)
        {
            choices.push(PanelInfo {
                key,
                title: self.title.get(),
            });
        }
        choices
    }

    /// What the panel chosen is called.
    pub fn title(&self) -> String {
        let chosen = self.chosen.get();
        let listed = self.listed.with(|listed| {
            let mut listed = listed.iter();
            let chosen = listed.find(|panel| Some(panel.key) == chosen);
            chosen.map(|panel| panel.title.clone())
        });
        listed.unwrap_or_else(|| self.title.get())
    }

    fn settle_on_one_of(&self, panels: &[PanelInfo]) {
        let chosen = self.chosen.peek();
        let found = panels.iter().find(|panel| Some(panel.key) == chosen);
        let settled = self.settled.peek() && chosen.is_some();
        let next = match (found, panels.first()) {
            (Some(found), _) => found,
            (None, Some(first)) if !settled => first,
            (None, None) if !settled => {
                self.choose(None);
                return;
            }
            _ => return,
        };
        self.choose(Some(next.key));
        self.title.set_if_changed(next.title.clone());
        self.settled.set_if_changed(true);
    }

    fn leave_the_last(&self) {
        self.blocks.set(Vec::new());
        self.detail.set(None);
        self.history.set(Kept::new(PanelHistory::default()));
        self.open_row.set(None);
    }
}

impl Default for Panels {
    fn default() -> Self {
        Self::new()
    }
}

/// `read`, each block that says what the one kept in its place does being that one.
fn merged(kept: &[Kept<PanelBlock>], read: Vec<PanelBlock>) -> Vec<Kept<PanelBlock>> {
    let mut kept = kept.iter();
    read.into_iter()
        .map(|block| match kept.next() {
            Some(same) if **same == block => same.clone(),
            _ => Kept::new(block),
        })
        .collect()
}

#[cfg(test)]
#[path = "state.test.rs"]
mod tests;

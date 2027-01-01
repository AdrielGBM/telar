//! What the devtools are told of a host: its stack, or one per tab, what it made of their pages, the work held on them, how to move them, and which tab it came to show.

use std::any::type_name;
use std::cell::{OnceCell, RefCell};
use std::fmt::Debug;
use std::rc::Weak;

use telar::panels::{self, Entry, Log, Panel, PanelCell, PanelTone, Row, View};

use crate::host::Pages;
use crate::moves::{Cause, from_to};
use crate::tabs::Shown;
use crate::{Navigator, PageIdentity, TabStacks};

/// Where a host of tabs writes which of them comes on screen, once it has a panel to write it in.
#[derive(Default)]
pub(crate) struct Switches {
    told_in: panels::Kept<OnceCell<Log>>,
}

impl Switches {
    pub(crate) fn tell_in(&self, log: Log) {
        self.told_in.read(|told_in| {
            told_in.set(log).ok();
        });
    }

    /// Writes down that the tab on screen went from `from` to `to`.
    pub(crate) fn record<T: Debug>(&self, from: &panels::Kept<T>, to: &T) {
        from.read(|from| {
            self.told_in.read(|told_in| {
                if let Some(log) = told_in.get() {
                    let moved = || from_to(&format!("{from:?}"), &format!("{to:?}"));
                    log.record(|| Entry::new("Switched tab").with(moved()));
                }
            });
        });
    }
}

/// What a host has made of one entry of its stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    OnScreen,
    Waiting,
    Built,
    NotBuilt,
}

impl Stage {
    fn told(self) -> PanelCell {
        match self {
            Self::OnScreen => PanelCell::state("on screen", PanelTone::Success),
            Self::Waiting => PanelCell::state("waiting for the guard", PanelTone::Warning),
            Self::Built => PanelCell::state("built", PanelTone::Info),
            Self::NotBuilt => PanelCell::state("not built", PanelTone::Neutral),
        }
    }

    /// The same of a tab that is not the one on screen.
    fn off_screen(self) -> Self {
        match self {
            Self::OnScreen => Self::Built,
            stage => stage,
        }
    }
}

/// What a host has made of its stack.
#[derive(Default)]
pub(crate) struct Made {
    /// Of each entry, as `sections` is.
    pub(crate) stages: Vec<Stage>,
    pub(crate) sections: Vec<String>,
    /// The pages it keeps that have no entry.
    pub(crate) kept: Vec<KeptPage>,
    pub(crate) holding: Vec<Holding>,
}

/// A page a host keeps though it is off the stack.
pub(crate) struct KeptPage {
    pub(crate) page: String,
    pub(crate) parameters: String,
    pub(crate) sections: String,
}

/// Where unsaved work lies, and how many [holds](telar::hold_leave) are in force there.
pub(crate) struct Holding {
    pub(crate) lies_in: String,
    pub(crate) count: usize,
}

/// The panel of a [`nav_host`](crate::nav_host).
pub(crate) struct StackPanel<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> {
    pub(crate) nav: Navigator<R>,
    pub(crate) pages: Weak<Pages<R, S>>,
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Panel for StackPanel<R, S> {
    fn title(&self) -> String {
        title_of::<R>()
    }

    fn describe(&self, view: &mut View) {
        let nav = self.nav;
        view.button("Back", move || {
            nav.pop_as(Cause::Devtools);
        })
        .disabled(!nav.can_pop());
        let stack = nav.peek_stack(<[R]>::to_vec);
        let pages = self.pages.upgrade();
        let made = pages.map_or_else(Made::default, |pages| pages.made_of(&stack));
        let top = stack.len() - 1;
        tell_stack(view, None, &stack, &made, |index| {
            (index < top).then_some(move || {
                nav.pop_to_as(Cause::Devtools, index);
            })
        });
    }
}

/// The panel of a [`tab_host`](crate::tab_host), one for all its tabs.
pub(crate) struct TabsPanel<
    T: Clone + Debug + Eq + 'static,
    R: PageIdentity,
    S: Clone + Debug + PartialEq + 'static,
> {
    pub(crate) stacks: TabStacks<T, R>,
    pub(crate) shown: Weak<RefCell<Shown<T, R, S>>>,
}

impl<T: Clone + Debug + Eq + 'static, R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Panel
    for TabsPanel<T, R, S>
{
    fn title(&self) -> String {
        title_of::<T>()
    }

    fn describe(&self, view: &mut View) {
        let active = self.stacks.peek_active();
        view.fact("Tab", format!("{active:?}"));
        let stacks = self.stacks.clone();
        view.button("Back", move || {
            stacks.step_back(Cause::Devtools);
        })
        .disabled(!self.stacks.can_pop());
        for tab in self.stacks.tabs() {
            let Some(nav) = self.stacks.navigator_for(tab) else {
                continue;
            };
            let is_active = *tab == active;
            let stack = nav.peek_stack(<[R]>::to_vec);
            let shown = self.shown.upgrade();
            let host = shown.and_then(|shown| shown.borrow().host_of(tab));
            let mut made = host.map_or_else(Made::default, |host| host.made_of(&stack));
            if !is_active {
                made.stages
                    .iter_mut()
                    .for_each(|stage| *stage = stage.off_screen());
            }
            let name = format!("{tab:?}");
            view.heading(&name);
            let top = stack.len() - 1;
            tell_stack(view, Some(&name), &stack, &made, |index| {
                let (stacks, tab) = (self.stacks.clone(), tab.clone());
                (!is_active || index < top).then_some(move || {
                    stacks.switch_to(tab.clone());
                    nav.pop_to_as(Cause::Devtools, index);
                })
            });
        }
    }
}

/// Named for the type of the routes or the tabs, which tells an application's hosts apart.
fn title_of<T>() -> String {
    let name = type_name::<T>();
    let outside = name.split('<').next().unwrap_or(name);
    let short = outside.rsplit("::").next().unwrap_or(outside);
    format!("Navigation ({short})")
}

/// Tells of `stack`, its root first: each page with its parameters, the sections it sits in and what the host made of it, a run of entries that show one page as that page, opened to its entries; and after them the pages kept off the stack, and where the unsaved work lies. A button does what `going_to` says for the entry, and cannot be pressed where that is nothing. A row is known by the depth its page starts at, in `tab`.
fn tell_stack<R: PageIdentity, G: Fn() + 'static>(
    view: &mut View,
    tab: Option<&str>,
    stack: &[R],
    made: &Made,
    going_to: impl Fn(usize) -> Option<G>,
) {
    let in_tab = |key: String| tab.map_or_else(|| key.clone(), |tab| format!("{tab}/{key}"));
    view.table(["Page", "Parameters", "Depth", "In", "State"], |rows| {
        let runs = stack.chunk_by(|a, b| a.is_same_page(b));
        let mut start = 0;
        for run in runs {
            let entries = start..start + run.len();
            let top = entries.end - 1;
            start = entries.end;
            let depth = match run.len() {
                1 => (top + 1).into(),
                _ => format!("{}–{}", entries.start + 1, entries.end).into(),
            };
            let stage = made.stages.get(top).copied().unwrap_or(Stage::NotBuilt);
            let sections = made.sections.get(top).map_or("", String::as_str);
            let mut row = rows.row(
                in_tab((entries.start + 1).to_string()),
                [
                    stack[top].page_name().into(),
                    stack[top].page_parameters().into(),
                    depth,
                    sections.into(),
                    stage.told(),
                ],
            );
            row_button(&mut row, going_to(top));
            if run.len() > 1 {
                row.detail(|view| {
                    view.table(["Parameters", "Depth"], |rows| {
                        for entry in entries {
                            let cells = [stack[entry].page_parameters().into(), (entry + 1).into()];
                            let mut row = rows.row(in_tab(format!("entry {}", entry + 1)), cells);
                            row_button(&mut row, going_to(entry));
                        }
                    });
                });
            }
        }
        for (index, kept) in made.kept.iter().enumerate() {
            rows.row(
                in_tab(format!("kept {index}")),
                [
                    kept.page.as_str().into(),
                    kept.parameters.as_str().into(),
                    "".into(),
                    kept.sections.as_str().into(),
                    PanelCell::state("kept off the stack", PanelTone::Neutral),
                ],
            );
        }
    });
    if made.holding.is_empty() {
        return;
    }
    view.table(["Unsaved work in", "Holds"], |rows| {
        for (index, held) in made.holding.iter().enumerate() {
            rows.row(
                in_tab(format!("held {index}")),
                [held.lies_in.as_str().into(), held.count.into()],
            );
        }
    });
}

fn row_button<G: Fn() + 'static>(row: &mut Row<'_>, going: Option<G>) {
    let is_there = going.is_none();
    row.button("Go here", move || {
        if let Some(go) = &going {
            go();
        }
    })
    .disabled(is_there);
}

#[cfg(test)]
#[path = "panel.test.rs"]
mod tests;

#[cfg(test)]
#[path = "panel.moves.test.rs"]
mod moves_tests;

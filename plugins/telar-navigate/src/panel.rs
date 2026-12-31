//! What the devtools are told of a host: its stack, or one per tab, with which of their pages are built, how to move them, and every move it settled.

use std::any::type_name;
use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::fmt::Debug;
use std::rc::Weak;

use telar::panels::{Entry, Kept, Log, Panel, PanelCell, PanelTone, View};

use crate::host::Pages;
use crate::tabs::Shown;
use crate::{Navigator, PageIdentity, TabStacks};

/// Where a host writes the moves it settles, once it has a panel to write them in, and which tab it shows where it is one of several.
#[derive(Default)]
pub(crate) struct Moves {
    told_in: Kept<OnceCell<(Log, Option<String>)>>,
}

impl Moves {
    /// Writes them in `log` from now on, as those of `tab` where that is one of several.
    pub(crate) fn tell_in<T: Debug>(&self, log: Log, tab: Option<&T>) {
        self.told_in.read(|told_in| {
            told_in.set((log, tab.map(|tab| format!("{tab:?}")))).ok();
        });
    }

    /// Writes down that a stack that was `left` came to the one `stack` answers, whose top is another page.
    pub(crate) fn record<R: Debug>(&self, left: &Kept<Vec<R>>, stack: impl FnOnce() -> Vec<R>) {
        left.read(|left| {
            self.told_in.read(|told_in| {
                if let Some((log, tab)) = told_in.get() {
                    log.record(|| moved(left, &stack(), tab.as_deref()));
                }
            });
        });
    }
}

fn moved<R: Debug>(left: &[R], stack: &[R], tab: Option<&str>) -> Entry {
    let what = match stack.len().cmp(&left.len()) {
        Ordering::Greater => "Pushed",
        Ordering::Less => "Went back",
        Ordering::Equal => "Replaced",
    };
    let moved = from_to(&left[left.len() - 1], &stack[stack.len() - 1]);
    Entry::new(what).with(match tab {
        Some(tab) => format!("{tab}: {moved}"),
        None => moved,
    })
}

/// Where a host of tabs writes which of them comes on screen, once it has a panel to write it in.
#[derive(Default)]
pub(crate) struct Switches {
    told_in: Kept<OnceCell<Log>>,
}

impl Switches {
    pub(crate) fn tell_in(&self, log: Log) {
        self.told_in.read(|told_in| {
            told_in.set(log).ok();
        });
    }

    /// Hands on where they are written, for what else is told there.
    pub(crate) fn read(&self, read: impl FnOnce(Log)) {
        self.told_in.read(|told_in| {
            if let Some(log) = told_in.get() {
                read(*log);
            }
        });
    }

    /// Writes down that the tab on screen went from `from` to `to`.
    pub(crate) fn record<T: Debug>(&self, from: &Kept<T>, to: &T) {
        from.read(|from| {
            self.read(|log| log.record(|| Entry::new("Switched tab").with(from_to(from, to))));
        });
    }
}

fn from_to<T: Debug>(from: &T, to: &T) -> String {
    format!("{from:?} → {to:?}")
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

/// The panel of a [`nav_host`](crate::nav_host).
pub(crate) struct StackPanel<R: PageIdentity, S: Clone + PartialEq + 'static> {
    pub(crate) nav: Navigator<R>,
    pub(crate) pages: Weak<Pages<R, S>>,
}

impl<R: PageIdentity, S: Clone + PartialEq + 'static> Panel for StackPanel<R, S> {
    fn title(&self) -> String {
        title_of::<R>()
    }

    fn describe(&self, view: &mut View) {
        let nav = self.nav;
        view.button("Back", move || {
            nav.pop();
        })
        .disabled(!nav.can_pop());
        let stack = nav.peek_stack(<[R]>::to_vec);
        let stages = self
            .pages
            .upgrade()
            .map_or_else(Vec::new, |pages| pages.stages(&stack));
        let top = stack.len() - 1;
        tell_stack(view, None, &stack, &stages, |index| {
            (index < top).then_some(move || {
                nav.pop_to(index);
            })
        });
    }
}

/// The panel of a [`tab_host`](crate::tab_host), one for all its tabs.
pub(crate) struct TabsPanel<
    T: Clone + Debug + Eq + 'static,
    R: PageIdentity,
    S: Clone + PartialEq + 'static,
> {
    pub(crate) stacks: TabStacks<T, R>,
    pub(crate) shown: Weak<RefCell<Shown<T, R, S>>>,
}

impl<T: Clone + Debug + Eq + 'static, R: PageIdentity, S: Clone + PartialEq + 'static> Panel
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
            stacks.step_back();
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
            let mut stages = host.map_or_else(Vec::new, |host| host.stages(&stack));
            if !is_active {
                stages
                    .iter_mut()
                    .for_each(|stage| *stage = stage.off_screen());
            }
            let name = format!("{tab:?}");
            view.heading(&name);
            let top = stack.len() - 1;
            tell_stack(view, Some(&name), &stack, &stages, |index| {
                let (stacks, tab) = (self.stacks.clone(), tab.clone());
                (!is_active || index < top).then_some(move || {
                    stacks.switch_to(tab.clone());
                    nav.pop_to(index);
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

/// Tells of `stack`, its root first: each entry with what the host made of it, `stages` holding none of one it has not built, and a button that does what `going_to` says, which cannot be pressed where that is nothing. A row is known by the depth of its entry, in `tab`.
fn tell_stack<R: Debug, G: Fn() + 'static>(
    view: &mut View,
    tab: Option<&str>,
    stack: &[R],
    stages: &[Stage],
    going_to: impl Fn(usize) -> Option<G>,
) {
    view.table(["Route", "Depth", "Page"], |rows| {
        for (index, route) in stack.iter().enumerate() {
            let depth = index + 1;
            let key = tab.map_or_else(|| depth.to_string(), |tab| format!("{tab}/{depth}"));
            let stage = stages.get(index).copied().unwrap_or(Stage::NotBuilt);
            let going = going_to(index);
            let is_there = going.is_none();
            rows.row(
                key,
                [format!("{route:?}").into(), depth.into(), stage.told()],
            )
            .button("Go here", move || {
                if let Some(go) = &going {
                    go();
                }
            })
            .disabled(is_there);
        }
    });
}

#[cfg(test)]
#[path = "panel.test.rs"]
mod tests;

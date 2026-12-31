use telar::backend::{
    PanelAnswer, PanelAsk, PanelBlock, PanelCell, PanelControl, PanelRow, read_panels,
};
use telar::testing::{Scoped, mount};
use telar::{ComponentList, Template, relayout_if_dirty, reset_layout_runtime, signal};

use super::*;
use crate::{
    KeptPages, NavHostProps, PageEntry, PagePolicy, Passage, TabHostProps, nav_host, tab_host,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Screen {
    Inbox,
    Message,
    Reply,
}

impl PageIdentity for Screen {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Mail,
    People,
}

struct Shown(Scoped<ComponentList>);

impl Shown {
    fn stack(nav: Navigator<Screen>, policy: PagePolicy) -> Self {
        reset_layout_runtime();
        Self(mount(
            move || {
                let page = Template::new(|_: PageEntry<Screen>| Ok(Vec::new()));
                nav_host(
                    NavHostProps::props()
                        .navigator(nav)
                        .page(page)
                        .policy(policy)
                        .build(),
                )
                .unwrap()
            },
            400,
            300,
        ))
        .drawn()
    }

    fn tabs(stacks: TabStacks<Part, Screen>) -> Self {
        reset_layout_runtime();
        Self(mount(
            move || {
                let page = Template::new(|_: (Part, PageEntry<Screen>)| Ok(Vec::new()));
                tab_host(TabHostProps::props().stacks(stacks).page(page).build()).unwrap()
            },
            400,
            300,
        ))
        .drawn()
    }

    fn drawn(self) -> Self {
        self.draw();
        self
    }

    fn draw(&self) {
        relayout_if_dirty();
        self.0.commands();
    }

    /// The one panel there is, once what is on screen has settled.
    fn told(&self) -> (PanelAnswer, telar::backend::PanelActions) {
        self.draw();
        let listed = read_panels(&PanelAsk::default()).answer.panels;
        assert_eq!(listed.len(), 1, "one for the whole host");
        let read = read_panels(&PanelAsk {
            shown: Some(listed[0].key),
            open_row: None,
        });
        (read.answer, read.actions)
    }

    fn blocks(&self) -> Vec<PanelBlock> {
        self.told().0.shown.expect("it is registered").blocks
    }

    /// Every entry of every stack: its route and what the host has made of it.
    fn entries(&self) -> Vec<(String, String)> {
        let cell = |cell: &PanelCell| match cell {
            PanelCell::Text(text) => text.shown.clone(),
            PanelCell::State(name, _) => name.clone(),
            other => panic!("a route and a state are words: {other:?}"),
        };
        rows(&self.blocks())
            .iter()
            .map(|row| (cell(&row.cells[0]), cell(&row.cells[2])))
            .collect()
    }

    /// Presses the button `label`: of the panel, or of the entry at `row`.
    fn press(&self, label: &str, row: Option<usize>) {
        let (answer, actions) = self.told();
        let blocks = answer.shown.expect("it is registered").blocks;
        let controls = match row {
            Some(row) => rows(&blocks)[row].controls.clone(),
            None => blocks.iter().flat_map(controls_of).collect(),
        };
        let action = controls.iter().find_map(|control| match control {
            PanelControl::Button {
                action,
                label: named,
                disabled: false,
                ..
            } if named == label => Some(*action),
            _ => None,
        });
        assert!(actions.run(action.expect("it can be pressed")));
    }

    fn can_press(&self, label: &str, row: usize) -> bool {
        rows(&self.blocks())[row].controls.iter().any(|control| {
            matches!(control, PanelControl::Button { label: named, disabled: false, .. } if named == label)
        })
    }

    fn moves(&self) -> Vec<(String, String)> {
        let report = self.told().0.shown.expect("it is registered");
        report
            .history
            .entries
            .iter()
            .map(|entry| (entry.what.clone(), entry.with.clone().unwrap_or_default()))
            .collect()
    }
}

fn controls_of(block: &PanelBlock) -> Vec<PanelControl> {
    match block {
        PanelBlock::Controls(controls) => controls.clone(),
        _ => Vec::new(),
    }
}

fn rows(blocks: &[PanelBlock]) -> Vec<PanelRow> {
    blocks
        .iter()
        .flat_map(|block| match block {
            PanelBlock::Table(table) => table.rows.clone(),
            _ => Vec::new(),
        })
        .collect()
}

fn told(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(a, b): &(&str, &str)| ((*a).to_owned(), (*b).to_owned());
    pairs.iter().map(owned).collect()
}

#[test]
fn a_stack_tells_its_entries_and_goes_back_to_any_of_them() {
    let nav = Navigator::new(Screen::Inbox);
    let shown = Shown::stack(nav, PagePolicy::Transient);
    assert_eq!(shown.entries(), told(&[("Inbox", "on screen")]));

    nav.push(Screen::Message);
    shown.draw();
    nav.push(Screen::Reply);
    assert_eq!(
        shown.entries(),
        told(&[
            ("Inbox", "built"),
            ("Message", "built"),
            ("Reply", "on screen"),
        ])
    );
    assert!(!shown.can_press("Go here", 2), "it is there already");

    shown.press("Go here", Some(0));
    assert_eq!(nav.current(), Screen::Inbox);
    assert_eq!(shown.entries(), told(&[("Inbox", "on screen")]));
}

#[test]
fn a_move_says_what_it_left_and_what_it_shows() {
    let nav = Navigator::new(Screen::Inbox);
    let shown = Shown::stack(nav, PagePolicy::Transient);
    nav.push(Screen::Message);
    shown.draw();
    nav.replace(Screen::Reply);
    shown.draw();
    shown.press("Back", None);
    assert_eq!(
        shown.moves(),
        told(&[
            ("Pushed", "Inbox → Message"),
            ("Replaced", "Message → Reply"),
            ("Went back", "Reply → Inbox"),
        ])
    );
}

#[test]
fn an_entry_whose_page_is_not_built_says_so() {
    let nav = Navigator::new(Screen::Inbox);
    nav.push(Screen::Message);
    let shown = Shown::stack(nav, PagePolicy::KeepAlive(KeptPages::Last(1)));
    assert_eq!(
        shown.entries(),
        told(&[("Inbox", "not built"), ("Message", "on screen")])
    );
}

#[test]
fn a_page_that_waits_on_its_guard_says_so() {
    let is_ready = signal(false);
    let nav = Navigator::new(Screen::Inbox).guarded(move |screen| match screen {
        Screen::Message if !is_ready.get() => Passage::Wait,
        _ => Passage::Open,
    });
    let shown = Shown::stack(nav, PagePolicy::Transient);
    nav.push(Screen::Message);
    assert_eq!(
        shown.entries(),
        told(&[("Inbox", "built"), ("Message", "waiting for the guard")])
    );
    is_ready.set(true);
    assert_eq!(
        shown.entries(),
        told(&[("Inbox", "built"), ("Message", "on screen")])
    );
}

#[test]
fn tabs_are_told_in_one_panel_and_an_entry_of_another_tab_brings_it_on_screen() {
    let stacks = TabStacks::new(signal(Part::Mail), &[Part::Mail, Part::People], |_| {
        Navigator::new(Screen::Inbox)
    });
    let shown = Shown::tabs(stacks.clone());
    stacks.push(Screen::Message);
    assert_eq!(
        shown.entries(),
        told(&[
            ("Inbox", "built"),
            ("Message", "on screen"),
            ("Inbox", "not built"),
        ])
    );

    stacks.select(Part::People);
    assert_eq!(
        shown.entries(),
        told(&[
            ("Inbox", "built"),
            ("Message", "built"),
            ("Inbox", "on screen"),
        ])
    );
    shown.press("Go here", Some(0));
    assert_eq!(stacks.peek_active(), Part::Mail);
    assert_eq!(
        shown.moves(),
        told(&[
            ("Pushed", "Mail: Inbox → Message"),
            ("Switched tab", "Mail → People"),
            ("Switched tab", "People → Mail"),
            ("Went back", "Mail: Message → Inbox"),
        ])
    );
}

#[test]
fn the_panel_goes_with_its_host() {
    let shown = Shown::stack(Navigator::new(Screen::Inbox), PagePolicy::Transient);
    assert_eq!(read_panels(&PanelAsk::default()).answer.panels.len(), 1);
    drop(shown);
    assert!(read_panels(&PanelAsk::default()).answer.panels.is_empty());
}

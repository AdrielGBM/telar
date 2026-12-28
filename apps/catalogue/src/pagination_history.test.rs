//! A pagination whose page is a parameter of the address, both its `value` and where each of its links goes: how many entries of the history a choice makes, and where back leads.

use telar::testing::{Scoped, center, mount, named, press, release, route};
use telar::{
    AccessNode, Binding, ComponentList, Event, HistoryStep, LinkTarget, LocationFormat, NamedKey,
    Route, RouteParams, Template, WindowCommand, relayout_if_dirty, reset_layout_runtime,
};
use telar_components::{PaginationProps, pagination};
use telar_navigate::{NavHostProps, Navigator, PageEntry, PageParams, nav_host};

#[derive(Clone, Debug, PartialEq, RouteParams)]
struct Results {
    page: usize,
}

impl Default for Results {
    fn default() -> Self {
        Self { page: 1 }
    }
}

#[derive(Clone, Debug, PartialEq, Route)]
enum Search {
    #[route("/")]
    Home,
    #[route("/results")]
    Results(#[params] Results),
}

type Bound = fn(PageParams<Results>) -> Binding<usize>;

fn by_visit(results: PageParams<Results>) -> Binding<usize> {
    results.bind_visit(|r| r.page, |r, page| r.page = page)
}

fn by_update(results: PageParams<Results>) -> Binding<usize> {
    results.bind_update(|r| r.page, |r, page| r.page = page)
}

struct Visit {
    tree: Scoped<ComponentList>,
    nav: Navigator<Search>,
}

impl Visit {
    /// Page `page` of five results pages, over the home page.
    fn at(page: usize, bound: Bound) -> Self {
        reset_layout_runtime();
        telar::focus::clear();
        telar::testing::reset_keyboard();
        let format = LocationFormat::root();
        telar::backend::receive_location_history(vec![
            format.parse("/").expect("an address"),
            format
                .parse(&format!("/results?page={page}"))
                .expect("an address"),
        ]);
        let nav = Navigator::new(Search::Home).follow_location();
        let tree = mount(
            move || {
                let page = Template::new(move |page: PageEntry<Search>| {
                    let Search::Results(results) = page.route() else {
                        return Ok(Vec::new());
                    };
                    let results = page.params(results);
                    let row = pagination(
                        PaginationProps::props()
                            .pages(5usize)
                            .value(bound(results))
                            .to(move |page| {
                                LinkTarget::of(move || results.location_with(|r| r.page = page))
                            })
                            .build(),
                    )?;
                    Ok(vec![row])
                });
                nav_host(NavHostProps::props().navigator(nav).page(page).build())
                    .expect("the host builds")
            },
            800,
            200,
        );
        let visit = Self { tree, nav };
        visit.settle();
        steps();
        visit
    }

    fn settle(&self) {
        for _ in 0..3 {
            relayout_if_dirty();
            self.tree.commands();
        }
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn nodes(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn press_on(&mut self, name: &str) {
        let nodes = self.nodes();
        let control = nodes.iter().find(|node| node.name == name);
        let (x, y) = center(control.expect("the control is drawn").rect);
        self.send(press(x, y));
        self.send(release(x, y));
    }

    fn enter_on(&mut self, name: &str) {
        let controls = self.nodes().len();
        for _ in 0..controls {
            self.send(named(NamedKey::Tab));
            if self.nodes().iter().any(|n| n.focused && n.name == name) {
                return self.send(named(NamedKey::Enter));
            }
        }
        panic!("`{name}` is no stop of the keyboard");
    }

    fn current(&self) -> String {
        let nodes = self.nodes();
        let current = nodes.iter().find(|node| node.current.is_some());
        current.expect("a page is shown").name.clone()
    }
}

/// The moves the platform was told of since the last call.
fn steps() -> Vec<HistoryStep> {
    telar::backend::take_window_commands()
        .into_iter()
        .filter_map(|command| match command {
            WindowCommand::Navigate(update) => Some(update.step),
            _ => None,
        })
        .collect()
}

#[test]
fn a_choice_of_page_is_one_entry_that_back_returns_from() {
    let choose: [(&str, fn(&mut Visit, &str)); 2] =
        [("a press", Visit::press_on), ("Enter", Visit::enter_on)];
    for (how, choose) in choose {
        for (control, page) in [("Page 4", "Page 4"), ("Go to next page", "Page 3")] {
            let mut visit = Visit::at(2, by_visit);
            choose(&mut visit, control);
            assert_eq!(steps(), [HistoryStep::Push(1)], "{how} on {control}");
            assert_eq!(visit.current(), page, "{how} on {control}");

            visit.nav.pop();
            visit.settle();
            assert_eq!(visit.current(), "Page 2", "{how} on {control}");
        }
    }
}

#[test]
fn a_choice_that_updates_the_page_makes_no_entry() {
    let mut visit = Visit::at(2, by_update);
    visit.press_on("Page 4");
    assert_eq!(steps(), [HistoryStep::Replace]);
    assert_eq!(visit.current(), "Page 4");
    assert_eq!(visit.nav.depth(), 2);
}

#[test]
fn the_page_shown_already_makes_no_entry() {
    let mut visit = Visit::at(2, by_visit);
    visit.press_on("Page 2");
    assert!(steps().is_empty());
}

#[test]
fn a_page_past_the_last_brought_back_to_it_makes_no_entry() {
    let visit = Visit::at(9, |results| {
        results.update(|r| r.page = r.page.min(5));
        by_visit(results)
    });
    assert_eq!(visit.current(), "Page 5");
    assert_eq!(visit.nav.depth(), 2);
    assert_eq!(
        visit.nav.current().to_location().params(),
        [("page".to_owned(), "5".to_owned())]
    );
}

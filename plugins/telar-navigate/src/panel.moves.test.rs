use std::cell::Cell;
use std::rc::Rc;

use telar::backend::{PanelAsk, read_panels, receive_location_history};
use telar::testing::mount;
use telar::{
    Children, Leave, Location, LocationFormat, Route, RouteParams, RwSignal, Template, hold_leave,
    push_location, reset_layout_runtime, signal,
};

use super::tests::{Shown, tables};
use crate::{NavHostProps, Navigator, PageEntry, Passage, nav_host};

#[derive(Clone, Copy, Debug, Default, PartialEq, RouteParams)]
struct Filters {
    page: u32,
}

#[derive(Clone, Debug, PartialEq, Route)]
enum Shop {
    #[route("/")]
    Home,
    #[route("/orders")]
    Orders {
        #[params]
        filters: Filters,
    },
    #[route("/profile")]
    Profile,
    #[route("/sign-in")]
    SignIn,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Account;

fn orders(page: u32) -> Shop {
    Shop::Orders {
        filters: Filters { page },
    }
}

fn at(address: &str) -> Location {
    LocationFormat::root().parse(address).unwrap()
}

/// A shop open at its root, whose profile holds work while `unsaved`, and whose private pages sit in a section.
struct Visit {
    host: Shown,
    nav: Navigator<Shop>,
    session: RwSignal<Option<bool>>,
    unsaved: Rc<Cell<bool>>,
    asking: RwSignal<Option<Leave>>,
}

fn visit(session: Option<bool>) -> Visit {
    reset_layout_runtime();
    receive_location_history(vec![at("/")]);
    let session = signal(session);
    let asking = signal(None);
    let unsaved = Rc::new(Cell::new(false));
    let nav = Navigator::new(Shop::Home)
        .guarded(move |route| match session.get() {
            _ if matches!(route, Shop::Home | Shop::SignIn) => Passage::Open,
            None => Passage::Wait,
            Some(false) => Passage::Redirect(Shop::SignIn),
            Some(true) => Passage::Open,
        })
        .follow_location();
    let held = unsaved.clone();
    let tree = mount(
        move || {
            let page = Template::new(move |page: PageEntry<Shop>| {
                if page.route() == Shop::Profile {
                    let held = held.clone();
                    hold_leave(move || held.get(), move |leave| asking.set(Some(leave)));
                }
                Ok(Vec::new())
            });
            let section = Template::new(|(_, pages): (Account, Children)| pages.build());
            nav_host(
                NavHostProps::props()
                    .navigator(nav)
                    .page(page)
                    .sections(|route: Shop| match route {
                        Shop::Home | Shop::SignIn => Vec::new(),
                        Shop::Orders { .. } | Shop::Profile => vec![Account],
                    })
                    .section(section)
                    .build(),
            )
            .unwrap()
        },
        400,
        300,
    );
    let host = Shown(tree);
    host.draw();
    Visit {
        host,
        nav,
        session,
        unsaved,
        asking,
    }
}

impl Visit {
    /// The last move told of.
    fn last_move(&self) -> (String, String) {
        self.host.moves().pop().expect("something moved")
    }

    fn says(&self, what: &str, with: &str) {
        assert_eq!(self.last_move(), (what.to_owned(), with.to_owned()));
    }
}

#[test]
fn a_move_the_guard_sends_elsewhere_says_what_was_asked_for_and_where_it_went() {
    let visit = visit(Some(false));
    visit.nav.push(Shop::Profile);
    visit.says("Pushed", "/ → /profile · app · redirected to /sign-in");
}

#[test]
fn a_move_says_who_asked_for_it() {
    let visit = visit(Some(true));
    push_location(at("/profile"));
    visit.says("Pushed", "/ → /profile · link · made");
    receive_location_history(vec![at("/")]);
    visit.says("Went back", "/profile → / · platform · made");
    visit.nav.push(orders(0));
    visit.session.set(Some(false));
    visit.says("Replaced", "/orders → /sign-in · guard · made");
}

#[test]
fn a_page_that_waits_for_the_guard_is_told_as_waiting() {
    let visit = visit(None);
    visit.nav.push(Shop::Profile);
    visit.says("Pushed", "/ → /profile · app · waiting");
}

#[test]
fn a_change_of_parameters_is_told_as_one() {
    let visit = visit(Some(true));
    visit.nav.push(orders(0));
    visit.nav.replace(orders(2));
    visit.says(
        "Changed parameters",
        "/orders → /orders?page=2 · app · made",
    );
}

#[test]
fn a_way_back_that_unsaved_work_holds_is_asked_about_then_stays_or_is_made() {
    let visit = visit(Some(true));
    visit.nav.push(Shop::Profile);
    visit.host.draw();
    visit.unsaved.set(true);
    visit.host.press("Back", None);
    visit.says("Went back", "/profile → / · devtools · asked");
    assert_eq!(visit.nav.current(), Shop::Profile);

    visit.asking.set(None);
    visit.says("Went back", "/profile → / · devtools · stayed");

    visit.host.press("Go here", Some(0));
    visit.says("Went back", "/profile → / · devtools · asked");
    let asked = visit.asking.peek().expect("the question is up");
    asked.go();
    visit.says("Went back", "/profile → / · devtools · made");
    let count = visit.host.moves().len();
    drop(asked);
    visit.asking.set(None);
    assert_eq!(visit.host.moves().len(), count, "it was answered already");
}

#[test]
fn an_address_no_route_knows_is_told_though_nothing_moves() {
    let visit = visit(Some(true));
    push_location(at("/nowhere?a=b"));
    visit.says("Unknown address", "/nowhere?a=b · link");
    receive_location_history(vec![at("/"), at("/gone")]);
    visit.says("Unknown address", "/gone · platform");
}

#[test]
fn an_entry_tells_its_parameters_and_sections_apart_from_its_page() {
    let visit = visit(Some(true));
    visit.nav.push(orders(2));
    assert_eq!(
        visit.host.table(0),
        [
            ["/", "", "1", "", "built"],
            ["/orders", "?page=2", "2", "Account", "on screen"],
        ]
    );
}

#[test]
fn entries_that_show_one_page_are_one_row_that_opens_to_them() {
    let visit = visit(Some(true));
    for page in [0, 1, 2] {
        visit.nav.push(orders(page));
    }
    assert_eq!(
        visit.host.table(0)[1],
        ["/orders", "?page=2", "2–4", "Account", "on screen"]
    );
    let listed = read_panels(&PanelAsk::default()).answer.panels;
    let read = read_panels(&PanelAsk {
        shown: Some(listed[0].key),
        open_row: Some("2".to_owned()),
    });
    let detail = read.answer.shown.and_then(|shown| shown.detail);
    let blocks = detail.expect("the run opens").blocks;
    assert_eq!(
        tables(&blocks),
        [[["", "2"], ["?page=1", "3"], ["?page=2", "4"]]]
    );
}

#[test]
fn a_page_kept_off_the_stack_is_told_after_it() {
    let visit = visit(Some(true));
    visit.nav.push(orders(2));
    visit.host.draw();
    visit.nav.pop();
    assert_eq!(
        visit.host.table(0)[1],
        ["/orders", "?page=2", "", "Account", "kept off the stack"]
    );
}

#[test]
fn unsaved_work_is_told_with_the_page_it_lies_in() {
    let visit = visit(Some(true));
    visit.nav.push(Shop::Profile);
    visit.nav.push(Shop::Home);
    assert!(visit.host.table(1).is_empty());
    visit.nav.pop();
    visit.host.draw();
    visit.unsaved.set(true);
    visit.nav.push(Shop::Home);
    assert_eq!(visit.host.table(1), [["/profile", "1"]]);
}

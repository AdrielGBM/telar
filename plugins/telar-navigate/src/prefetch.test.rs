use std::cell::RefCell;
use std::convert::Infallible;
use std::rc::Rc;
use std::time::Duration;

use telar::backend::{drain_tasks, fire_timers, receive_location_history};
use telar::testing::{Scoped, advance_time, find_text, mount, moved, press, release, route};
use telar::{
    ComponentList, Fetch, LayoutStyle, Location, LocationFormat, RectStyle, Route, RouteParams,
    RwSignal, StyledContainer, Template, Text, box_item, relayout_if_dirty, remote, remote_cache,
    reset_layout_runtime, signal,
};

use crate::{
    NavHostProps, Navigator, PageEntry, Passage, TabHostProps, TabStacks, nav_host, tab_host,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, RouteParams)]
struct Shown {
    size: u32,
}

#[derive(Clone, Debug, PartialEq, Route)]
enum Shop {
    #[route("/")]
    Home,
    #[route("/products/:id")]
    Product {
        id: u32,
        #[params]
        shown: Shown,
    },
    #[route("/orders")]
    Orders,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Product {
    id: u32,
    size: u32,
}

impl Fetch for Product {
    type Data = String;
    type Error = Infallible;

    async fn fetch(self) -> Result<String, Infallible> {
        panic!("the test answers for the server")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Session {
    Restoring,
    Out,
    In,
}

fn product(id: u32) -> Shop {
    sized(id, 0)
}

fn sized(id: u32, size: u32) -> Shop {
    let shown = Shown { size };
    Shop::Product { id, shown }
}

fn at(address: &str) -> Location {
    LocationFormat::root().parse(address).unwrap()
}

/// What happened, in order: a route asked for, a request at the server, a page built.
type Happened = Rc<RefCell<Vec<String>>>;

struct Visit {
    tree: Scoped<ComponentList>,
    nav: Navigator<Shop>,
    session: RwSignal<Session>,
    happened: Happened,
}

fn note(happened: &Happened, what: String) {
    happened.borrow_mut().push(what);
}

fn prefetching(nav: Navigator<Shop>, happened: &Happened) -> Navigator<Shop> {
    let happened = happened.clone();
    nav.prefetching(move |route| {
        note(&happened, format!("ask for {}", address(route)));
        if let Shop::Product { id, shown } = route {
            let size = shown.size;
            remote_cache().prefetch(Product { id: *id, size });
        }
    })
}

fn address(route: &Shop) -> String {
    LocationFormat::root().format(&route.to_location())
}

fn page_of(happened: &Happened) -> Template<PageEntry<Shop>> {
    let happened = happened.clone();
    Template::new(move |page: PageEntry<Shop>| {
        note(&happened, format!("build {}", address(&page.route())));
        if page.route() == Shop::Orders {
            let style = LayoutStyle::new().width(100.0).height(40.0);
            let link = StyledContainer::new(style, |_| RectStyle::default(), Vec::new())?;
            return Ok(vec![box_item(link.to(|| product(7)))]);
        }
        let words: Box<dyn Fn() -> String> = match page.route() {
            Shop::Product { id, shown } => {
                let shown = page.params(shown);
                let product = remote(move || Product {
                    id,
                    size: shown.with(|shown| shown.size),
                });
                Box::new(move || match product.get().into_ready() {
                    Some(name) => name.to_string(),
                    None => "loading".to_owned(),
                })
            }
            _ => Box::new(|| "a page".to_owned()),
        };
        let text = Text::declaring(words, LayoutStyle::new(), |t| t)?;
        Ok(vec![box_item(text)])
    })
}

fn answered(happened: &Happened) {
    let happened = happened.clone();
    remote_cache().answer_with(move |product: Product| {
        note(
            &happened,
            format!("request {} at {}", product.id, product.size),
        );
        async move { Ok(format!("product {} at {}", product.id, product.size)) }
    });
}

fn visit(session: Session, history: &[&str]) -> Visit {
    reset_layout_runtime();
    receive_location_history(history.iter().map(|a| at(a)).collect());
    let happened = Happened::default();
    answered(&happened);
    let session = signal(session);
    let nav = Navigator::new(Shop::Home).guarded(move |route| match session.get() {
        Session::Restoring if *route != Shop::Home => Passage::Wait,
        Session::Out if *route != Shop::Home => Passage::Redirect(Shop::Home),
        _ => Passage::Open,
    });
    let nav = prefetching(nav, &happened).follow_location();
    let page = page_of(&happened);
    let tree = mount(
        move || nav_host(NavHostProps::props().navigator(nav).page(page).build()).unwrap(),
        400,
        300,
    );
    let visit = Visit {
        tree,
        nav,
        session,
        happened,
    };
    visit.frame();
    visit
}

impl Visit {
    fn frame(&self) {
        relayout_if_dirty();
        self.tree.commands();
        fire_timers();
        drain_tasks();
        relayout_if_dirty();
        self.tree.commands();
    }

    /// What happened since this was asked last.
    fn happened(&self) -> Vec<String> {
        self.frame();
        self.happened.take()
    }

    fn shows(&self, text: &str) -> bool {
        self.frame();
        find_text(&self.tree, text)
    }
}

#[test]
fn what_a_page_reads_is_asked_for_before_it_is_built_and_requested_once() {
    let visit = visit(Session::In, &["/"]);
    assert_eq!(visit.happened(), ["ask for /", "build /"]);
    visit.nav.push(product(7));
    assert_eq!(
        visit.happened(),
        ["ask for /products/7", "build /products/7", "request 7 at 0",]
    );
    assert!(visit.shows("product 7 at 0"));
}

#[test]
fn a_parameter_that_changes_is_asked_for_and_the_page_stays() {
    let visit = visit(Session::In, &["/", "/products/7"]);
    visit.happened();
    visit.nav.replace(sized(7, 2));
    assert_eq!(
        visit.happened(),
        ["ask for /products/7?size=2", "request 7 at 2"]
    );
    visit.nav.push(sized(7, 3));
    assert_eq!(
        visit.happened(),
        ["ask for /products/7?size=3", "request 7 at 3"]
    );
    assert!(visit.shows("product 7 at 3"));
}

#[test]
fn going_back_and_moving_to_the_place_shown_ask_for_nothing() {
    let visit = visit(Session::In, &["/", "/orders", "/products/7"]);
    visit.happened();
    visit.nav.replace(product(7));
    visit.nav.pop();
    visit.nav.pop_to_root();
    let happened = visit.happened();
    assert!(
        !happened.iter().any(|what| what.starts_with("ask")),
        "{happened:?}"
    );
}

#[test]
fn an_address_opened_deep_asks_for_each_of_its_entries_and_not_for_the_page_it_takes_the_place_of()
{
    let visit = visit(Session::In, &["/orders", "/products/7"]);
    assert_eq!(
        visit.happened(),
        [
            "ask for /orders",
            "ask for /products/7",
            "build /products/7",
            "request 7 at 0",
        ]
    );
}

#[test]
fn nothing_is_asked_for_a_page_the_guard_refuses() {
    let visit = visit(Session::Out, &["/"]);
    visit.happened();
    visit.nav.push(product(7));
    visit.nav.push(Shop::Orders);
    assert!(
        !visit
            .happened()
            .iter()
            .any(|what| what.contains("product") || what.contains("order"))
    );
}

#[test]
fn a_page_that_waits_is_asked_for_once_the_guard_opens_it() {
    let visit = visit(Session::Restoring, &["/", "/products/7"]);
    assert_eq!(visit.happened(), ["ask for /"]);
    visit.session.set(Session::In);
    assert_eq!(
        visit.happened(),
        ["ask for /products/7", "build /products/7", "request 7 at 0",]
    );
}

#[test]
fn the_next_person_to_sign_in_is_asked_for_their_own() {
    let visit = visit(Session::In, &["/", "/orders"]);
    visit.happened();
    visit.session.set(Session::Restoring);
    visit.session.set(Session::In);
    assert_eq!(visit.happened(), ["ask for /orders", "build /orders"]);
}

#[test]
fn a_tab_asks_for_nothing_until_it_is_visited() {
    reset_layout_runtime();
    let happened = Happened::default();
    let stacks = TabStacks::new(signal(1), &[1, 2], |tab| {
        prefetching(Navigator::new(product(*tab)), &happened)
    });
    answered(&happened);
    let page = page_of(&happened);
    let shown = stacks.clone();
    let tree = mount(
        move || {
            let page = Template::new(move |(_, entry): (u32, PageEntry<Shop>)| page.build(entry));
            tab_host(TabHostProps::props().stacks(shown).page(page).build()).unwrap()
        },
        400,
        300,
    );
    tree.commands();
    let asked = || -> Vec<String> {
        tree.commands();
        let happened = happened.take().into_iter();
        happened.filter(|what| what.starts_with("ask")).collect()
    };
    assert_eq!(asked(), ["ask for /products/1"]);
    stacks.select(2);
    assert_eq!(asked(), ["ask for /products/2"]);
}

#[test]
fn a_link_rested_on_asks_for_its_page_and_the_press_that_follows_makes_no_other_request() {
    let mut visit = visit(Session::In, &["/orders"]);
    visit.happened();
    route(&mut visit.tree, &moved(10, 10));
    advance_time(Duration::from_millis(60));
    assert_eq!(
        visit.happened(),
        ["ask for /products/7", "request 7 at 0"],
        "and nothing is built"
    );
    route(&mut visit.tree, &press(10, 10));
    route(&mut visit.tree, &release(10, 10));
    assert_eq!(
        visit.happened(),
        ["ask for /products/7", "build /products/7"]
    );
}

#[test]
fn a_link_to_a_page_the_guard_refuses_asks_for_the_one_it_leads_to() {
    let visit = visit(Session::Out, &["/"]);
    visit.happened();
    telar::prepare_location(&at("/orders"));
    assert_eq!(visit.happened(), ["ask for /"]);
}

#[test]
fn a_link_to_another_tab_asks_through_the_stack_of_that_tab() {
    reset_layout_runtime();
    receive_location_history(vec![at("/")]);
    let happened = Happened::default();
    let other = Happened::default();
    answered(&happened);
    let stacks = TabStacks::new(signal(1), &[1, 2], |tab| match tab {
        1 => prefetching(Navigator::new(Shop::Home), &happened),
        _ => prefetching(Navigator::new(Shop::Orders), &other),
    });
    let _stacks = stacks.follow_location(|route| match route {
        Shop::Home => Some(1),
        _ => Some(2),
    });
    happened.take();
    telar::prepare_location(&at("/orders"));
    assert!(happened.take().is_empty());
    assert_eq!(other.take(), ["ask for /orders"]);
}

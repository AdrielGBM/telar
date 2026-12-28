use std::cell::{Cell, RefCell};
use std::rc::Rc;

use telar::testing::{Scoped, find_text, mount};
use telar::{
    Children, ComponentList, HistoryStep, LayoutStyle, Location, LocationFormat, Route,
    RouteParams, RwSignal, Template, Text, WindowCommand, batch, box_item, effect,
    relayout_if_dirty, reset_layout_runtime, signal,
};

use crate::{
    KeptPages, NavHostProps, Navigator, PageEntry, PagePolicy, Passage, TabHostProps, TabStacks,
    nav_host, tab_host,
};

const POLICIES: [PagePolicy; 3] = [
    PagePolicy::KeepAlive(KeptPages::Last(10)),
    PagePolicy::KeepAlive(KeptPages::All),
    PagePolicy::Transient,
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Session {
    Restoring,
    Out,
    In,
}

#[derive(Clone, Debug, PartialEq, RouteParams)]
struct Next {
    to: Location,
}

impl Default for Next {
    fn default() -> Self {
        Self {
            to: Location::root(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Route)]
enum Shop {
    #[route("/")]
    Home,
    #[route("/help")]
    Help,
    #[route("/account")]
    Account,
    #[route("/orders")]
    Orders,
    #[route("/sign-in")]
    SignIn(#[params] Next),
}

impl Shop {
    fn is_private(&self) -> bool {
        matches!(self, Shop::Account | Shop::Orders)
    }
}

fn by_session(session: RwSignal<Session>) -> impl Fn(&Shop) -> Passage<Shop> {
    move |route| {
        if let Shop::SignIn(next) = route
            && session.get() == Session::In
        {
            return Passage::Redirect(Shop::from_location(&next.to).unwrap_or(Shop::Home));
        }
        if !route.is_private() {
            return Passage::Open;
        }
        match session.get() {
            Session::Restoring => Passage::Wait,
            Session::Out => Passage::Redirect(sign_in(route)),
            Session::In => Passage::Open,
        }
    }
}

fn sign_in(back_to: &Shop) -> Shop {
    Shop::SignIn(Next {
        to: back_to.to_location(),
    })
}

fn at(address: &str) -> Location {
    LocationFormat::root().parse(address).unwrap()
}

fn steps() -> Vec<HistoryStep> {
    telar::backend::take_window_commands()
        .into_iter()
        .filter_map(|command| match command {
            WindowCommand::Navigate(update) => Some(update.step),
            _ => None,
        })
        .collect()
}

fn says(text: &'static str) -> Children {
    Children::one(move || {
        Ok(box_item(Text::declaring(
            move || text.to_string(),
            LayoutStyle::new(),
            |t| t,
        )?))
    })
}

/// A shop whose address the app follows, open at `history`, with every page it built and every one still standing.
struct Visit {
    tree: Scoped<ComponentList>,
    nav: Navigator<Shop>,
    session: RwSignal<Session>,
    built: Rc<RefCell<Vec<Shop>>>,
    heartbeat: RwSignal<u32>,
    beats: Rc<RefCell<Vec<Shop>>>,
}

fn visit(session: Session, history: &[&str], policy: PagePolicy) -> Visit {
    reset_layout_runtime();
    telar::backend::receive_location_history(history.iter().map(|a| at(a)).collect());
    steps();
    let session = signal(session);
    let nav = Navigator::new(Shop::Home)
        .guarded(by_session(session))
        .follow_location();
    let heartbeat = signal(0);
    let built = Rc::new(RefCell::new(Vec::new()));
    let beats = Rc::new(RefCell::new(Vec::new()));
    let (building, beating) = (built.clone(), beats.clone());
    let tree = mount(
        move || {
            let page = Template::new(move |page: PageEntry<Shop>| {
                let route = page.route();
                building.borrow_mut().push(route.clone());
                let beating = beating.clone();
                let name = format!("page {route:?}");
                effect(move || {
                    heartbeat.get();
                    beating.borrow_mut().push(route.clone());
                });
                let text = Text::declaring(move || name.clone(), LayoutStyle::new(), |t| t)?;
                Ok(vec![box_item(text)])
            });
            nav_host(
                NavHostProps::props()
                    .navigator(nav)
                    .page(page)
                    .waiting(says("one moment"))
                    .policy(policy)
                    .build(),
            )
            .unwrap()
        },
        400,
        300,
    );
    let visit = Visit {
        tree,
        nav,
        session,
        built,
        heartbeat,
        beats,
    };
    visit.frame();
    visit
}

impl Visit {
    fn frame(&self) {
        relayout_if_dirty();
        self.tree.commands();
        relayout_if_dirty();
    }

    fn shows(&self, text: &str) -> bool {
        self.frame();
        find_text(&self.tree, text)
    }

    fn has_built(&self, route: &Shop) -> bool {
        self.frame();
        self.built.borrow().contains(route)
    }

    /// The pages still standing, whether or not they are on screen.
    fn standing(&self) -> Vec<Shop> {
        self.beats.borrow_mut().clear();
        self.heartbeat.set(self.heartbeat.peek() + 1);
        self.beats.borrow().clone()
    }

    fn addresses(&self) -> Vec<String> {
        self.nav
            .locations()
            .iter()
            .map(|location| LocationFormat::root().format(location))
            .collect()
    }
}

#[test]
fn a_refused_page_is_never_built_however_it_is_reached() {
    type Reach = fn(&Visit);
    let reaches: [(&str, Reach); 6] = [
        ("push", |visit| visit.nav.push(Shop::Account)),
        ("replace", |visit| visit.nav.replace(Shop::Account)),
        ("reset", |visit| visit.nav.reset(Shop::Account)),
        ("a link", |_| {
            assert!(telar::push_location(at("/account")));
        }),
        ("the platform", |_| {
            telar::backend::receive_location_history(vec![at("/"), at("/account")]);
        }),
        ("a handler", |visit| {
            batch(|| {
                visit.nav.push(Shop::Help);
                visit.nav.push(Shop::Account);
            });
        }),
    ];
    for (how, reach) in reaches {
        let visit = visit(Session::Out, &["/"], PagePolicy::default());
        reach(&visit);
        assert!(!visit.has_built(&Shop::Account), "{how}");
        assert_eq!(visit.nav.current(), sign_in(&Shop::Account), "{how}");
        assert!(visit.shows("page SignIn"), "{how}");
    }
}

#[test]
fn a_launch_at_a_refused_page_opens_the_one_in_its_place_and_corrects_the_address() {
    let visit = visit(Session::Out, &["/", "/account"], PagePolicy::default());
    assert!(!visit.has_built(&Shop::Account));
    assert_eq!(visit.addresses(), ["/", "/sign-in?to=/account"]);
    assert_eq!(steps(), [HistoryStep::Replace]);
    assert_eq!(telar::location_history(), visit.nav.locations());
}

#[test]
fn a_push_that_is_redirected_is_one_step() {
    let visit = visit(Session::Out, &["/"], PagePolicy::default());
    visit.nav.push(Shop::Account);
    visit.frame();
    assert_eq!(steps(), [HistoryStep::Push(1)]);
}

#[test]
fn signing_out_moves_everyone_off_the_private_pages_and_releases_them() {
    for policy in POLICIES {
        let visit = visit(Session::In, &["/"], policy);
        for route in [Shop::Account, Shop::Orders, Shop::Help] {
            visit.nav.push(route);
            visit.frame();
        }
        visit.session.set(Session::Out);
        visit.frame();
        assert_eq!(
            visit.addresses(),
            ["/", "/sign-in?to=/account", "/sign-in?to=/orders", "/help"],
            "{policy:?}: beneath the page on screen too"
        );
        assert!(visit.shows("page Help"), "{policy:?}");
        assert!(
            !visit.standing().iter().any(Shop::is_private),
            "{policy:?}: {:?}",
            visit.standing()
        );
    }
}

#[test]
fn a_private_page_kept_off_the_stack_is_released_as_the_session_ends() {
    let visit = visit(Session::In, &["/"], PagePolicy::default());
    visit.nav.push(Shop::Account);
    visit.frame();
    visit.nav.pop();
    visit.frame();
    assert!(visit.standing().contains(&Shop::Account), "kept meanwhile");

    visit.session.set(Session::Out);
    visit.session.set(Session::In);
    assert!(
        !visit.standing().contains(&Shop::Account),
        "the next person has a page of their own, though no frame was drawn between the two"
    );
    visit.nav.push(Shop::Account);
    assert!(visit.shows("page Account"));
    let builds = visit.built.borrow();
    assert_eq!(builds.iter().filter(|r| **r == Shop::Account).count(), 2);
}

#[test]
fn a_page_on_screen_as_the_session_changes_hands_is_built_anew() {
    let visit = visit(Session::In, &["/account"], PagePolicy::default());
    visit.session.set(Session::Restoring);
    visit.session.set(Session::In);
    assert!(visit.shows("page Account"));
    assert_eq!(visit.standing(), [Shop::Account]);
    assert_eq!(*visit.built.borrow(), [Shop::Account, Shop::Account]);
}

#[test]
fn a_page_that_waits_keeps_its_address_and_opens_in_place() {
    let visit = visit(
        Session::Restoring,
        &["/", "/account"],
        PagePolicy::default(),
    );
    assert!(visit.shows("one moment"));
    assert!(!visit.has_built(&Shop::Account));
    assert_eq!(visit.addresses(), ["/", "/account"]);

    visit.session.set(Session::In);
    assert!(visit.shows("page Account"));
    assert!(!visit.shows("one moment"));
    assert_eq!(visit.addresses(), ["/", "/account"]);
    assert!(steps().is_empty(), "the address never moved");
}

#[test]
fn a_page_that_waited_and_is_refused_is_never_built() {
    let visit = visit(
        Session::Restoring,
        &["/", "/account"],
        PagePolicy::default(),
    );
    visit.session.set(Session::Out);
    assert!(visit.shows("page SignIn"));
    assert!(!visit.shows("one moment"));
    assert!(!visit.has_built(&Shop::Account));
}

#[test]
fn leaving_a_page_that_waits_shows_the_one_come_to() {
    let visit = visit(
        Session::Restoring,
        &["/", "/account"],
        PagePolicy::default(),
    );
    visit.nav.pop();
    assert!(visit.shows("page Home"));
    assert!(!visit.shows("one moment"));
    visit.nav.push(Shop::Orders);
    assert!(visit.shows("one moment"));
    assert!(!visit.shows("page Home"));
}

#[test]
fn signing_in_goes_on_to_the_page_that_was_asked_for() {
    let visit = visit(Session::Out, &["/"], PagePolicy::default());
    visit.nav.push(Shop::Orders);
    visit.frame();
    steps();
    visit.session.set(Session::In);
    assert!(visit.shows("page Orders"));
    assert_eq!(visit.addresses(), ["/", "/orders"]);
    assert_eq!(steps(), [HistoryStep::Replace]);
}

#[test]
fn a_handler_that_changes_the_session_and_moves_is_asked_about_what_it_wrote() {
    let visit = visit(Session::Out, &["/"], PagePolicy::default());
    batch(|| {
        visit.session.set(Session::In);
        visit.nav.push(Shop::Account);
    });
    assert!(visit.shows("page Account"));
}

#[test]
fn entries_sent_to_one_place_are_one_entry_and_the_callers_own_stay() {
    reset_layout_runtime();
    let is_open = signal(true);
    let nav = Navigator::new(Shop::Home).guarded(move |route| match route {
        route if route.is_private() && !is_open.get() => Passage::Redirect(Shop::Home),
        _ => Passage::Open,
    });
    nav.push(Shop::Account);
    nav.push(Shop::Orders);
    nav.push(Shop::Help);
    nav.push(Shop::Help);
    is_open.set(false);
    assert_eq!(nav.signal().get(), [Shop::Home, Shop::Help, Shop::Help]);
    assert!(nav.pop() && nav.pop() && !nav.can_pop());
}

#[test]
fn a_redirect_without_end_leaves_the_stack_as_it_was() {
    reset_layout_runtime();
    let nav = Navigator::new(Shop::Home).guarded(|route| match route {
        Shop::Account => Passage::Redirect(Shop::Orders),
        Shop::Orders => Passage::Redirect(Shop::Account),
        _ => Passage::Open,
    });
    nav.push(Shop::Help);
    nav.push(Shop::Account);
    assert_eq!(nav.signal().get(), [Shop::Home, Shop::Help]);

    telar::backend::receive_location_history(vec![at("/account")]);
    let nav = nav.follow_location();
    assert_eq!(nav.signal().get(), [Shop::Home, Shop::Help]);
}

#[test]
fn a_chain_of_redirects_is_followed_to_its_end() {
    #[derive(Clone, Debug, PartialEq)]
    struct Step(u8);
    impl crate::PageIdentity for Step {}

    let nav = Navigator::new(Step(0)).guarded(|Step(left)| match left {
        0 | 100 => Passage::Open,
        left => Passage::Redirect(Step(left - 1)),
    });
    nav.replace(Step(100));
    nav.push(Step(8));
    assert_eq!(nav.current(), Step(0), "eight in a row");
    nav.push(Step(9));
    assert_eq!(nav.depth(), 2, "one more is taken for a loop");
}

#[test]
fn a_guard_that_reads_nothing_new_moves_nothing() {
    let visit = visit(Session::In, &["/", "/account"], PagePolicy::default());
    let moves = Rc::new(Cell::new(0));
    let counted = moves.clone();
    let nav = visit.nav;
    effect(move || {
        nav.current();
        counted.set(counted.get() + 1);
    });
    visit.session.set(Session::In);
    visit.frame();
    assert_eq!(moves.get(), 1);
    assert_eq!(*visit.built.borrow(), [Shop::Account]);
}

#[test]
fn the_pages_of_a_tab_are_guarded_and_wait_in_it() {
    reset_layout_runtime();
    let session = signal(Session::Restoring);
    let stacks = TabStacks::new(signal("shop"), &["shop", "you"], |tab| {
        let root = if *tab == "you" {
            Shop::Account
        } else {
            Shop::Home
        };
        Navigator::new(root).guarded(by_session(session))
    });
    let built = Rc::new(RefCell::new(Vec::new()));
    let (building, shown) = (built.clone(), stacks.clone());
    let tree = mount(
        move || {
            let page = Template::new(move |(_, page): (&'static str, PageEntry<Shop>)| {
                let route = page.route();
                building.borrow_mut().push(route.clone());
                let name = format!("page {route:?}");
                let text = Text::declaring(move || name.clone(), LayoutStyle::new(), |t| t)?;
                Ok(vec![box_item(text)])
            });
            let waiting = Template::new(|tab: &'static str| {
                let name = format!("{tab}, one moment");
                let text = Text::declaring(move || name.clone(), LayoutStyle::new(), |t| t)?;
                Ok(vec![box_item(text)])
            });
            tab_host(
                TabHostProps::props()
                    .stacks(shown)
                    .page(page)
                    .waiting(waiting)
                    .build(),
            )
            .unwrap()
        },
        400,
        300,
    );
    let shows = |text: &str| {
        relayout_if_dirty();
        tree.commands();
        relayout_if_dirty();
        find_text(&tree, text)
    };
    assert!(shows("page Home"));
    stacks.select("you");
    assert!(shows("you, one moment"));
    session.set(Session::In);
    assert!(shows("page Account"));
    stacks.select("shop");
    assert!(shows("page Home"));

    session.set(Session::Out);
    stacks.select("you");
    assert!(shows("page SignIn"));
    assert!(!shows("page Account"));
    let accounts = built
        .borrow()
        .iter()
        .filter(|r| **r == Shop::Account)
        .count();
    assert_eq!(accounts, 1);
}

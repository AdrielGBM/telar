use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{Scoped, find_text, key_with, mount, press, rect_of, release, route};
use telar::{
    ComponentList, DrawCommand, Input, Key, LayoutStyle, Lines, Location, ModifiersState, RwSignal,
    Text, box_item, effect, relayout_if_dirty, reset_layout_runtime, signal,
};

use super::*;
use crate::Route;

const POLICIES: [PagePolicy; 2] = [
    PagePolicy::KeepAlive(KeptPages::Last(10)),
    PagePolicy::Transient,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shop {
    Home,
    Products { page: u32 },
    Item(u32),
}

impl Route for Shop {
    fn to_location(&self) -> Location {
        match self {
            Shop::Home => Location::root(),
            Shop::Products { page } => Location::root()
                .segment("products")
                .with_param("page", page.to_string()),
            Shop::Item(id) => Location::root().segment("item").segment(id.to_string()),
        }
    }

    fn from_location(location: &Location) -> Option<Self> {
        match location.segments() {
            [] => Some(Shop::Home),
            [products] if products == "products" => Some(Shop::Products {
                page: location
                    .param("page")
                    .and_then(|page| page.parse().ok())
                    .unwrap_or(1),
            }),
            [item, id] if item == "item" => id.parse().ok().map(Shop::Item),
            _ => None,
        }
    }
}

/// A shop whose every page is a named field, open on the home page.
struct Visit {
    tree: Scoped<ComponentList>,
    nav: Navigator<Shop>,
    navigations: Rc<Cell<u32>>,
    /// Read by an effect of each page, so its subscribers are the pages still standing.
    heartbeat: RwSignal<u32>,
    beats: Rc<Cell<u32>>,
}

fn name_of(shown: Shop) -> String {
    match shown {
        Shop::Home => "home".into(),
        Shop::Products { .. } => "products".into(),
        Shop::Item(id) => format!("item {id}"),
    }
}

fn visit(policy: PagePolicy) -> Visit {
    visit_over(Navigator::new(Shop::Home), policy)
}

fn visit_over(nav: Navigator<Shop>, policy: PagePolicy) -> Visit {
    reset_layout_runtime();
    let navigations = Rc::new(Cell::new(0));
    let beats = Rc::new(Cell::new(0));
    let heartbeat = signal(0);
    let (counted, beating) = (navigations.clone(), beats.clone());
    let tree = mount(
        move || {
            let page = Template::new(move |page: PageEntry<Shop>| {
                let typed = signal(String::new());
                let beating = beating.clone();
                effect(move || {
                    heartbeat.get();
                    beating.set(beating.get() + 1);
                });
                let name = name_of(page.route());
                Ok(vec![
                    box_item(Text::declaring(
                        move || name.clone(),
                        LayoutStyle::new(),
                        |t| t,
                    )?),
                    box_item(Text::declaring(
                        move || format!("typed: {}", typed.get()),
                        LayoutStyle::new(),
                        |t| t,
                    )?),
                    box_item(Input::declaring(
                        typed,
                        Lines::One,
                        LayoutStyle::new().width(200.0),
                        |t| t,
                    )?),
                ])
            });
            nav_host(
                NavHostProps::props()
                    .navigator(nav)
                    .page(page)
                    .policy(policy)
                    .transition(NavTransition::Fade)
                    .on_navigate(move || counted.set(counted.get() + 1))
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
        navigations,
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
    }

    fn type_letter(&mut self, letter: char) {
        let label = rect_of(&self.tree, "typed: ").expect("the page shows what was typed");
        let field = (label.x + 5.0, label.y + label.height * 1.5);
        route(&mut self.tree, &press(field.0, field.1));
        route(&mut self.tree, &release(field.0, field.1));
        let key = key_with(Key::Char(letter), ModifiersState::default());
        route(&mut self.tree, &key);
        self.frame();
        assert!(
            self.shows(&format!("typed: {letter}")),
            "the field takes it"
        );
    }

    fn shows(&self, text: &str) -> bool {
        self.frame();
        find_text(&self.tree, text)
    }

    fn is_fading_in(&self) -> bool {
        self.frame();
        self.tree.commands().iter().any(
            |command| matches!(command, DrawCommand::PushLayer { opacity, .. } if *opacity < 1.0),
        )
    }

    /// How many pages still answer what they read.
    fn standing(&self) -> u32 {
        let before = self.beats.get();
        self.heartbeat.set(self.heartbeat.peek() + 1);
        self.beats.get() - before
    }
}

#[test]
fn a_changed_parameter_keeps_the_page_and_what_was_typed_in_it() {
    for policy in POLICIES {
        let mut visit = visit(policy);
        visit.nav.push(Shop::Products { page: 1 });
        assert!(visit.is_fading_in(), "{policy:?}: another page arrives");
        telar::testing::settle_motion();
        visit.type_letter('a');
        let navigations = visit.navigations.get();

        visit.nav.replace(Shop::Products { page: 2 });

        assert!(visit.shows("typed: a"), "{policy:?}");
        assert!(!visit.is_fading_in(), "{policy:?}: nothing arrives");
        assert_eq!(visit.navigations.get(), navigations, "{policy:?}");
    }
}

#[test]
fn a_parameter_visited_and_stepped_back_from_keeps_the_page() {
    for policy in POLICIES {
        let mut visit = visit(policy);
        visit.nav.push(Shop::Products { page: 1 });
        visit.frame();
        visit.type_letter('a');

        visit.nav.push(Shop::Products { page: 2 });
        assert!(visit.shows("typed: a"), "{policy:?}: forward");
        visit.nav.pop();
        assert!(visit.shows("typed: a"), "{policy:?}: and back");
        visit.nav.pop();
        assert!(visit.shows("home"), "{policy:?}");
    }
}

#[test]
fn the_platforms_back_and_forward_between_two_parameters_keep_the_page() {
    let at = |path: &str| telar::LocationFormat::root().parse(path).unwrap();
    let first = vec![at("/"), at("/products?page=1")];
    let second = vec![at("/"), at("/products?page=1"), at("/products?page=2")];
    for policy in POLICIES {
        telar::backend::receive_location_history(first.clone());
        let mut visit = visit_over(Navigator::new(Shop::Home).follow_location(), policy);
        visit.type_letter('a');

        for history in [&second, &first] {
            telar::backend::receive_location_history(history.clone());
            assert!(visit.shows("typed: a"), "{policy:?}");
            assert_eq!(visit.nav.locations(), *history);
        }
    }
}

#[test]
fn the_same_page_at_two_depths_keeps_two_states_in_a_page_stack() {
    let mut visit = visit(PagePolicy::Transient);
    visit.nav.push(Shop::Products { page: 1 });
    visit.frame();
    visit.type_letter('a');

    visit.nav.push(Shop::Item(7));
    visit.nav.push(Shop::Products { page: 1 });
    assert!(visit.shows("products"));
    assert!(!visit.shows("typed: a"), "another instance of the page");

    visit.nav.pop();
    assert!(visit.shows("item 7"));
    visit.nav.pop();
    assert!(visit.shows("typed: a"), "the first is as it was left");
}

#[test]
fn a_changed_parameter_keeps_the_page_of_a_tab() {
    reset_layout_runtime();
    let stacks = crate::TabStacks::new(signal(0u8), &[0, 1], |_| {
        Navigator::new(Shop::Products { page: 1 })
    });
    let shown = stacks.clone();
    let builds = Rc::new(Cell::new(0));
    let counted = builds.clone();
    let tree = mount(
        move || {
            let page = Template::new(move |(tab, page): (u8, PageEntry<Shop>)| {
                counted.set(counted.get() + 1);
                let name = format!("{} of tab {tab}", name_of(page.route()));
                let text = Text::declaring(move || name.clone(), LayoutStyle::new(), |t| t)?;
                Ok(vec![box_item(text)])
            });
            crate::tab_host(
                crate::TabHostProps::props()
                    .stacks(shown)
                    .page(page)
                    .build(),
            )
            .unwrap()
        },
        400,
        300,
    );
    stacks.push(Shop::Products { page: 2 });
    relayout_if_dirty();
    assert!(find_text(&tree, "products of tab 0"));
    assert_eq!(builds.get(), 1);
}

#[test]
fn a_navigation_link_stays_current_as_the_parameters_change() {
    let nav = Navigator::new(Shop::Home);
    let is_current = telar::memo(move || nav.is_at(&Shop::Products { page: 1 }));
    assert!(!is_current.get());
    nav.push(Shop::Products { page: 1 });
    assert!(is_current.get());
    nav.replace(Shop::Products { page: 3 });
    assert!(is_current.get());
    nav.push(Shop::Item(1));
    assert!(!is_current.get());
}

#[test]
fn pages_visited_and_left_do_not_pile_up() {
    let visit = visit(PagePolicy::default());
    for id in 0..40 {
        visit.nav.push(Shop::Item(id));
        visit.frame();
        visit.nav.pop();
        visit.frame();
    }
    assert!(visit.standing() <= 11, "{} pages stand", visit.standing());
}

/// Opens `shown` over the page on screen and comes back from it, having typed `a` in it.
fn read_and_leave(visit: &mut Visit, shown: Shop) {
    visit.nav.push(shown);
    visit.frame();
    telar::testing::settle_motion();
    visit.type_letter('a');
    visit.nav.pop();
    visit.frame();
}

#[test]
fn a_page_come_back_to_is_as_it_was_left_until_ten_others_are_left_after_it() {
    let mut visit = visit(PagePolicy::default());
    for id in 0..10 {
        read_and_leave(&mut visit, Shop::Item(id));
    }
    visit.nav.push(Shop::Item(0));
    assert!(visit.shows("typed: a"), "ten pages left are all kept");
    visit.nav.pop();
    visit.frame();

    read_and_leave(&mut visit, Shop::Item(10));
    visit.nav.push(Shop::Item(0));
    assert!(visit.shows("typed: a"), "it was shown after the others");
    visit.nav.replace(Shop::Item(1));
    assert!(visit.shows("item 1"));
    assert!(
        !visit.shows("typed: a"),
        "the one shown longest ago is built anew"
    );
}

#[test]
fn a_page_on_the_stack_is_never_released() {
    let mut visit = visit(PagePolicy::KeepAlive(KeptPages::Last(0)));
    visit.type_letter('a');
    for id in 0..20 {
        visit.nav.push(Shop::Item(id));
        visit.frame();
    }
    assert_eq!(visit.standing(), 21);
    visit.nav.pop_to_root();
    assert!(visit.shows("typed: a"));
    assert_eq!(visit.standing(), 1, "and none is kept off it");
}

#[test]
fn the_page_shown_longest_ago_goes_first_however_long_the_stack_held_it() {
    let mut visit = visit(PagePolicy::KeepAlive(KeptPages::Last(1)));
    visit.type_letter('a');
    read_and_leave_over(&mut visit);
    assert!(visit.shows("item 9"));
    visit.nav.reset(Shop::Item(1));
    assert!(
        visit.shows("typed: b"),
        "the item left last is the one kept"
    );
    visit.nav.reset(Shop::Home);
    assert!(!visit.shows("typed: a"));
}

/// Leaves `home` for an item where `b` is typed, and both for another item at once.
fn read_and_leave_over(visit: &mut Visit) {
    visit.nav.push(Shop::Item(1));
    visit.frame();
    telar::testing::settle_motion();
    visit.type_letter('b');
    visit.nav.reset(Shop::Item(9));
    visit.frame();
}

#[test]
fn every_page_is_kept_where_all_are_asked_for() {
    let mut visit = visit(PagePolicy::KeepAlive(KeptPages::All));
    for id in 0..40 {
        read_and_leave(&mut visit, Shop::Item(id));
    }
    assert_eq!(visit.standing(), 41);
    visit.nav.push(Shop::Item(0));
    assert!(visit.shows("typed: a"));
}

fn tall_scroll_page() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let tall = Container::new(LayoutStyle::new().height(2000.0), vec![])?;
    Ok(vec![box_item(telar::ScrollPage::new(box_item(tall))?)])
}

/// How far down the page that holds the surface's primary scroll is, followed from outside it.
fn follow_page_scroll() -> telar::Memo<Option<f32>> {
    telar::memo(|| telar::use_primary_scroll().map(|page| page.offset().1.get()))
}

fn scroll_page_to(y: f32) {
    telar::use_primary_scroll()
        .expect("the page on screen scrolls")
        .scroll_to(0.0, y);
}

#[test]
fn the_primary_scroll_is_the_page_come_back_to() {
    for policy in POLICIES {
        reset_layout_runtime();
        let nav = Navigator::new(Shop::Home);
        let page_scroll = follow_page_scroll();
        let tree = mount(
            move || {
                nav_host(
                    NavHostProps::props()
                        .navigator(nav)
                        .page(Template::new(|_| tall_scroll_page()))
                        .policy(policy)
                        .build(),
                )
                .unwrap()
            },
            400,
            300,
        );
        let frame = || {
            tree.commands();
            relayout_if_dirty();
        };
        frame();
        scroll_page_to(120.0);
        nav.push(Shop::Item(1));
        frame();
        assert_eq!(page_scroll.get(), Some(0.0), "{policy:?}: just opened");
        nav.pop();
        frame();
        assert_eq!(page_scroll.get(), Some(120.0), "{policy:?}: come back to");
    }
}

#[test]
fn the_primary_scroll_is_the_page_of_the_tab_on_screen() {
    for policy in POLICIES {
        reset_layout_runtime();
        let stacks = crate::TabStacks::new(signal(0u8), &[0, 1], |_| Navigator::new(Shop::Home));
        let page_scroll = follow_page_scroll();
        let shown = stacks.clone();
        let tree = mount(
            move || {
                crate::tab_host(
                    crate::TabHostProps::props()
                        .stacks(shown)
                        .page(Template::new(|_| tall_scroll_page()))
                        .policy(policy)
                        .build(),
                )
                .unwrap()
            },
            400,
            300,
        );
        let frame = || {
            tree.commands();
            relayout_if_dirty();
        };
        frame();
        scroll_page_to(120.0);
        stacks.push(Shop::Item(1));
        frame();
        scroll_page_to(60.0);
        stacks.select(1);
        frame();
        assert_eq!(page_scroll.get(), Some(0.0), "{policy:?}: another tab");
        stacks.select(0);
        frame();
        assert_eq!(page_scroll.get(), Some(60.0), "{policy:?}: back in the tab");
        stacks.back();
        frame();
        assert_eq!(page_scroll.get(), Some(120.0), "{policy:?}: back inside it");
    }
}

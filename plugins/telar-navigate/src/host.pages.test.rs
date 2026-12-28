use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{Scoped, find_text, key_with, mount, press, rect_of, release, route};
use telar::{
    ComponentList, DrawCommand, Input, Key, LayoutStyle, Lines, Location, ModifiersState, Text,
    box_item, relayout_if_dirty, reset_layout_runtime, signal,
};

use super::*;
use crate::Route;

const POLICIES: [PagePolicy; 2] = [PagePolicy::KeepAlive, PagePolicy::Transient];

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
    let counted = navigations.clone();
    let tree = mount(
        move || {
            let page = Template::new(move |page: PageEntry<Shop>| {
                let typed = signal(String::new());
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

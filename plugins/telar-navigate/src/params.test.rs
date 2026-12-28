use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{Scoped, mount};
use telar::{
    ComponentList, LocationFormat, Template, Transaction, WindowCommand, batch, effect,
    relayout_if_dirty, reset_layout_runtime,
};

use super::*;
use crate::{KeptPages, NavHostProps, Navigator, PagePolicy, nav_host};

#[derive(Clone, Debug, PartialEq, RouteParams)]
struct Filters {
    #[param("q")]
    search: String,
    page: u32,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            search: String::new(),
            page: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Route)]
enum Shop {
    #[route("/")]
    Home,
    #[route("/products")]
    Products(#[params] Filters),
    #[route("/products/:id")]
    Item { id: u32 },
}

fn products(page: u32) -> Shop {
    Shop::Products(Filters {
        page,
        ..Filters::default()
    })
}

/// A shop the app's address follows, and the parameters of each products page as it was built.
struct Visit {
    tree: Scoped<ComponentList>,
    nav: Navigator<Shop>,
    opened: Rc<RefCell<Vec<PageParams<Filters>>>>,
}

fn visit(policy: PagePolicy) -> Visit {
    reset_layout_runtime();
    telar::backend::receive_location_history(vec![Location::root()]);
    let nav = Navigator::new(Shop::Home).follow_location();
    let opened = Rc::new(RefCell::new(Vec::new()));
    let opening = opened.clone();
    let tree = mount(
        move || {
            let page = Template::new(move |page: PageEntry<Shop>| {
                if let Shop::Products(filters) = page.route() {
                    opening.borrow_mut().push(page.params(filters));
                }
                Ok(Vec::new())
            });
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
    );
    let visit = Visit { tree, nav, opened };
    visit.frame();
    visit
}

impl Visit {
    /// The shop open on its first page of products, with those moves told to the platform already.
    fn at_products(policy: PagePolicy) -> (Self, PageParams<Filters>) {
        let visit = visit(policy);
        visit.nav.push(products(1));
        visit.frame();
        steps();
        let filters = visit.params(0);
        (visit, filters)
    }

    fn frame(&self) {
        relayout_if_dirty();
        self.tree.commands();
    }

    fn params(&self, opened: usize) -> PageParams<Filters> {
        self.opened.borrow()[opened]
    }

    fn addresses(&self) -> Vec<String> {
        self.nav.peek_stack(|stack| {
            stack
                .iter()
                .map(|route| LocationFormat::root().format(&route.to_location()))
                .collect()
        })
    }
}

fn steps() -> Vec<telar::HistoryStep> {
    telar::backend::take_window_commands()
        .into_iter()
        .filter_map(|command| match command {
            WindowCommand::Navigate(update) => Some(update.step),
            _ => None,
        })
        .collect()
}

#[test]
fn an_update_edits_the_entry_in_place() {
    let (visit, filters) = Visit::at_products(PagePolicy::default());
    filters.update(|f| f.search = "red".into());
    filters.update(|f| f.page = 3);
    visit.frame();
    assert_eq!(visit.addresses(), ["/", "/products?q=red&page=3"]);
    assert!(
        steps().iter().all(|s| *s == telar::HistoryStep::Replace),
        "back leaves the page"
    );
    assert_eq!(
        visit.opened.borrow().len(),
        1,
        "the page is not built again"
    );
}

#[test]
fn a_visit_opens_an_entry_that_back_returns_from() {
    let (visit, filters) = Visit::at_products(PagePolicy::default());
    filters.visit(|f| f.page = 2);
    visit.frame();
    assert_eq!(visit.addresses(), ["/", "/products", "/products?page=2"]);
    assert_eq!(steps(), [telar::HistoryStep::Push(1)]);
    assert_eq!(filters.peek().page, 2);

    visit.nav.pop();
    assert_eq!(filters.peek().page, 1);
}

#[test]
fn a_change_that_changes_nothing_moves_nothing() {
    let (visit, filters) = Visit::at_products(PagePolicy::default());
    filters.update(|f| f.page = 1);
    filters.visit(|f| f.page = 1);
    assert_eq!(visit.nav.depth(), 2);
    assert!(steps().is_empty());
}

#[test]
fn a_read_right_after_a_change_is_of_what_was_written() {
    let (visit, filters) = Visit::at_products(PagePolicy::default());
    batch(|| {
        filters.update(|f| f.page = 2);
        assert_eq!(filters.peek().page, 2);
        filters.update(|f| f.page += 1);
        filters.update(|f| f.search = "red".into());
        assert_eq!(filters.get().page, 3);
    });
    assert_eq!(visit.addresses(), ["/", "/products?q=red&page=3"]);
}

#[test]
fn a_reader_follows_the_parameters_and_no_other_move() {
    let (visit, filters) = Visit::at_products(PagePolicy::default());
    let pages = Rc::new(RefCell::new(Vec::new()));
    let seen = pages.clone();
    effect(move || seen.borrow_mut().push(filters.with(|f| f.page)));
    filters.update(|f| f.page = 2);
    visit.nav.push(Shop::Item { id: 7 });
    visit.nav.pop();
    assert_eq!(*pages.borrow(), [1, 2]);
}

#[test]
fn a_page_beneath_another_edits_its_own_entry() {
    for policy in [PagePolicy::default(), PagePolicy::Transient] {
        let (visit, filters) = Visit::at_products(policy);
        visit.nav.push(Shop::Item { id: 7 });
        visit.frame();
        filters.update(|f| f.page = 2);
        assert_eq!(
            visit.addresses(),
            ["/", "/products?page=2", "/products/7"],
            "{policy:?}"
        );
    }
}

#[test]
fn two_instances_of_a_page_each_read_and_edit_their_own_entry() {
    let (visit, first) = Visit::at_products(PagePolicy::Transient);
    visit.nav.push(Shop::Item { id: 7 });
    visit.nav.push(products(5));
    visit.frame();
    let second = visit.params(1);
    assert_eq!((first.peek().page, second.peek().page), (1, 5));

    first.update(|f| f.page = 2);
    second.update(|f| f.page = 6);
    assert_eq!(
        visit.addresses(),
        ["/", "/products?page=2", "/products/7", "/products?page=6"]
    );
}

#[test]
fn a_page_off_the_stack_reads_what_it_showed_last_and_changes_nothing() {
    let (visit, filters) = Visit::at_products(PagePolicy::KeepAlive(KeptPages::All));
    filters.update(|f| f.page = 4);
    visit.nav.pop();
    visit.frame();
    filters.update(|f| f.page = 9);
    filters.visit(|f| f.page = 9);
    assert_eq!(filters.peek().page, 4);
    assert_eq!(visit.addresses(), ["/"]);
}

#[test]
fn a_link_goes_to_the_page_with_one_parameter_changed() {
    let (visit, filters) = Visit::at_products(PagePolicy::default());
    let next = memo(move || filters.location_with(|f| f.page += 1));
    let next = move || LocationFormat::root().format(&next.get());
    assert_eq!(next(), "/products?page=2");
    filters.update(|f| f.search = "red".into());
    assert_eq!(next(), "/products?q=red&page=2");
    assert_eq!(
        visit.addresses(),
        ["/", "/products?q=red"],
        "it moves nothing"
    );
}

#[test]
fn a_gesture_over_a_bound_parameter_leaves_one_entry_with_the_last_value() {
    let (visit, filters) = Visit::at_products(PagePolicy::default());
    let page = filters.bind_update(|f| f.page, |f, page| f.page = page);
    let drag = Transaction::new(page);
    drag.begin().unwrap();
    for at in 2..=20 {
        drag.preview(|page| *page = at).unwrap();
    }
    drag.commit().unwrap();
    assert_eq!(visit.addresses(), ["/", "/products?page=20"]);
    assert_eq!(telar::location_history().len(), 2);

    drag.begin().unwrap();
    drag.preview(|page| *page = 30).unwrap();
    drag.revert().unwrap();
    assert_eq!(filters.peek().page, 20);
}

#[test]
fn a_control_bound_to_visit_opens_an_entry_for_each_choice() {
    let (visit, filters) = Visit::at_products(PagePolicy::default());
    let page = filters.bind_visit(|f| f.page, |f, page| f.page = page);
    page.set(2);
    page.set(3);
    assert_eq!(page.get(), 3);
    assert_eq!(visit.nav.depth(), 4);
    visit.nav.pop();
    assert_eq!(page.get(), 2);
}

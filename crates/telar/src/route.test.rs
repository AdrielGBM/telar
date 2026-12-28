//! A route type declared with `#[derive(Route)]`, as an app writes one: what its addresses say, and which page each is.

#![cfg(not(target_arch = "wasm32"))]

use telar::{HoldsParams, Location, LocationFormat, Route, RouteParams, RouteValue};
use test_generated::{Just, Strategy, any, collection, law, prop_oneof};

#[derive(Clone, Copy, Debug, Default, PartialEq, RouteValue)]
enum Sort {
    #[default]
    Newest,
    ByPrice,
}

#[derive(Clone, Debug, PartialEq, RouteParams)]
struct Filters {
    #[param("q")]
    search: String,
    sort: Sort,
    page: u32,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            search: String::new(),
            sort: Sort::Newest,
            page: 1,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, RouteParams)]
struct ProductView {
    photo: u8,
}

#[derive(Clone, Debug, Default, PartialEq, RouteParams)]
struct Theme {
    dark: bool,
}

#[derive(Clone, Debug, PartialEq, Route)]
enum SettingsRoute {
    #[route("/", title = "Settings")]
    Overview,
    #[route("/theme")]
    Theme(#[params] Theme),
    #[route("/plugins/:name")]
    Plugin { name: String },
    #[not_found]
    Missing(Location),
}

#[derive(Clone, Debug, PartialEq, Route)]
enum AccountRoute {
    #[route("/")]
    Profile,
    #[route("/orders/:id")]
    Order { id: u32 },
}

fn featured_products() -> Vec<Shop> {
    [3, 5]
        .map(|id| Shop::Product {
            id,
            view: ProductView::default(),
        })
        .to_vec()
}

#[derive(Clone, Debug, PartialEq, Route)]
enum Shop {
    #[route("/docs/:path..")]
    Docs { path: Vec<String> },
    #[route("/")]
    Home,
    #[route("/:slug", title = format!("About {slug}"))]
    About { slug: String },
    #[route("/products", title = "Products")]
    Products(#[params] Filters),
    #[route("/products/:id", was = "/item/:id", was = "/p/:id", pages = featured_products)]
    Product {
        id: u32,
        #[params]
        view: ProductView,
    },
    #[route("/products/new", unlisted)]
    NewProduct,
    #[route("/products/:name/reviews")]
    Reviews { name: String },
    #[nest("/settings", params(Theme))]
    Settings(SettingsRoute),
    #[route("/settings/about")]
    AboutSettings,
    #[nest("/people/:person")]
    Account { person: u32, page: AccountRoute },
    #[not_found]
    Missing(Location),
}

fn at(address: &str) -> Location {
    LocationFormat::root().parse(address).expect("an address")
}

fn address(route: &impl Route) -> String {
    LocationFormat::root().format(&route.to_location())
}

fn opened(address: &str) -> Option<Shop> {
    Shop::from_location(&at(address))
}

fn product(id: u32) -> Shop {
    Shop::Product {
        id,
        view: ProductView::default(),
    }
}

#[test]
fn an_address_says_the_fields_its_pattern_names() {
    for (route, written) in [
        (Shop::Home, "/"),
        (product(7), "/products/7"),
        (
            Shop::Docs {
                path: vec!["guide".into(), "a b".into()],
            },
            "/docs/guide/a%20b",
        ),
        (Shop::Docs { path: vec![] }, "/docs"),
        (Shop::Settings(SettingsRoute::Overview), "/settings"),
        (
            Shop::Settings(SettingsRoute::Plugin { name: "x".into() }),
            "/settings/plugins/x",
        ),
        (
            Shop::Account {
                person: 4,
                page: AccountRoute::Order { id: 9 },
            },
            "/people/4/orders/9",
        ),
    ] {
        assert_eq!(address(&route), written);
        assert_eq!(opened(written), Some(route));
    }
}

#[test]
fn an_address_says_the_parameters_of_its_page() {
    let sale = Shop::Products(Filters {
        search: "red shoes".into(),
        sort: Sort::ByPrice,
        ..Filters::default()
    });
    assert_eq!(address(&sale), "/products?q=red%20shoes&sort=by-price");
    assert_eq!(opened("/products?q=red%20shoes&sort=by-price"), Some(sale));
}

#[test]
fn an_address_whose_parameters_cannot_be_read_still_opens_its_page() {
    let route = opened("/products?page=many&sort=by-price&utm=mail").expect("its path says it");
    assert_eq!(address(&route), "/products?sort=by-price");
}

#[test]
fn a_literal_segment_is_read_before_a_name_whatever_the_order_of_the_variants() {
    assert_eq!(
        opened("/products"),
        Some(Shop::Products(Filters::default()))
    );
    assert_eq!(opened("/products/new"), Some(Shop::NewProduct));
    assert_eq!(opened("/docs"), Some(Shop::Docs { path: vec![] }));
    assert_eq!(
        opened("/team"),
        Some(Shop::About {
            slug: "team".into()
        })
    );
}

#[test]
fn a_page_is_read_before_the_nested_route_it_stands_among() {
    assert_eq!(opened("/settings/about"), Some(Shop::AboutSettings));
}

#[test]
fn a_segment_its_type_cannot_read_moves_on_to_the_next_pattern() {
    assert_eq!(opened("/products/seven"), None);
    assert_eq!(
        opened("/products/7/reviews"),
        Some(Shop::Reviews { name: "7".into() })
    );
    assert_eq!(opened("/people/ana/orders/9"), None);
}

#[test]
fn an_older_address_opens_the_page_and_is_corrected() {
    for older in ["/item/7", "/p/7"] {
        let route = opened(older).expect("a link saved before the address changed");
        assert_eq!(route, product(7));
        assert_eq!(address(&route), "/products/7");
    }
}

#[test]
fn an_unknown_address_is_no_page_and_its_not_found_page_keeps_it() {
    let gone = at("/products/7/gone?from=mail");
    assert_eq!(Shop::from_location(&gone), None);
    let shown = Shop::not_found(gone.clone()).expect("the route type has one");
    assert_eq!(shown, Shop::Missing(gone.clone()));
    assert_eq!(shown.to_location(), gone);
}

#[test]
fn a_nested_route_shows_its_own_page_for_what_is_unknown_under_it() {
    let shown = Shop::not_found(at("/settings/gone")).expect("the nested route has one");
    assert_eq!(shown, Shop::Settings(SettingsRoute::Missing(at("/gone"))));
    assert_eq!(address(&shown), "/settings/gone");
    assert_eq!(
        Shop::not_found(at("/people/4/gone")),
        Some(Shop::Missing(at("/people/4/gone"))),
        "a nested route with none leaves it to the outer one"
    );
    assert_eq!(AccountRoute::not_found(at("/gone")), None);
}

#[test]
fn the_title_reads_the_fields_and_a_nested_route_says_its_own() {
    let titles = [
        Shop::About {
            slug: "team".into(),
        },
        Shop::Settings(SettingsRoute::Overview),
        Shop::Home,
        Shop::Settings(SettingsRoute::Theme(Theme::default())),
    ]
    .map(|route| route.title());
    assert_eq!(
        titles,
        [
            Some("About team".into()),
            Some("Settings".into()),
            None,
            None
        ]
    );
}

#[derive(Clone, Route)]
enum Greeting {
    #[route("/:name", title = greeting(name))]
    To { name: String },
}

fn greeting(name: &str) -> String {
    let locale = telar::use_locale().expect("the test sets one");
    format!("{name} ({locale})")
}

#[test]
fn a_title_follows_the_locale_it_reads() {
    telar::set_locale(telar::locale_tag!("en"));
    let greeting = Greeting::To { name: "Ana".into() };
    let title = telar::memo(move || greeting.title());
    assert_eq!(title.get().as_deref(), Some("Ana (en)"));
    telar::set_locale(telar::locale_tag!("es"));
    assert_eq!(title.get().as_deref(), Some("Ana (es)"));
}

#[test]
fn the_pages_are_those_that_need_nothing_and_those_the_app_lists() {
    let pages: Vec<String> = Shop::pages().iter().map(address).collect();
    assert_eq!(
        pages,
        [
            "/",
            "/products",
            "/products/3",
            "/products/5",
            "/settings",
            "/settings/theme",
            "/settings/about",
        ]
    );
}

#[test]
fn a_route_lends_the_parameters_of_the_page_it_is() {
    let mut route = Shop::Products(Filters::default());
    let held: Option<&mut Filters> = route.params_mut();
    held.expect("its page has filters").page = 2;
    assert_eq!(address(&route), "/products?page=2");
    let view: Option<&ProductView> = route.params();
    assert_eq!(view, None, "another page has these");
}

#[test]
fn a_route_reaches_the_parameters_a_nested_one_lists() {
    let mut route = Shop::Settings(SettingsRoute::Theme(Theme::default()));
    let held: Option<&mut Theme> = route.params_mut();
    held.expect("the nested page has a theme").dark = true;
    assert_eq!(address(&route), "/settings/theme?dark=true");
}

fn filters() -> impl Strategy<Value = Filters> {
    let sort = prop_oneof![Just(Sort::Newest), Just(Sort::ByPrice)];
    (any::<String>(), sort, any::<u32>()).prop_map(|(search, sort, page)| Filters {
        search,
        sort,
        page,
    })
}

#[test]
fn every_route_is_read_back_from_its_address() {
    let segment = || any::<String>().prop_filter("a segment holds something", |s| !s.is_empty());
    let route = prop_oneof![
        filters().prop_map(Shop::Products),
        (any::<u32>(), any::<u8>()).prop_map(|(id, photo)| Shop::Product {
            id,
            view: ProductView { photo }
        }),
        collection::vec(segment(), 0..4).prop_map(|path| Shop::Docs { path }),
        segment().prop_map(|name| Shop::Settings(SettingsRoute::Plugin { name })),
    ];
    law(256, route, |route| {
        assert_eq!(opened(&address(&route)), Some(route));
    });
}

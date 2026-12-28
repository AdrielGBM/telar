//! The parameters of an address as an app declares them, with `#[derive(RouteParams)]` and `#[derive(RouteValue)]`: what they are written as, and what is read back.

#![cfg(not(target_arch = "wasm32"))]

use telar::{RouteParams, RouteValue};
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
    seller: Option<u32>,
    tags: Vec<String>,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            search: String::new(),
            sort: Sort::Newest,
            page: 1,
            seller: None,
            tags: Vec::new(),
        }
    }
}

fn params(written: &[(&str, &str)]) -> Vec<(String, String)> {
    written
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn a_struct_writes_what_differs_from_its_default_in_the_order_of_its_fields() {
    let filters = Filters {
        search: "red shoes".into(),
        sort: Sort::ByPrice,
        tags: vec!["sale".into(), "new".into()],
        ..Filters::default()
    };
    assert_eq!(
        filters.to_params(),
        params(&[
            ("q", "red shoes"),
            ("sort", "by-price"),
            ("tags", "sale"),
            ("tags", "new"),
        ])
    );
    assert!(Filters::default().to_params().is_empty());
}

#[test]
fn a_field_that_is_missing_or_cannot_be_read_is_its_default() {
    let read = Filters::from_params(&params(&[
        ("page", "many"),
        ("sort", "by-weight"),
        ("seller", "7"),
        ("unknown", "x"),
    ]));
    let expected = Filters {
        seller: Some(7),
        ..Filters::default()
    };
    assert_eq!(read, expected);
}

#[test]
fn every_value_of_a_struct_is_read_back() {
    let sort = prop_oneof![Just(Sort::Newest), Just(Sort::ByPrice)];
    let tag = any::<String>().prop_filter("an empty text is no element", |tag| !tag.is_empty());
    let filters = (
        any::<String>(),
        sort,
        any::<u32>(),
        any::<Option<u32>>(),
        collection::vec(tag, 0..4),
    )
        .prop_map(|(search, sort, page, seller, tags)| Filters {
            search,
            sort,
            page,
            seller,
            tags,
        });
    law(256, filters, |filters| {
        assert_eq!(Filters::from_params(&filters.to_params()), filters);
    });
}

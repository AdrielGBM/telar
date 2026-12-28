use super::*;

fn refused(source: &str) -> String {
    expand(syn::parse_str(source).expect("an item"))
        .expect_err("it is refused")
        .to_string()
}

#[test]
fn two_patterns_that_read_the_same_addresses_are_refused_naming_both_variants() {
    for source in [
        r#"enum R { #[route("/a/:id")] A { id: u8 }, #[route("/a/:slug")] B { slug: String } }"#,
        r#"enum R { #[route("/a/:id")] A { id: u8 }, #[route("/b/:id", was = "/a/:id")] B { id: u8 } }"#,
        r#"enum R { #[nest("/a")] A(X), #[nest("/a")] B(Y) }"#,
    ] {
        let message = refused(source);
        assert!(
            message.contains("of `B`") && message.contains("of `A` are the same address"),
            "{message}"
        );
    }
}

#[test]
fn a_page_beside_the_route_nested_under_it_is_another_address() {
    let source = r#"enum R { #[route("/a")] A, #[nest("/a")] B(X), #[route("/a/:rest..")] C { rest: Vec<String> } }"#;
    assert!(expand(syn::parse_str(source).expect("an item")).is_ok());
}

#[test]
fn every_field_is_said_by_the_pattern_or_marked() {
    let named = refused(r#"enum R { #[route("/a")] A { id: u8 } }"#);
    assert!(
        named.contains("write `:id` in it, or mark the field `#[params]`"),
        "{named}"
    );
    let unnamed = refused(r#"enum R { #[route("/a")] A(u8) }"#);
    assert!(unnamed.contains("a field with no name"), "{unnamed}");
    let was = refused(r#"enum R { #[route("/a/:id", was = "/b")] A { id: u8 } }"#);
    assert!(was.contains("`/b` does not say `id`"), "{was}");
}

#[test]
fn every_name_of_a_pattern_is_a_field() {
    let missing = refused(r#"enum R { #[route("/a/:id")] A }"#);
    assert!(missing.contains("`:id` names no field of `A`"), "{missing}");
    let marked = refused(r#"enum R { #[route("/a/:view")] A { #[params] view: V } }"#);
    assert!(marked.contains("`:view` names no field"), "{marked}");
}

#[test]
fn a_page_has_one_set_of_parameters() {
    let message = refused(r#"enum R { #[route("/")] A { #[params] a: P, #[params] b: Q } }"#);
    assert!(message.contains("one set of parameters"), "{message}");
}

#[test]
fn a_nested_route_is_the_one_field_its_prefix_does_not_name() {
    assert!(refused(r#"enum R { #[nest("/a")] A }"#).contains("holds no route"));
    assert!(refused(r#"enum R { #[nest("/a")] A(X, Y) }"#).contains("holds one route"));
    let params = refused(r#"enum R { #[nest("/a")] A { inner: X, #[params] view: V } }"#);
    assert!(params.contains("listed here with `params(…)`"), "{params}");
}

#[test]
fn one_variant_holds_the_unknown_address_and_nothing_else() {
    let two = refused("enum R { #[not_found] A(Location), #[not_found] B(Location) }");
    assert!(
        two.contains("`A` is the page for an unknown address already"),
        "{two}"
    );
    for source in [
        "enum R { #[not_found] A }",
        "enum R { #[not_found] A(Location, u8) }",
        "enum R { #[not_found] A(#[params] P) }",
    ] {
        assert!(
            refused(source).contains("holds that address and nothing else"),
            "{source}"
        );
    }
}

#[test]
fn a_variant_stands_at_one_address() {
    let none = refused(r#"enum R { #[route("/")] A, B }"#);
    assert!(none.contains("`B` has no address"), "{none}");
    let two = refused(r#"enum R { #[route("/")] #[route("/a")] A }"#);
    assert!(two.contains("stands at one address"), "{two}");
}

#[test]
fn listing_pages_is_for_a_pattern_that_names_a_field() {
    let listed = refused(r#"enum R { #[route("/a", pages = all)] A }"#);
    assert!(listed.contains("listed already"), "{listed}");
    let both = refused(r#"enum R { #[route("/:id", pages = all, unlisted)] A { id: u8 } }"#);
    assert!(both.contains("lists none"), "{both}");
}

#[test]
fn an_option_that_does_nothing_there_is_refused_with_the_ones_that_do() {
    let unknown = refused(r#"enum R { #[route("/", name = "home")] A }"#);
    assert!(
        unknown.contains("no `name` here, which takes `title = …`"),
        "{unknown}"
    );
    let not_found = refused("enum R { #[not_found(unlisted)] A(Location) }");
    assert!(not_found.contains("no `unlisted` here"), "{not_found}");
    let twice = refused(r#"enum R { #[route("/", title = "a", title = "b")] A }"#);
    assert!(twice.contains("`title` is said twice"), "{twice}");
}

#[test]
fn a_struct_is_refused() {
    assert!(refused("struct R;").contains("only for an enum"));
}

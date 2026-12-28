use proc_macro2::Span;

use super::*;

fn pattern(text: &str, reach: Reach) -> syn::Result<Pattern> {
    Pattern::parse(LitStr::new(text, Span::call_site()), reach)
}

fn refused(text: &str) -> String {
    match pattern(text, Reach::Whole) {
        Ok(_) => panic!("`{text}` was taken"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_pattern_that_is_no_path_is_refused_with_what_is_wrong_with_it() {
    for (text, reason) in [
        ("products", "starts at the root: `/products`"),
        ("/products/", "no empty segment"),
        ("/products//new", "no empty segment"),
        ("/products?page=1", "no `?`"),
        ("/caf%C3%A9", "no `%`"),
        ("/products/:", "names no field"),
        ("/products/:a-b", "names no field"),
        ("/docs/:path../edit", "nothing follows it"),
        ("/:id/:id", "named twice"),
    ] {
        let message = refused(text);
        assert!(message.contains(reason), "{text}: {message}");
    }
}

#[test]
fn the_address_of_a_nested_route_follows_its_prefix() {
    let Err(refused) = pattern("/docs/:path..", Reach::Prefix) else {
        panic!("nothing would be left to the nested route");
    };
    assert!(refused.to_string().contains("no address of its own"));
}

#[test]
fn a_name_that_is_a_keyword_is_its_raw_field() {
    let parsed = pattern("/files/:type", Reach::Whole).expect("a pattern");
    let names: Vec<String> = parsed.names().map(Ident::to_string).collect();
    assert_eq!(names, ["r#type"]);
}

use super::*;

fn refused(source: &str) -> String {
    expand(syn::parse_str(source).expect("an item"))
        .expect_err("it is refused")
        .to_string()
}

#[test]
fn a_name_is_written_in_kebab_case() {
    for (name, text) in [
        ("Newest", "newest"),
        ("ByPrice", "by-price"),
        ("HTTPServer", "http-server"),
        ("Top10Sellers", "top10-sellers"),
        ("snake_name", "snake-name"),
        ("Ñandú", "ñandú"),
    ] {
        assert_eq!(kebab_case(name), text);
    }
}

#[test]
fn two_variants_written_alike_are_refused_naming_both() {
    let message = refused("enum Sort { ByPrice, By_Price }");
    assert!(message.contains("`By_Price` and `ByPrice`"), "{message}");
}

#[test]
fn only_an_enum_whose_variants_have_no_fields_is_taken() {
    assert!(refused("struct Sort;").contains("only for an enum"));
    assert!(refused("enum Sort {}").contains("at least one variant"));
    assert!(refused("enum Sort { By(u32) }").contains("no fields"));
}

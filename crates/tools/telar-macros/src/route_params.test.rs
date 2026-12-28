use super::*;

fn refused(source: &str) -> String {
    expand(syn::parse_str(source).expect("an item"))
        .expect_err("it is refused")
        .to_string()
}

#[test]
fn two_fields_under_one_key_are_refused() {
    let message = refused(r#"struct Filters { q: String, #[param("q")] search: String }"#);
    assert!(message.contains("parameter `q`"), "{message}");
}

#[test]
fn a_key_is_said_once_and_is_not_empty() {
    assert!(refused(r#"struct F { #[param("a")] #[param("b")] x: u8 }"#).contains("one key"));
    assert!(refused(r#"struct F { #[param("")] x: u8 }"#).contains("needs a name"));
}

#[test]
fn only_a_struct_with_named_fields_is_taken() {
    for source in ["enum F { A }", "struct F(u8);", "struct F;"] {
        assert!(refused(source).contains("named fields"), "{source}");
    }
}

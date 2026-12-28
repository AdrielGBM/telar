use super::*;

fn expanded(written: &str) -> syn::Result<String> {
    expand(&syn::parse_str::<LitStr>(written)?).map(|tokens| tokens.to_string())
}

#[test]
fn a_literal_that_names_keys_is_read_as_a_sequence() {
    let out = expanded(r#""Mod+K S""#).expect("two steps");
    assert!(
        out.contains(r#":: telar :: KeySequence :: parse ("Mod+K S")"#),
        "{out}"
    );
}

#[test]
fn a_literal_that_names_none_says_which_word_is_wrong() {
    let err = expanded(r#""Mod+Shfit+Z""#).expect_err("a misspelled modifier");
    assert!(
        err.to_string().contains("`Shfit` is not a modifier"),
        "{err}"
    );
    let err = expanded(r#""Mod+K Mod+""#).expect_err("a step of a modifier alone");
    assert!(err.to_string().contains("`Mod` is not a key"), "{err}");
    let err = expanded(r#""""#).expect_err("nothing written");
    assert!(err.to_string().contains("at least one chord"), "{err}");
}

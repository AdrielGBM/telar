use super::*;

fn expand_str(source: &str) -> syn::Result<String> {
    Ok(expand(syn::parse_str::<DeriveInput>(source)?)?.to_string())
}

fn refusal(variants: &str) -> String {
    let source = format!("#[commands(name = \"editor\")] enum Edit {{ {variants} }}");
    expand_str(&source)
        .expect_err("the set is refused")
        .to_string()
}

#[test]
fn a_set_lists_its_commands_in_the_order_they_are_written() {
    let out = expand_str(
        "#[commands(name = \"editor\")] enum Edit { #[command(label = \"Save\")] Save, #[command(label = \"Zoom in\")] ZoomIn }",
    )
    .expect("a set derives");
    assert!(
        out.contains("vec ! [Self :: Save , Self :: ZoomIn]"),
        "{out}"
    );
}

#[test]
fn a_command_is_named_after_its_set_and_its_variant() {
    for (variant, name) in [
        ("Save", "editor.save"),
        ("ZoomIn", "editor.zoom_in"),
        ("ShowHTML", "editor.show_html"),
        ("HTMLView", "editor.html_view"),
        ("Layer2Up", "editor.layer2_up"),
        ("r#Move", "editor.move"),
    ] {
        let out = expand_str(&format!(
            "#[commands(name = \"editor\")] enum Edit {{ #[command(label = \"x\")] {variant} }}"
        ))
        .expect("a set derives");
        assert!(out.contains(&format!("\"{name}\"")), "{variant}: {out}");
    }
}

#[test]
fn a_set_with_no_name_is_refused() {
    let err = expand_str("enum Edit { #[command(label = \"Save\")] Save }")
        .expect_err("nothing names the commands");
    assert!(
        err.to_string().contains("needs the name of the set"),
        "{err}"
    );
    let err = expand_str("#[commands(name = \"\")] enum Edit {}").expect_err("an empty name");
    assert!(err.to_string().contains("empty"), "{err}");
}

#[test]
fn a_command_with_no_label_is_refused() {
    let err = refusal("Save");
    assert!(err.contains("needs the label"), "{err}");
}

#[test]
fn what_is_not_a_set_of_plain_variants_is_refused() {
    let err = expand_str("#[commands(name = \"editor\")] struct Edit;").expect_err("not an enum");
    assert!(err.to_string().contains("only for an enum"), "{err}");
    let err = refusal("#[command(label = \"Open\")] Open(u32)");
    assert!(err.contains("no fields"), "{err}");
}

#[test]
fn an_option_nobody_declared_or_written_twice_is_refused() {
    let err = refusal("#[command(label = \"Save\", key(\"Mod+S\"))] Save");
    assert!(err.contains("unknown option"), "{err}");
    let err = refusal("#[command(label = \"Save\", label = \"Store\")] Save");
    assert!(err.contains("`label` is written twice"), "{err}");
    let err = refusal("#[command(label = \"Save\", keys())] Save");
    assert!(err.contains("at least one chord"), "{err}");
}

#[test]
fn keys_that_name_none_are_refused() {
    let err = refusal("#[command(label = \"Save\", keys(\"Mod+Shfit+S\"))] Save");
    assert!(err.contains("`Shfit` is not a modifier"), "{err}");
    let err = refusal("#[command(label = \"Zoom\", unlisted(\"Mod+Numpad\"))] Zoom");
    assert!(err.contains("`Numpad` is not a key"), "{err}");
}

/// Under one of the two conventions is enough: `Mod+S` and `Ctrl+S` are two chords on a Mac and one everywhere else.
#[test]
fn keys_that_already_run_a_command_of_the_set_are_refused() {
    for (first, second) in [
        ("keys(\"Mod+S\")", "keys(\"Mod+S\")"),
        ("keys(\"Mod+S\")", "keys(\"Ctrl+S\")"),
        ("keys(\"Mod+S\")", "keys(\"⌘S\")"),
        ("keys(\"F5\")", "unlisted(\"f5\")"),
    ] {
        let err = refusal(&format!(
            "#[command(label = \"Save\", {first})] Save, #[command(label = \"Send\", {second})] Send"
        ));
        assert!(
            err.contains("is the same keys as") && err.contains("runs `Save`"),
            "{first} {second}: {err}"
        );
    }
    let err = refusal("#[command(label = \"Save\", keys(\"F2\", \"F2\"))] Save");
    assert!(err.contains("is the same keys as"), "{err}");
}

#[test]
fn keys_that_begin_others_of_the_set_are_refused_whichever_is_written_first() {
    let err = refusal(
        "#[command(label = \"Go\", keys(\"Mod+K\"))] Go, #[command(label = \"Save\", keys(\"Mod+K S\"))] Save",
    );
    assert!(err.contains("`Mod+K S` begins with `Mod+K`"), "{err}");
    let err = refusal(
        "#[command(label = \"Save\", keys(\"Mod+K S\"))] Save, #[command(label = \"Go\", keys(\"Mod+K\"))] Go",
    );
    assert!(err.contains("`Mod+K` begins `Mod+K S`"), "{err}");
}

#[test]
fn keys_that_only_share_a_step_or_a_key_are_accepted() {
    expand_str(
        "#[commands(name = \"editor\")] enum Edit {
            #[command(label = \"Save\", keys(\"Mod+K S\"))] Save,
            #[command(label = \"Open\", keys(\"Mod+K O\", \"Mod+Shift+K\"))] Open,
            #[command(label = \"Zoom in\", keys(\"Mod+=\"), unlisted(\"Mod+NumAdd\", \"Mod++\"), repeats)] ZoomIn,
        }",
    )
    .expect("each is pressed apart from the others");
}

#[test]
fn two_variants_with_one_name_are_refused() {
    let err = refusal("#[command(label = \"a\")] ZoomIn, #[command(label = \"b\")] Zoom_In");
    assert!(err.contains("already the name of `ZoomIn`"), "{err}");
}

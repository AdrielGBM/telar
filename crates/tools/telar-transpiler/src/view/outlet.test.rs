fn code(source: &str) -> String {
    crate::transpile_source(source, "demo", None, None)
        .unwrap()
        .rust_code
}

#[test]
fn an_outlet_shows_the_movable_it_names_in_a_box_of_its_own_attributes() {
    let code = code(
        "[logic]\nlet panel = Movable::of(props.children)?;\nlet tall = signal(1.0);\n[view]\nrow\n    outlet panel grow:1 height:$tall\n",
    );
    assert!(
        code.contains("panel, LayoutStyle::new().flex_column()"),
        "{code}"
    );
    assert!(
        code.contains("style_follows(__outlet_0.layout_node()"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_flag_of_an_outlet_is_no_movable() {
    let code = code(
        "[logic]\nlet panel = Movable::of(props.children)?;\n[view]\noutlet panel clip shown:true\n",
    );
    assert!(code.contains("Movable::outlet(&"), "{code}");
    assert!(code.contains("ClippedItem::new("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn an_outlet_that_shows_no_one_movable_says_what_to_write() {
    for (written, said) in [
        ("outlet grow:1", "`outlet` shows a `Movable` by its name"),
        ("outlet left right", "`right` is a second"),
        ("outlet panel\n    text \"a\"", "nothing else"),
        ("outlet $panel", "write it without the `$`"),
        ("outlet panel gap:4", "`gap:`"),
        ("outlet panel fill:#fff", "`fill`"),
    ] {
        let code = code(&format!("[view]\n{written}\n"));
        assert!(
            code.contains("compile_error!") && code.contains(said),
            "{written}:\n{code}"
        );
    }
}

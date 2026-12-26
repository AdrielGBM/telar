use super::*;

fn names(code: &str) -> Vec<String> {
    let_statements(code)
        .into_iter()
        .filter(|declared| declared.is_outermost)
        .flat_map(|declared| declared.names)
        .map(|bound| {
            assert_eq!(
                &code[bound.at], bound.name,
                "a name's place is where it is written"
            );
            bound.name
        })
        .collect()
}

/// Every pattern a `let` takes, on one line and as the formatter leaves a long one, with what it binds.
const PATTERNS: &[(&str, &str, &[&str])] = &[
    ("let a = b;", "let a =\n    b;", &["a"]),
    ("let mut a = b;", "let mut a =\n    b;", &["a"]),
    ("let ref a = b;", "let ref a =\n    b;", &["a"]),
    (
        "let (a, mut b) = pair();",
        "let (\n    a,\n    mut b,\n) = pair();",
        &["a", "b"],
    ),
    (
        "let Edit { a, b } = edit(c);",
        "let Edit {\n    a,\n    b,\n} = edit(c);",
        &["a", "b"],
    ),
    (
        "let Edit { a: x, b: ref y, .. } = edit(c);",
        "let Edit {\n    a: x,\n    b: ref y,\n    ..\n} = edit(c);",
        &["x", "y"],
    ),
    (
        "let desk::Edit(a, (b, [c, .., d])) = edit();",
        "let desk::Edit(\n    a,\n    (\n        b,\n        [c, .., d],\n    ),\n) = edit();",
        &["a", "b", "c", "d"],
    ),
    (
        "let whole @ Edit { a, .. } = edit();",
        "let whole @ Edit {\n    a,\n    ..\n} = edit();",
        &["whole", "a"],
    ),
    (
        "let Some(a) = found else { return Err(b); };",
        "let Some(a) = found else {\n    let c = 1;\n    return Err(b);\n};",
        &["a"],
    ),
    (
        "let a: Box<dyn Iterator<Item = u8>> = all();",
        "let a: Box<\n    dyn Iterator<Item = u8>,\n> = all();",
        &["a"],
    ),
    (
        "let (a, b): (Option<Item>, Vec<(u8, u8)>) = pair();",
        "let (a, b): (\n    Option<Item>,\n    Vec<(u8, u8)>,\n) = pair();",
        &["a", "b"],
    ),
    (
        "let None | Some(_) = found;",
        "let None\n| Some(_) = found;",
        &[],
    ),
];

#[test]
fn a_pattern_binds_the_same_names_on_one_line_and_on_several() {
    for (line, lines, bound) in PATTERNS {
        assert_eq!(names(line), *bound, "{line}");
        assert_eq!(names(lines), *bound, "{lines}");
    }
}

#[test]
fn what_a_block_or_an_item_inside_declares_is_not_the_zones() {
    let code = "let outer = {\n    let inner = 1;\n    inner\n};\nfn helper() {\n    let hidden = 2;\n}\nif outer > 0 {\n    let branch = 3;\n}\nlet run = move || {\n    let taken = 4;\n    taken\n};\n";
    assert_eq!(names(code), ["outer", "run"]);
    let every: Vec<String> = let_statements(code)
        .into_iter()
        .flat_map(|declared| declared.names)
        .map(|bound| bound.name)
        .collect();
    assert_eq!(
        every,
        ["outer", "inner", "hidden", "branch", "run", "taken"]
    );
}

#[test]
fn the_view_sees_props_and_each_name_the_zone_binds_once() {
    assert_eq!(
        logic_bindings("let a = 1;\nlet a = a + 1;\nlet (a, b) = pair;\n"),
        ["props", "a", "b"]
    );
}

#[test]
fn a_statement_half_written_still_binds_what_its_pattern_names_and_hides_no_other() {
    for (code, bound) in [
        ("let a = ;\nlet b = 1;", &["a", "b"][..]),
        ("let a = read(\nlet b = 1;", &["a", "b"]),
        ("let Edit { a, b } = \nlet c = 1;", &["a", "b", "c"]),
        (
            "let Edit {\n    a,\n    b,\n} = edit(\nlet c = 1;",
            &["a", "b", "c"],
        ),
        ("let a: Vec<Item = \nlet b = 1;", &["b"]),
        ("let (a, b\nlet c = 1;", &["c"]),
        (
            "let a = move || {\n    let hidden = 1;\nlet b = 1;",
            &["a", "b"],
        ),
        ("//! What it is.\nlet a = 1;", &["a"]),
    ] {
        assert_eq!(names(code), bound, "{code}");
    }
}

#[test]
fn a_let_of_the_view_reads_past_the_dollar_of_a_read_with_or_without_its_semicolon() {
    for line in [
        "let (a, b) = split($text)",
        "let (a, b) = split($text);",
        "let (a, b) = split($text",
    ] {
        let declared = view_let(line).expect(line);
        let bound: Vec<_> = declared.names.iter().map(|bound| &bound.name).collect();
        assert_eq!(bound, ["a", "b"], "{line}");
        assert_eq!(
            &line[declared.value.expect(line)..][..6],
            " split",
            "{line}"
        );
    }
    assert_eq!(view_let("text \"let go\""), None);
}

fn kept(code: &str) -> String {
    with_kept_signals(code, Some("c"))
}

#[test]
fn a_signal_is_kept_under_its_component_and_its_name() {
    assert_eq!(
        kept("let count = signal(0i32);"),
        "let count = telar::signal_auto!(@key \"c::count\", 0i32);"
    );
    assert_eq!(
        kept("let mut v = signal(vec![(1, 2)]);"),
        "let mut v = telar::signal_auto!(@key \"c::v\", vec![(1, 2)]);"
    );
    assert_eq!(
        kept("let count = telar::signal(0);"),
        "let count = telar::signal_auto!(@key \"c::count\", 0);"
    );
    assert_eq!(
        kept("let count = signal(0).read_only();"),
        "let count = telar::signal_auto!(@key \"c::count\", 0).read_only();"
    );
}

#[test]
fn a_signal_nothing_keeps_goes_through_the_same_macro() {
    assert_eq!(
        with_kept_signals("let count = signal(0i32);", None),
        "let count = telar::signal_auto!(0i32);"
    );
    assert_eq!(
        with_kept_signals("let open: RwSignal<Option<Open>> = signal(None);", None),
        "let open: RwSignal<Option<Open>> = telar::signal_auto!(type RwSignal<Option<Open>>, None);"
    );
}

#[test]
fn a_signal_written_on_several_lines_is_kept_on_the_lines_it_was() {
    assert_eq!(
        kept("let a =\n    signal(0);\nlet b = 1;"),
        "let a =\n    telar::signal_auto!(@key \"c::a\", 0);\nlet b = 1;"
    );
    assert_eq!(
        kept("let a: RwSignal<\n    Option<Open>,\n> = signal(\n    None,\n);"),
        "let a: RwSignal<\n    Option<Open>,\n> = telar::signal_auto!(@key \"c::a\", type RwSignal< Option<Open>, >, \n    None,\n);"
    );
    assert_eq!(
        kept("let a = signal::<\n    Option<Open>,\n>(None);\nlet b = signal(1);"),
        "let a = telar::signal_auto!(@key \"c::a\", type telar::RwSignal<Option<Open>>, \n\nNone);\nlet b = telar::signal_auto!(@key \"c::b\", 1);"
    );
}

#[test]
fn a_memo_a_plain_let_and_a_call_named_alike_are_left_as_they_are() {
    for code in [
        "let d = memo(move || 1);",
        "let x = 5;",
        "count.set(signal_like);",
        "let s = signals(0);",
        "let (a, b) = signal(0);",
        "// let old = signal(0);",
    ] {
        assert_eq!(kept(code), code);
    }
}

#[test]
fn the_macro_is_handed_the_type_the_author_wrote() {
    for (written, ty) in [
        (
            "let a: RwSignal<Option<Open>> = signal(0);",
            "RwSignal<Option<Open>>",
        ),
        (
            "let a: RwSignal<Box<dyn Iterator<Item = u8>>> = signal(0);",
            "RwSignal<Box<dyn Iterator<Item = u8>>>",
        ),
        (
            "let a: RwSignal<Box<dyn Fn() -> u8>> = signal(0);",
            "RwSignal<Box<dyn Fn() -> u8>>",
        ),
        ("let a: ReadSignal<u8> = signal(0);", "ReadSignal<u8>"),
        (
            "let a = signal::<Option<Open>>(0);",
            "telar::RwSignal<Option<Open>>",
        ),
        (
            "let a = signal::<Box<dyn Fn() -> u8>>(0);",
            "telar::RwSignal<Box<dyn Fn() -> u8>>",
        ),
    ] {
        let kept = kept(written);
        assert!(
            kept.ends_with(&format!(
                "telar::signal_auto!(@key \"c::a\", type {ty}, 0);"
            )),
            "{kept}"
        );
    }
}

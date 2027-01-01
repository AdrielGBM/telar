use super::*;

/// The parts of `line`, each marked with what it is: `[words]`, `<code>`, markup as it is.
fn marked(line: &str, is_arm: bool) -> String {
    let parts = line_parts(line, is_arm);
    let mut at = 0;
    for (range, _) in &parts {
        assert_eq!(range.start, at, "{line}: the parts cover it in order");
        at = range.end;
    }
    assert_eq!(at, line.len(), "{line}: the parts cover it");
    parts
        .iter()
        .map(|(range, part)| match part {
            LinePart::Markup => line[range.clone()].to_string(),
            LinePart::Words => format!("[{}]", &line[range.clone()]),
            LinePart::Braces => format!("<{}>", &line[range.clone()]),
        })
        .collect()
}

#[test]
fn a_line_is_cut_into_markup_words_and_code() {
    for (line, expected) in [
        (
            r#"    text "a {b} c" bold"#,
            r#"    text ["a {]<b>[} c"] bold"#,
        ),
        (r#"text "{f("x")} y""#, r#"text ["{]<f(>["x"]<)>[} y"]"#),
        (
            r#"btn label:"{a}" on:(f("b"))"#,
            r#"btn label:["{]<a>[}"] on:(f(["b"]))"#,
        ),
        (
            r#"btn a:(format!("{b} {{c}}"))"#,
            r#"btn a:(format!(["{]<b>[} {{c}}"]))"#,
        ),
        (r#"// text "{a}""#, r#"[// text "{a}"]"#),
        (r#"let a = b; // c"#, r#"let a = b; [// c]"#),
        (r#"image src:http://a.b"#, r#"image src:http://a.b"#),
        (
            r#"for a in b copies:"{f("c")}""#,
            r#"for a in b copies:["{]<f(>["c"]<)>[}"]"#,
        ),
    ] {
        let found = marked(line, false);
        assert_eq!(found.trim_end_matches("<>"), expected, "{line}");
    }
    assert_eq!(marked(r#"Some("a")"#, true), r#"Some(["a"])"#);
}

#[test]
fn the_last_part_says_what_half_a_line_leaves_open() {
    for (line, open) in [
        ("text ", LinePart::Markup),
        (r#"text "a"#, LinePart::Words),
        (r#"text "a {"#, LinePart::Braces),
        (r#"text "a {b.c"#, LinePart::Braces),
        (r#"text "a {f("x"#, LinePart::Words),
        (r#"text "a {f("x")"#, LinePart::Braces),
        (r#"text "a {b}"#, LinePart::Words),
        (r#"text "a {b}""#, LinePart::Markup),
        (r#"btn on:(format!("a"#, LinePart::Words),
        (r#"btn on:(format!("a {"#, LinePart::Braces),
        (r#"btn on:(f("a")"#, LinePart::Markup),
        ("", LinePart::Markup),
    ] {
        let (_, last) = line_parts(line, false).pop().expect("a part at least");
        assert_eq!(last, open, "{line}");
    }
}

use super::*;
use crate::ast::TextPart;
use crate::{ViewNode, parse, with_plain_code};

/// The pieces of `written`, a string of the markup that has to be read whole.
fn parts(written: &str) -> Vec<String> {
    let text = read_text(written, 0, written.len(), Braces::Code).expect("a string starts");
    assert_eq!(text.faults, [], "{written}");
    assert_eq!(text.end, written.len(), "{written} is read to its end");
    let read = text.read(written);
    read.parts()
        .into_iter()
        .map(|part| match part {
            TextPart::Words(words) => words.to_string(),
            TextPart::Code { rust, offset } => {
                assert!(
                    written[text.inside_start() + offset..].starts_with(rust),
                    "{written}: `{rust}` stands where it says"
                );
                format!("<{rust}>")
            }
        })
        .collect()
}

fn refusal(view: &str) -> crate::ParseError {
    parse(&format!("[view]\n{view}")).expect_err(view)
}

#[test]
fn the_code_in_braces_is_read_as_rust_reads_it() {
    for (written, read) in [
        (r#""{names.join(", ")}""#, vec![r#"<names.join(", ")>"#]),
        (r#""a {t!("key")} b""#, vec!["a ", r#"<t!("key")>"#, " b"]),
        (r#""{f("}")}!""#, vec![r#"<f("}")>"#, "!"]),
        (r#""{f("{")}!""#, vec![r#"<f("{")>"#, "!"]),
        (r#""{f("a \" } b")}""#, vec![r#"<f("a \" } b")>"#]),
        (r##""{f(r#"a " } b"#)}""##, vec![r##"<f(r#"a " } b"#)>"##]),
        (r#""{f(r"\d}")}""#, vec![r#"<f(r"\d}")>"#]),
        (r#""{f('}', '"')}""#, vec![r#"<f('}', '"')>"#]),
        (
            r#""{f('\'', '\n', '\\')}""#,
            vec![r#"<f('\'', '\n', '\\')>"#],
        ),
        (r#""{f(b'}', b"}")}""#, vec![r#"<f(b'}', b"}")>"#]),
        (
            r#""{f::<&'static str>()} {x}""#,
            vec!["<f::<&'static str>()>", " ", "<x>"],
        ),
        (
            r#""{if a { "x" } else { "y" }}""#,
            vec![r#"<if a { "x" } else { "y" }>"#],
        ),
        (r#""{ { { 1 } } }""#, vec!["< { { 1 } } >"]),
        (
            r#""{x /* a } " /* b */ c */ + 1}""#,
            vec![r#"<x /* a } " /* b */ c */ + 1>"#],
        ),
        (
            r#""{format!("{:?} {{}}", x)}""#,
            vec![r#"<format!("{:?} {{}}", x)>"#],
        ),
        (r#""{}""#, vec!["<>"]),
    ] {
        assert_eq!(parts(written), read, "{written}");
    }
}

#[test]
fn the_words_around_the_braces_keep_their_escapes() {
    for (written, read) in [
        (r#""a\n\t\"b\"\\ \q {x}""#, vec!["a\n\t\"b\"\\ \\q ", "<x>"]),
        (r#""{{not code}} {x}""#, vec!["{{not code}} ", "<x>"]),
        (r#""{{{x}}}""#, vec!["{{", "<x>", "}}"]),
        (r#""\\{x}""#, vec!["\\", "<x>"]),
        (r#"r"C:\n {x}""#, vec!["C:\\n ", "<x>"]),
        (r#"t"a.{b}""#, vec!["a.{b}"]),
        (r#""""#, vec![]),
    ] {
        assert_eq!(parts(written), read, "{written}");
    }
}

#[test]
fn code_written_escaped_is_refused_on_its_line_with_what_to_write() {
    let error = refusal("col\n    text \"a\"\n    text \"{t!(\\\"key\\\")}\"\n");
    assert_eq!(error.line, 4);
    assert!(
        error.message.starts_with(ESCAPED_CODE_REFUSED),
        "{}",
        error.message
    );
    assert!(
        error.message.contains(r#"write `{t!("key")}`"#),
        "{}",
        error.message
    );
}

#[test]
fn a_text_left_open_is_refused_on_its_own_line() {
    for (view, line, why) in [
        ("col\n    text \"abc\n    text \"b\"\n", 3, "unterminated"),
        ("col\n    text \"a {name\n    text \"b\"\n", 3, "braces"),
        ("col\n    text \"a {name\"\n    text \"b\"\n", 3, "braces"),
        ("col\n    text \"{f(x}\"\n    text \"b\"\n", 3, "braces"),
        ("col\n    text \"{f(\"x)}\"\n    text \"b\"\n", 3, "braces"),
        ("col\n    box label:\"{a\n        gap:4\n", 3, "braces"),
        ("col\n    text \"{x // a}\"\n    text \"b\"\n", 3, "braces"),
    ] {
        let error = refusal(view);
        assert_eq!(error.line, line, "{view}: {}", error.message);
        assert!(error.message.contains(why), "{view}: {}", error.message);
    }
}

#[test]
fn escaped_code_is_rewritten_plain() {
    for (escaped, plain) in [
        (r#""{t!(\"key\")}""#, r#""{t!("key")}""#),
        (
            r#""{a.join(\", \")} and {b.join(\"; \")}""#,
            r#""{a.join(", ")} and {b.join("; ")}""#,
        ),
        (r#""say \"{f(\"x\")}\"""#, r#""say \"{f("x")}\"""#),
        (r#""{f(\"a\\nb\")}""#, r#""{f("a\nb")}""#),
        (r#""{f(\"a\nb\")}""#, r#""{f("a\nb")}""#),
        (r#""{f(\"a\\tb\", '\\n')}""#, r#""{f("a\tb", '\n')}""#),
        (r#""{f(\"a\", '\n')}""#, r#""{f("a", '\n')}""#),
        (r#""{f('\\n')}""#, r#""{f('\n')}""#),
        (r#""{f('\\'')}""#, r#""{f('\'')}""#),
        (r#""{f(\"a\", '\"')}""#, r#""{f("a", '"')}""#),
        (r#""{f(\"say \\\"hi\\\"\")}""#, r#""{f("say \"hi\"")}""#),
        (r#""{f(r\"\\d\")}""#, r#""{f(r"\d")}""#),
        (r##""{f(r#\"a \"b\" c\"#)}""##, r##""{f(r#"a "b" c"#)}""##),
        (r#""{f(\"C:\\\\dir\")}""#, r#""{f("C:\\dir")}""#),
        (r#""{f(\"\\u{e9}\")}""#, r#""{f("\u{e9}")}""#),
        (r#""{f(\"é\")} {g(\"ñ\")}""#, r#""{f("é")} {g("ñ")}""#),
    ] {
        let source = format!("[view]\ncol\n    text {escaped} bold\n    text \"\\\"x\\\"\"\n");
        let expected = source.replace(escaped, plain);
        let converted = with_plain_code(&source);
        assert_eq!(converted, expected, "{escaped}");
        assert_eq!(with_plain_code(&converted), expected, "{plain} stays");
        parse(&converted).unwrap_or_else(|error| panic!("{plain}: {}", error.message));
    }
}

#[test]
fn code_that_needs_its_backslashes_is_left_as_it_is() {
    for written in [
        r#""{f("a\nb")}""#,
        r#""{f('\n', '\\', '\'', '"')}""#,
        r#""{f('\"')}""#,
        r#""{f("say \"hi\"")}""#,
        r#""{f("C:\\dir")}""#,
        r#""{f(r"\d")}""#,
        r#""{f("\\\"")}""#,
        r#""\{x}""#,
        r#"r"{f("\d")}""#,
    ] {
        let source = format!("[view]\ntext {written}\n");
        assert_eq!(with_plain_code(&source), source);
        parse(&source).unwrap_or_else(|error| panic!("{written}: {}", error.message));
    }
}

#[test]
fn code_no_line_of_rust_can_say_is_left_and_refused() {
    for written in [
        r#""{f(\"a\") // note\n}""#,
        r#""{f(r\"a\nb\")}""#,
        r#""{f(\"a\\\n b\")}""#,
        r#""{f(\"a")}""#,
        r#""{f(\x)}""#,
    ] {
        let source = format!("[view]\ncol\n    text {written}\n");
        assert_eq!(with_plain_code(&source), source);
        let error = parse(&source).expect_err(written);
        assert_eq!(error.line, 3, "{written}");
        assert!(
            error.message.starts_with(ESCAPED_CODE_REFUSED),
            "{written}: {}",
            error.message
        );
    }
}

#[test]
fn escaped_code_is_rewritten_wherever_a_text_has_braces() {
    let escaped = r#"[logic]
let logic = "{f(\"x\")}";

[view]
col
    // text "{f(\"x\")}"
    let kept = "{f(\"x\")}"
    box label:"{f(\"x\")}"
        alt:"{f(\"x\")}" on_press:(go("{f(\"x\")}"))
        gap:4 "{f(\"x\")}"
    for row in rows virtual row_height:32 copies:"{f(\"x\")}"
        text "{f(\"x\")}"
    match state
        "{f(\"x\")}"
            text "{f(\"x\")}"

[view "other"]
text "{f(\"x\")}"

[preview "{f(\"x\")}" args(name:"{f(\"x\")}")]
text "{f(\"x\")}"
"#;
    let plain = r#"[logic]
let logic = "{f(\"x\")}";

[view]
col
    // text "{f(\"x\")}"
    let kept = "{f(\"x\")}"
    box label:"{f("x")}"
        alt:"{f("x")}" on_press:(go("{f(\"x\")}"))
        gap:4 "{f("x")}"
    for row in rows virtual row_height:32 copies:"{f("x")}"
        text "{f("x")}"
    match state
        "{f(\"x\")}"
            text "{f("x")}"

[view "other"]
text "{f("x")}"

[preview "{f(\"x\")}" args(name:"{f(\"x\")}")]
text "{f("x")}"
"#;
    assert_eq!(with_plain_code(escaped), plain);
    parse(plain).expect("the converted file is read");
}

#[test]
fn braces_in_what_a_preview_starts_with_are_words() {
    let doc = parse("[view]\ncol\n\n[preview \"a {b\" args(name:\"{ \\\"x\\\"\")]\ncol\n")
        .expect("a preview's strings hold no code");
    let preview = &doc.previews[0];
    assert_eq!(preview.name.as_str(), "a {b");
    assert_eq!(preview.args[0].default.text(), "{ \"x\"");
}

#[test]
fn a_comment_or_a_literal_in_a_value_hides_its_brackets() {
    let doc = parse(
        "[view]\ncol\n    box on_press:(move || { // not )\n        go(')')\n    }) gap:4\n    text \"a\"\n",
    )
    .expect("the value is closed by its own bracket");
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!("an element");
    };
    assert_eq!(col.children.len(), 2);
}

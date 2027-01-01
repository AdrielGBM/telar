use super::*;
use std::str::FromStr;

fn diag(message: &str) -> Diagnostic {
    Diagnostic {
        message: message.to_string(),
        ..Default::default()
    }
}

#[test]
fn create_class_inserts_at_end_of_style() {
    let src = "[style]\nprimary: #ffffff\n\n@card\n    width: 240\n[view]\ncol @missing\n";
    let uri = Uri::from_str("file:///x.rsx").unwrap();
    let actions = code_actions(
        src,
        &uri,
        &[diag("Style class `@missing` is not defined in [style]")],
    );
    assert_eq!(actions.len(), 1);
    let CodeActionOrCommand::CodeAction(a) = &actions[0] else {
        panic!()
    };
    assert!(a.title.contains("@missing"), "title: {}", a.title);
    let edits = a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri].clone();
    assert!(
        edits[0].new_text.contains("@missing"),
        "the edit must declare the missing class: {}",
        edits[0].new_text
    );
    assert_eq!(edits[0].range.start.line, 4);
}

/// `source` with the edits applied, each from the last line up so an earlier one's lines stay where they were.
fn applied(source: &str, mut edits: Vec<TextEdit>) -> String {
    let offset = |at: Position| {
        let start: usize = source
            .split_inclusive('\n')
            .take(at.line as usize)
            .map(str::len)
            .sum();
        let line = source[start..].lines().next().unwrap_or_default();
        start + crate::text::utf16_to_byte(line, at.character)
    };
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.range.start));
    let mut out = source.to_string();
    for edit in edits {
        out.replace_range(
            offset(edit.range.start)..offset(edit.range.end),
            &edit.new_text,
        );
    }
    out
}

/// `source` once the edit offered for what it is refused for is applied, or `None` when none is offered.
fn fixed(source: &str) -> Option<String> {
    let refused = telar_parser::parse(source).expect_err("the source is refused");
    let uri = Uri::from_str("file:///x.rsx").unwrap();
    let actions = code_actions(source, &uri, &[diag(&refused.message)]);
    let action = match actions.as_slice() {
        [] => return None,
        [CodeActionOrCommand::CodeAction(action)] => action,
        _ => panic!("one edit is offered: {actions:?}"),
    };
    let edits = action.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri].clone();
    Some(applied(source, edits))
}

#[test]
fn arms_written_as_in_rust_are_rewritten_as_a_view_reads_them() {
    let fixed = fixed(
        r#"[view]
col
    match $chosen
        Category::Transport =>
            text "Transport"
        Category::Café(name) => text "{name}",
        Category::Home => { text "Home" }
        Category::Other => {
            text "Other"
        }
        Category::None => {}
    text "after"
"#,
    )
    .expect("an edit is offered");

    assert_eq!(
        fixed,
        r#"[view]
col
    match $chosen
        Category::Transport
            text "Transport"
        Category::Café(name)
            text "{name}"
        Category::Home
            text "Home"
        Category::Other
            text "Other"
        Category::None
    text "after"
"#
    );
    telar_parser::parse(&fixed).expect("what the edit leaves is a view");
}

#[test]
fn what_stands_under_the_element_after_an_arrow_stays_under_it() {
    let fixed = fixed(
        r#"[view]
col
    match $chosen
        Some(x) => col
            text "a"

            row
                text "b"
        Other(x) => button
            on_press:(go())
            text "Go"
        Nested(y) => match y
            Left => text "left"
            Right => {
                text "right"
            },
        None => // nothing chosen
            text "none"
    text "after"
"#,
    )
    .expect("an edit is offered");

    assert_eq!(
        fixed,
        r#"[view]
col
    match $chosen
        Some(x)
            col
                text "a"

                row
                    text "b"
        Other(x)
            button
                on_press:(go())
                text "Go"
        Nested(y)
            match y
                Left
                    text "left"
                Right
                    text "right"
        None
            // nothing chosen
            text "none"
    text "after"
"#
    );
    telar_parser::parse(&fixed).expect("what the edit leaves is a view");
}

#[test]
fn a_note_beside_the_brace_of_an_arm_moves_under_it_and_the_brace_that_closes_it_goes() {
    let fixed = fixed(
        "[view]\nmatch $chosen\n    Some(x) => { // note\n        text \"a\"\n    }\n    None => text \"b\"",
    )
    .expect("an edit is offered");

    assert_eq!(
        fixed,
        "[view]\nmatch $chosen\n    Some(x)\n        // note\n        text \"a\"\n    None\n        text \"b\""
    );
    telar_parser::parse(&fixed).expect("what the edit leaves is a view");
}

/// Whether the lines under `{ col` are its children or its siblings, and where a brace with something after it ends, is the author's to say.
#[test]
fn an_arm_whose_braces_cannot_be_told_apart_from_its_body_is_offered_no_edit() {
    for arm in [
        "Some(x) => { col\n        text \"a\"\n    }",
        "Some(x) => {\n        text \"a\" }",
        "Some(x) => {\n        text \"a\"\n    } // end",
        "Some(x) => { text \"a\" } // end",
        "Some(x) => { row style:{a}\n    }",
    ] {
        let source = format!("[view]\nmatch $chosen\n    {arm}\n");
        assert_eq!(fixed(&source), None, "{arm}");
    }
}

#[test]
fn no_action_for_unrelated_diagnostics() {
    let src = "[view]\ncol\n";
    let uri = Uri::from_str("file:///x.rsx").unwrap();
    assert!(
        code_actions(src, &uri, &[diag("some other error")]).is_empty(),
        "an unrelated diagnostic offers no action"
    );
}

#[test]
fn code_written_escaped_in_a_text_is_written_plain_in_every_text_at_once() {
    let source = "[view]\ncol\n    text \"{t!(\\\"a\\\")} \\\"b\\\"\"\n    text \"c\"\n    btn label:\"{f(\\\"d\\\\n\\\")}\"\n";
    assert_eq!(
        fixed(source).as_deref(),
        Some(
            "[view]\ncol\n    text \"{t!(\"a\")} \\\"b\\\"\"\n    text \"c\"\n    btn label:\"{f(\"d\\n\")}\"\n"
        )
    );
    assert_eq!(fixed("[view]\ntext \"{f(\\x)}\"\n"), None);
}

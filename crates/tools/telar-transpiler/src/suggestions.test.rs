use super::*;

/// Why `view` is refused, by the parser or in the generated code, or `None` when it generates Rust that parses.
fn refusal(view: &str) -> Option<String> {
    let code = match transpile_source(&format!("[view]\n{view}"), "demo", None, None) {
        Err(error) => return Some(error.to_string()),
        Ok(out) => out.rust_code,
    };
    if let Some((_, after)) = code.split_once("compile_error!(") {
        let literal = after.split_once(");").map_or(after, |(text, _)| text);
        let message = syn::parse_str::<syn::LitStr>(literal.trim());
        return Some(message.map_or_else(|_| after.to_string(), |text| text.value()));
    }
    syn::parse_file(&code)
        .err()
        .map(|error| format!("{error}:\n{code}"))
}

/// Refusals that spell what to write, followed to the letter: the view one refuses, what it says to write, and the view with that written. Listed by hand, so a refusal that spells something new adds its own.
#[test]
fn what_a_refusal_says_to_write_is_accepted_when_written() {
    let mut wrong = Vec::new();
    for (refused, told, followed) in [
        (
            "text (name())\n",
            r#"text "{name()}""#,
            "text \"{name()}\"\n",
        ),
        (
            "text (label(\"a\"))\n",
            r#"text "{label("a")}""#,
            "text \"{label(\"a\")}\"\n",
        ),
        (
            "text (format!(\"{:?}\", name()))\n",
            r#"text "{format!("{:?}", name())}""#,
            "text \"{format!(\"{:?}\", name())}\"\n",
        ),
        (
            "text (format!(\"{:?}\", $x))\n",
            r#"text "{format!("{:?}", $x)}""#,
            "text \"{format!(\"{:?}\", $x)}\"\n",
        ),
        (
            "text \"{label(\\\"a\\\")}\"\n",
            r#"{label("a")}"#,
            "text \"{label(\"a\")}\"\n",
        ),
        ("text \"a\" (b)\n", "{b}", "text \"a{b}\"\n"),
        ("text(b) \"a\"\n", "{b}", "text \"a{b}\"\n"),
        ("card()\n", "card", "card\n"),
        ("card(gap())\n", "card key:(gap())", "card key:(gap())\n"),
        ("row (gap())\n", "key:(gap())", "row gap:(gap())\n"),
        ("card width(300)\n", "width:(…)", "card width:(300)\n"),
        (
            "card on_press:|_| go()\n",
            "on_press:(|…| …)",
            "card on_press:(|_| go())\n",
        ),
        (
            "grid cols:some_count\n    text \"a\"\n",
            "cols:(count)",
            "grid cols:(some_count)\n    text \"a\"\n",
        ),
        ("input value:$typed\n", "value:typed", "input value:typed\n"),
        (
            "box on_key:keys\n    text \"a\"\n",
            "commands:",
            "box commands:keys\n    text \"a\"\n",
        ),
        (
            "box role:navigation on_key:keys\n    text \"a\"\n",
            "takes_focus",
            "box role:navigation takes_focus on_key:keys\n    text \"a\"\n",
        ),
        ("outlet\n", "outlet panel", "outlet panel\n"),
        (
            "col radius:\"1 2 3 4 5\"\n    text \"a\"\n",
            "two to four",
            "col radius:\"1 2 3 4\"\n    text \"a\"\n",
        ),
        (
            "box fill:linear(#ff0000)\n    text \"a\"\n",
            "linear(…)` with two or more stops separated by commas",
            "box fill:linear(#ff0000, #0000ff)\n    text \"a\"\n",
        ),
        (
            "text \"a\" font_size:fit()\n",
            "fit(60%)",
            "text \"a\" font_size:fit(60%)\n",
        ),
        (
            "box current:$here\n    text \"a\"\n",
            "role:button",
            "box role:button current:$here\n    text \"a\"\n",
        ),
        (
            "text \"a\" label:\"b\"\n",
            "a11y_label:",
            "text \"a\" a11y_label:\"b\"\n",
        ),
        (
            "children\n",
            "children props.children",
            "children props.children\n",
        ),
    ] {
        match refusal(refused) {
            Some(message) if message.contains(told) => {}
            said => wrong.push(format!("{refused}does not say `{told}`: {said:?}")),
        }
        if let Some(why) = refusal(followed) {
            wrong.push(format!(
                "{followed}is what it says to write, and is refused: {why}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

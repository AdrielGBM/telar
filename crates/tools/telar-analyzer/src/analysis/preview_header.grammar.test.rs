use std::collections::BTreeSet;
use std::path::Path;

use super::*;

/// The editor's grammar, which colors a header's options from a list of its own.
fn grammar() -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../editors/vscode/telar/syntaxes/rsx.tmLanguage.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The pattern the grammar names `rule` by.
fn pattern(grammar: &serde_json::Value, rule: &str) -> String {
    grammar["repository"][rule]["match"]
        .as_str()
        .unwrap_or_else(|| panic!("the grammar has no `{rule}` match"))
        .to_string()
}

/// The words of a `\b(one|two)…` alternation, whatever follows it.
fn alternatives(pattern: &str) -> BTreeSet<String> {
    let inner = pattern
        .strip_prefix(r"\b(")
        .and_then(|rest| rest.split_once(')'))
        .unwrap_or_else(|| panic!("`{pattern}` is no `\\b(…)` alternation"))
        .0;
    inner.split('|').map(str::to_string).collect()
}

#[test]
fn the_editor_s_grammar_colors_every_header_option_and_no_other() {
    let grammar = grammar();
    let flags: BTreeSet<String> = [PreviewOption::Animate.key().to_string()].into();
    let keyed: BTreeSet<String> = PreviewOption::ALL
        .into_iter()
        .map(|option| option.key().to_string())
        .filter(|key| !flags.contains(key))
        .collect();
    assert_eq!(alternatives(&pattern(&grammar, "preview-option")), keyed);
    assert_eq!(
        pattern(&grammar, "preview-flag"),
        format!(r"\b{}\b", PreviewOption::Animate.key())
    );
}

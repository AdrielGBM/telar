use super::*;
use std::collections::BTreeMap;

/// One table of the language's words: the key it is written under and its spellings, each with the Rust it stands for.
type Words = (&'static str, &'static [(&'static str, &'static str)]);

/// Every closed set of words the language takes: those of each tag's keys, and those a key that also takes an expression is read against.
fn every_table_of_words() -> Vec<Words> {
    let of_keys = builtin_tags()
        .iter()
        .flat_map(|(tag, _)| tag_attr_specs(tag))
        .chain(component_instance_attrs())
        .filter_map(|spec| match spec.kind? {
            ValueKind::Keywords(table)
            | ValueKind::KeywordsOrNumber(table)
            | ValueKind::KeywordsOrExpression(table) => Some((spec.key, table)),
            _ => None,
        });
    of_keys
        .chain([
            ("font_family", FONT_FAMILY_VALUES),
            ("transition", EASING_VALUES),
            ("transition", STEP_POSITION_VALUES),
            ("consumes_keys", KEY_VALUES),
            ("consumes_keys", MODIFIER_VALUES),
        ])
        .collect()
}

#[test]
fn a_value_has_one_spelling() {
    let mut twice = Vec::new();
    for (key, table) in every_table_of_words() {
        let mut spelled: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (word, rust) in table {
            spelled.entry(rust).or_default().push(word);
        }
        twice.extend(
            spelled
                .into_values()
                .filter(|words| words.len() > 1)
                .map(|words| format!("`{key}:` spells one value {}", words.join(", "))),
        );
    }
    twice.sort();
    twice.dedup();
    assert!(twice.is_empty(), "{}", twice.join("\n"));
}

/// A value of several words joins them with `_`, as a key does; a role is one word, as the web writes it.
#[test]
fn a_value_is_spelled_in_snake_case() {
    let mut otherwise: Vec<String> = every_table_of_words()
        .into_iter()
        .flat_map(|(key, table)| table.iter().map(move |(word, _)| (key, *word)))
        .filter(|(_, word)| {
            !word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
        .map(|(key, word)| format!("`{key}:{word}`"))
        .collect();
    otherwise.sort();
    otherwise.dedup();
    assert!(otherwise.is_empty(), "{}", otherwise.join("\n"));
}

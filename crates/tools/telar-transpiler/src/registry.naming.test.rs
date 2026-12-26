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

/// Every key a built-in tag or a component call takes, with the tag it is taken by.
fn every_key() -> Vec<(&'static str, AttrSpec)> {
    builtin_tags()
        .iter()
        .flat_map(|(tag, _)| {
            tag_attr_specs(tag)
                .into_iter()
                .map(move |spec| (*tag, spec))
        })
        .chain(
            component_instance_attrs()
                .into_iter()
                .map(|spec| ("a component", spec)),
        )
        .collect()
}

fn no_findings(findings: impl IntoIterator<Item = String>) {
    let findings: std::collections::BTreeSet<String> = findings.into_iter().collect();
    let findings: Vec<String> = findings.into_iter().collect();
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

/// `on_` is what the box tells its caller of, `track_` the signal it writes for them, and nothing else starts so.
#[test]
fn a_key_says_which_way_its_value_goes() {
    no_findings(every_key().into_iter().filter_map(|(_, spec)| {
        let said = match spec.key {
            key if key.starts_with("on_") => Some(Flow::Handler),
            key if key.starts_with("track_") => Some(Flow::Written),
            _ => None,
        };
        let is = match spec.flow {
            Flow::Handler | Flow::Written => Some(spec.flow),
            Flow::Bound | Flow::Reading => None,
        };
        (said != is).then(|| format!("`{}:` is {:?}", spec.key, spec.flow))
    }));
}

fn kind_name(kind: Option<ValueKind>) -> &'static str {
    match kind {
        None => "what rustc judges",
        Some(
            ValueKind::Keywords(_)
            | ValueKind::KeywordsOrNumber(_)
            | ValueKind::KeywordsOrExpression(_),
        ) => "words",
        Some(ValueKind::Number | ValueKind::Edges) => "a number",
        Some(ValueKind::Boolean) => "a yes or a no",
        Some(ValueKind::Color) => "a color",
        Some(ValueKind::Columns) => "columns",
    }
}

/// One key takes one kind of value whatever tag it is on, so what `stroke:` or `lines:` says never depends on the tag it is read on.
#[test]
fn a_key_takes_one_kind_of_value() {
    let mut kinds: BTreeMap<&str, BTreeMap<&str, Vec<&str>>> = BTreeMap::new();
    for (tag, spec) in every_key() {
        kinds
            .entry(spec.key)
            .or_default()
            .entry(kind_name(spec.kind))
            .or_default()
            .push(tag);
    }
    no_findings(
        kinds
            .into_iter()
            .filter(|(_, kinds)| kinds.len() > 1)
            .map(|(key, kinds)| format!("`{key}:` takes {kinds:?}")),
    );
}

/// The keys that name an edge of a measure no key sets on every edge at once: a box in the flow has no use for any.
const NO_EVERY_EDGE: &[&str] = &["margin", "inset", "inset_main", "inset_cross"];

/// The keys whose `_x` and `_y` are an offset or a factor along an axis, not an edge.
const ALONG_AN_AXIS: &[&str] = &["shadow", "scale", "translate", "snap"];

/// The edge `key` names, after the measure it is an edge of.
fn edge_of(key: &str) -> Option<(&str, &str)> {
    let (measure, edge) = key.rsplit_once('_').filter(|(_, last)| {
        ["top", "bottom", "left", "right", "start", "end", "x", "y"].contains(last)
    })?;
    let measure = ["_top", "_bottom"]
        .iter()
        .find_map(|side| measure.strip_suffix(side))
        .unwrap_or(measure);
    (!ALONG_AN_AXIS.contains(&measure) && key != "follow_end").then_some((measure, edge))
}

/// An edge key is the key of every edge and the edge: `pad`, `pad_top`.
#[test]
fn an_edge_key_is_the_key_of_every_edge_and_the_edge() {
    no_findings(every_key().into_iter().filter_map(|(tag, spec)| {
        let (measure, _) = edge_of(spec.key)?;
        if NO_EVERY_EDGE.contains(&measure) || tag == "a component" {
            return None;
        }
        let whole = value_kind(tag, measure);
        (kind_name(whole) != kind_name(spec.kind)).then(|| {
            format!(
                "`{tag} {}:` is an edge of `{measure}:`, which takes {}",
                spec.key,
                kind_name(whole)
            )
        })
    }));
}

/// A measure with a left and a right also has a start and an end, or a page that reads right to left could not be written once.
#[test]
fn a_side_can_follow_the_writing_direction() {
    no_findings(every_key().into_iter().filter_map(|(tag, spec)| {
        let (measure, "left" | "right") = edge_of(spec.key)? else {
            return None;
        };
        let start = format!("{measure}_start");
        attr_spec(tag, &start)
            .is_none()
            .then(|| format!("`{tag} {}:` has no `{start}:`", spec.key))
    }));
}

/// A flag names what is on: a part left out is `<part>_hidden`, never the negation of what the tag does by itself.
#[test]
fn a_flag_names_what_is_on() {
    no_findings(every_key().into_iter().filter_map(|(tag, spec)| {
        let negated = ["un", "no_", "not_", "without_", "hide_", "hides_"]
            .iter()
            .any(|affix| spec.key.starts_with(affix))
            && !spec.key.starts_with("under");
        let is_flag = match spec.kind {
            Some(ValueKind::Boolean) => true,
            Some(ValueKind::Keywords(table)) => table.iter().any(|(word, _)| word.is_empty()),
            _ => false,
        };
        (negated && is_flag).then(|| format!("`{tag} {}`", spec.key))
    }));
}

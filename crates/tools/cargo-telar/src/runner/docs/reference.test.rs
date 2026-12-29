use super::super::components::{ComponentDoc, PartDoc, PropDoc, SlotDoc};
use super::{Reference, json};

fn card() -> ComponentDoc {
    ComponentDoc {
        name: "card".into(),
        path: "crate::card::card".into(),
        doc: "A card. It holds one thing.".into(),
        layer: false,
        props: vec![PropDoc {
            name: "title".into(),
            takes: "String".into(),
            required: true,
            filled_by: None,
            default: None,
            excludes: Vec::new(),
            doc: "What it is called.".into(),
        }],
        slots: vec![SlotDoc {
            slot: Some("header".into()),
            with: None,
            doc: "Over the body.".into(),
        }],
        parts: vec![PartDoc {
            name: "footer".into(),
            doc: "The strip under it.".into(),
        }],
    }
}

fn asked(names: &[&str]) -> Result<Reference, Vec<String>> {
    let names: Vec<String> = names.iter().map(ToString::to_string).collect();
    Reference::of(vec![card()]).only(&names)
}

#[test]
fn a_tag_is_told_with_every_attribute_it_takes_and_nothing_else() {
    let scroll = asked(&["scroll"]).expect("the tag is built in");
    assert_eq!(scroll.tags.len(), 1);
    assert_eq!(scroll.components, []);
    let mut told: Vec<&str> = scroll
        .attributes
        .iter()
        .map(|attribute| attribute.name)
        .collect();
    let mut taken = scroll.tags[0].attributes.clone();
    told.sort_unstable();
    taken.sort_unstable();
    assert_eq!(told, taken);
}

#[test]
fn everything_the_language_has_is_told_without_a_name() {
    let text = asked(&[]).expect("everything is asked for").markdown();
    for (tag, _) in telar_transpiler::builtin_tags() {
        assert!(text.contains(&format!("### `{tag}`")), "{tag}");
        for spec in telar_transpiler::tag_attr_specs(tag) {
            assert!(text.contains(spec.doc), "{tag} {}", spec.key);
        }
    }
    for key in telar_transpiler::component_call_attrs() {
        assert!(text.contains(key.doc), "{}", key.key);
    }
    for keyword in telar_parser::ControlFlowKeyword::ALL {
        assert!(text.contains(&format!("### `{}`", keyword.word())));
    }
    assert!(text.contains("### `card`"));
}

#[test]
fn a_component_is_told_by_what_a_call_writes() {
    let text = asked(&["card"]).expect("the component is found").markdown();
    assert_eq!(
        text,
        "## Components\n\n### `card`\n\nA card. It holds one thing.\n\n`crate::card::card`\n\nProps:\n\n- `title`: `String`, required. What it is called.\n\nChildren:\n\n- `slot:\"header\"`. Over the body.\n\nParts:\n\n- `footer_style`. The strip under it.\n"
    );
}

#[test]
fn a_section_answers_to_its_name_without_brackets_and_a_part_to_its_own_key() {
    assert_eq!(asked(&["logic"]).expect("a section").sections.len(), 1);
    let part = asked(&["header_style"]).expect("a part's key");
    assert_eq!(part.call_keys.len(), 1);
    assert_eq!(part.attributes, []);
    let state = asked(&["hover_style"]).expect("an attribute");
    assert_eq!(state.call_keys, []);
}

#[test]
fn the_names_nothing_answers_to_are_all_said() {
    assert_eq!(
        asked(&["scroll", "scrol", "crad"]).expect_err("two are unknown"),
        ["scrol", "crad"]
    );
}

#[test]
fn an_index_holds_the_first_sentence_about_each_entry() {
    let index = asked(&["card"]).expect("the component is found").index();
    assert_eq!(index.markdown(), "## Components\n\n- `card`: A card.\n");
    let read: serde_json::Value = serde_json::from_str(&json(&index)).expect("it is JSON");
    assert_eq!(read["entries"][0]["name"], "card");
}

#[test]
fn two_components_of_one_name_are_both_listed_by_where_they_are() {
    let elsewhere = ComponentDoc {
        path: "studio::card::card".into(),
        doc: "Another card.".into(),
        ..card()
    };
    let both = Reference::of(vec![card(), elsewhere]);
    let list = both.index().markdown();
    assert!(
        list.contains("- `card` (`crate::card::card`): A card."),
        "{list}"
    );
    assert!(
        list.contains("- `card` (`studio::card::card`): Another card."),
        "{list}"
    );
}

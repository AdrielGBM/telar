use super::*;

const SRC: &str = "[style]\n@card\n    width: 240\n[view]\ncol @card\n    box @card\n";

#[test]
fn class_at_recognizes_def_and_ref() {
    assert_eq!(class_at(SRC, 1, 2).as_deref(), Some("card"));
    assert_eq!(class_at(SRC, 4, 6).as_deref(), Some("card"));
    assert_eq!(class_at(SRC, 2, 5), None);
}

#[test]
fn occurrences_cover_def_and_all_refs() {
    let ranges = class_occurrences(SRC, "card");
    let lines: Vec<u32> = ranges.iter().map(|r| r.start.line).collect();
    assert_eq!(lines, vec![1, 4, 5]);
    for r in &ranges {
        assert_eq!(r.end.character - r.start.character, 4);
    }
}

#[test]
fn component_at_recognizes_non_builtin_tags_only() {
    let src = "[view]\ncol\n    feature_card icon:\"x\"\n    text \"hi\"\n";
    assert_eq!(component_at(src, 2, 6).as_deref(), Some("feature_card"));
    assert_eq!(component_at(src, 1, 0), None);
    assert_eq!(component_at(src, 3, 4), None);
    let placed = "[view]\nview card\n[view \"card\"]\nrow\n";
    assert_eq!(component_at(placed, 1, 1), None);
}

#[test]
fn logic_at_signs_are_ignored() {
    let src = "[logic]\nlet x = foo(\"@card\");\n[view]\ncol @card\n";
    let ranges = class_occurrences(src, "card");
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].start.line, 3);
}

#[test]
fn neither_a_match_nor_its_arms_is_a_component() {
    let src = "[view]\ncol\n    match $mode\n        None\n            feature_card\n        Some(mode)\n            text \"x\"\n";
    assert_eq!(component_at(src, 2, 5), None);
    assert_eq!(component_at(src, 3, 9), None);
    assert_eq!(component_at(src, 4, 14).as_deref(), Some("feature_card"));
}

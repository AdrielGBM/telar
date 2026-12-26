use super::*;
use crate::MarkdownDocument;

fn outline(source: &str) -> Outline {
    Outline::of(MarkdownDocument::parse(source).blocks(), true, |_, _| false)
}

fn labels_in_order(source: &str) -> Vec<String> {
    let outline = outline(source);
    let said = |note: &Note| match &note.blocks.first().expect("a note says something").kind {
        BlockKind::Words(words) => words.text.to_string(),
        kind => panic!("{kind:?}"),
    };
    outline.notes.iter().map(said).collect()
}

#[test]
fn footnotes_are_numbered_as_they_are_first_referred_to_wherever_that_is() {
    let source = "[^late]: Late.\n\n- One[^a]\n\n> Two[^b] and one again[^a]\n\n| Head[^c] |\n| --- |\n| Cell[^late] |\n\n[^c]: C.\n[^b]: B.\n[^a]: A.\n";
    assert_eq!(labels_in_order(source), ["A.", "B.", "C.", "Late."]);
}

#[test]
fn a_footnote_only_another_refers_to_follows_and_one_nobody_does_is_last() {
    let source = "One[^a]\n\n[^idle]: Idle.\n\n[^a]: See[^b]\n\n[^b]: B.\n";
    assert_eq!(labels_in_order(source), ["Seeb", "B.", "Idle."]);
    let outline = outline(source);
    let referred: Vec<bool> = outline.notes.iter().map(Note::is_referred_to).collect();
    assert_eq!(referred, [true, true, false]);
}

#[test]
fn a_title_is_named_by_its_words_and_told_from_one_that_says_the_same() {
    let document = MarkdownDocument::parse(
        "# What's *new*, in 2.4?\n\n> ## Ícono_uno\n\n## Setup\n\n## Setup\n",
    );
    let outline = Outline::of(document.blocks(), true, |_, _| false);
    for name in ["whats-new-in-24", "ícono_uno", "setup", "setup-1"] {
        assert!(outline.has_title(name), "{name}");
    }
    assert_eq!(
        outline.title(document.blocks()[0].id).map(|name| &**name),
        Some("whats-new-in-24")
    );
    assert!(!Outline::of(document.blocks(), false, |_, _| false).has_title("setup"));
}

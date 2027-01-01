use super::*;

const SAID: &str = "no field `label` on type `ReadSignal<Todo>`";

/// What is advised for the line of `source` holding `marker`.
fn advised(source: &str, marker: &str) -> Option<String> {
    let line = source
        .lines()
        .position(|line| line.contains(marker))
        .expect("the marked line is there");
    reading_advice(source, line + 1, SAID)
}

#[test]
fn a_loops_name_written_for_its_value_is_told_to_read_it() {
    let source = "[view]\ncol\n    for todo in $todos key todo.id\n        row\n            text \"{todo.label}\"\n";
    assert_eq!(
        advised(source, "text").as_deref(),
        Some("`todo` is a reading of the item: write `$todo.label`")
    );
}

#[test]
fn a_name_of_a_loops_pattern_and_one_cloned_out_are_read_bare() {
    let source = "[view]\ncol\n    for (at, file) in files() key *at\n        attachment file:(file.clone()) at:$at\n";
    assert_eq!(
        advised(source, "attachment").as_deref(),
        Some("`file` is a reading of the item: write `$file`")
    );
}

#[test]
fn what_a_reactive_branch_binds_is_told_to_be_read() {
    let source = "[view]\ncol\n    if let Some(note) = $props.note\n        text \"{note}\"\n    match $state\n        State::Ready(user)\n            text \"{user.name}\"\n";
    assert_eq!(
        advised(source, "{note}").as_deref(),
        Some("`note` is a reading of what its branch matched: write `$note`")
    );
    assert_eq!(
        advised(source, "{user.name}").as_deref(),
        Some("`user` is a reading of what its branch matched: write `$user.name`")
    );
}

#[test]
fn a_preview_and_a_named_view_are_read_as_the_view_is() {
    let source = "[view]\nview row_of\n\n[view \"row_of\"]\nfor name in $names key *name\n    text \"{name}\"\n\n[preview \"Names\" args(all:signal(vec![1]))]\nfor one in $all\n    text \"n {one}\"\n";
    assert!(advised(source, "{name}").is_some());
    assert!(advised(source, "{one}").is_some());
}

#[test]
fn a_line_that_reads_its_names_or_names_a_value_is_left_to_rustc() {
    let source = "[view]\ncol\n    for todo in $todos key todo.id\n        text \"{$todo.label}\"\n        let todo = todo.peek()\n        label_of todo:todo\n    for step in STEPS\n        text \"{step}\"\n    for note in $notes\n        text \"a note: {words}\"\n";
    for marker in ["{$todo.label}", "let todo", "label_of", "{step}", "{words}"] {
        assert_eq!(advised(source, marker), None, "{marker}");
    }
}

#[test]
fn an_error_that_names_no_reading_is_left_to_rustc() {
    let source = "[view]\ncol\n    for todo in $todos key todo.id\n        text \"{todo.label}\"\n";
    assert_eq!(
        reading_advice(source, 4, "cannot find function `row`"),
        None
    );
}

#[test]
fn the_words_of_a_string_in_the_code_of_a_text_are_no_reading() {
    let source = "[view]\ncol\n    for todo in $todos key todo.id\n        text \"{t!(\"todo\", of = todo.label)}\"\n        text \"{t!(\"todo\", of = $todo.label)}\"\n";
    assert_eq!(
        advised(source, "= todo").as_deref(),
        Some("`todo` is a reading of the item: write `$todo.label`")
    );
    assert_eq!(advised(source, "= $todo"), None);
}

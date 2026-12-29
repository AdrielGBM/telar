use telar_parser::ControlFlowKeyword;

use super::{LanguageForm, SECTIONS, statement};

fn transpiles(source: &str) {
    if let Err(error) = crate::transpile_source(source, "demo", None, None) {
        panic!("{source}\n{error}");
    }
}

#[test]
fn a_file_of_every_section_as_it_is_told_transpiles() {
    let body = |section: &LanguageForm| match section.name {
        "[logic]" => "let name = signal(1);",
        "[style]" => "@name\n    fill:#fff",
        "[view]" => "box @name\n    view name",
        "[view \"name\"]" => "text \"x\"",
        "[previews]" => "Prose.",
        "[preview]" => "text \"x\"",
        "[play]" => "canvas.get_by_text(\"x\");",
        other => panic!("`{other}` is told and not tried here"),
    };
    let file: Vec<String> = SECTIONS
        .iter()
        .map(|section| format!("{}\n{}\n", section.form.replace(" …", ""), body(section)))
        .collect();
    transpiles(&file.join("\n"));
}

#[test]
fn every_statement_transpiles_with_and_without_what_may_be_left_out() {
    let uses = |keyword| match keyword {
        ControlFlowKeyword::If => &[
            "if $open\n        text \"x\"",
            "if let Some(name) = $value\n        text \"{$name}\"",
        ][..],
        ControlFlowKeyword::Else => &[
            "if $open\n        text \"x\"\n    else\n        text \"y\"",
            "if $open\n        text \"x\"\n    else if $shut\n        text \"y\"",
        ],
        ControlFlowKeyword::For => &[
            "for item in $items\n        text \"x\"",
            "for item in $items key item.id gap:4\n        text \"x\"",
            "for item in $items key item.id virtual row_height:20 overscan:40 rows:list copies:\"x\"\n        text \"x\"",
            "for item in $items virtual estimated_height:20\n        text \"x\"",
            "for item in $items key item.id virtual over:rows overscan:40 group:(item.group()) keep:$cursor motion:motion\n        text \"x\"",
        ],
        ControlFlowKeyword::Match => &[
            "match $value\n        Some(name)\n            text \"{$name}\"\n        None\n            text \"x\"",
            "match $value as held key held.id swap\n        _\n            text \"x\"",
        ],
        ControlFlowKeyword::Let => &["let wide = 4\n    text \"{wide}\""],
    };
    for keyword in ControlFlowKeyword::ALL {
        let told = statement(keyword);
        assert!(told.form.starts_with(told.name), "{}", told.form);
        for used in uses(keyword) {
            transpiles(&format!("[view]\nscroll height:100\n    {used}\n"));
        }
    }
}

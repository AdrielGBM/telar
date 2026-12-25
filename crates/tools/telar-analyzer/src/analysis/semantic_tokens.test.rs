use serde_json::json;

use super::*;

/// The tokens an editor decodes from `src` against the legend, one per token: `line:column text type[.modifier…]`.
fn editor_tokens(src: &str) -> Vec<String> {
    let (types, modifiers) = (token_types(), token_modifiers());
    let lines: Vec<Vec<u16>> = src
        .lines()
        .map(|line| line.encode_utf16().collect())
        .collect();
    let (mut line, mut column) = (0usize, 0usize);
    semantic_tokens(src)
        .into_iter()
        .map(|token| {
            line += token.delta_line as usize;
            column = match token.delta_line {
                0 => column + token.delta_start as usize,
                _ => token.delta_start as usize,
            };
            let text =
                String::from_utf16_lossy(&lines[line][column..column + token.length as usize]);
            let mut kind = types[token.token_type as usize].as_str().to_string();
            for (bit, modifier) in modifiers.iter().enumerate() {
                if token.token_modifiers_bitset & (1 << bit) != 0 {
                    kind = format!("{kind}.{}", modifier.as_str());
                }
            }
            format!("{line}:{column} {text} {kind}")
        })
        .collect()
}

#[test]
fn a_read_a_handle_a_plain_local_and_a_prop_handle_each_get_their_own_token() {
    let src = "\
[logic]
pub struct Props {
    pub label: Reactive<String>,
    pub size: Size,
}
let count = signal(0);
let name = \"x\";
[view]
col
    text \"{$count}\"
    stepper value:count label:name
    chip label:props.label size:props.size
    text \"{$props.label}\"
";
    assert_eq!(
        editor_tokens(src),
        vec![
            "8:0 col keyword",
            "9:4 text keyword",
            "9:11 $count variable.reactive",
            "10:4 stepper function",
            "10:18 count variable.reactive.handle",
            "11:4 chip function",
            "11:15 props.label variable.reactive.handle",
            "12:4 text keyword",
            "12:11 $props.label variable.reactive",
        ]
    );
}

#[test]
fn classifies_tags_and_classes() {
    let src = "[style]\n@card\n[view]\ncol @card\n    feature_card icon:\"x\"\n";
    assert_eq!(
        editor_tokens(src),
        vec![
            "1:0 @card class",
            "3:0 col keyword",
            "3:4 @card class",
            "4:4 feature_card function",
        ]
    );
}

#[test]
fn a_preview_header_marks_its_options_and_args() {
    let src = "[view]\ncol\n[previews \"Forms/Box\" layout:centered]\nProse.\n[preview \"A\" signals(agree:false) args(tone:Tone::Ink) controls(agree:toggle) matrix:(dir:[ltr rtl])]\nbox\n";
    assert_eq!(
        editor_tokens(src),
        vec![
            "1:0 col keyword",
            "2:22 layout property",
            "4:13 signals property",
            "4:21 agree variable.reactive",
            "4:34 args property",
            "4:39 tone variable",
            "4:55 controls property",
            "4:64 agree variable.reactive",
            "4:78 matrix property",
            "4:86 dir property",
            "5:0 box keyword",
        ]
    );
}

/// A handle written to in a handler is named bare as much as one handed on, and a preview's `signals(…)` are handles in its body while its `args(…)` are not.
#[test]
fn a_preview_arg_is_a_handle_in_its_body_and_a_value_is_not() {
    let src = "[view]\ncol\n[preview \"A\" signals(open:false) args(tone:Tone::Ink)]\ndialog open:open tone:tone on_close:(|| open.set(false))\n";
    let handles: Vec<String> = editor_tokens(src)
        .into_iter()
        .filter(|token| token.starts_with("3:"))
        .collect();
    assert_eq!(
        handles,
        vec![
            "3:0 dialog function",
            "3:12 open variable.reactive.handle",
            "3:40 open variable.reactive.handle",
        ]
    );
}

#[test]
fn a_loop_over_a_reading_binds_a_handle_and_its_key_sees_the_value() {
    let src = "\
[logic]
let todos = signal(Vec::new());
let todo = signal(0);
[view]
col
    for todo in $todos
        row done:todo
    for todo in $todos key todo.id
        row done:todo
    row done:todo
";
    assert_eq!(
        editor_tokens(src),
        vec![
            "4:0 col keyword",
            "5:8 todo variable.reactive.handle",
            "5:16 $todos variable.reactive",
            "6:8 row keyword",
            "6:17 todo variable.reactive.handle",
            "7:8 todo variable.reactive.handle",
            "7:16 $todos variable.reactive",
            "8:8 row keyword",
            "8:17 todo variable.reactive.handle",
            "9:4 row keyword",
            "9:13 todo variable.reactive.handle",
        ]
    );
}

#[test]
fn neither_a_match_nor_its_arms_is_a_tag_and_an_arm_binds_handles() {
    let src = "\
[logic]
let mode = signal(None);
[view]
col
    match $mode as mode key mode.is_some()
        None
            feature_card
        Some(mode) if mode > 1
            text \"{mode}\"
";
    assert_eq!(
        editor_tokens(src),
        vec![
            "3:0 col keyword",
            "4:10 $mode variable.reactive",
            "6:12 feature_card function",
            "7:13 mode variable.reactive.handle",
            "8:12 text keyword",
            "8:19 mode variable.reactive.handle",
        ]
    );
}

#[test]
fn a_continuation_line_marks_its_classes_reads_and_handles_and_no_tag() {
    let src = "[logic]\nlet open = signal(false);\n[style]\n@card\n[view]\nrow gap:4\n        toggled:open @card\n        fill:$theme.accent\n        disabled:(off()) hover_style(fill:red)\n    text \"x\"\n";
    assert_eq!(
        editor_tokens(src),
        vec![
            "3:0 @card class",
            "5:0 row keyword",
            "6:16 open variable.reactive.handle",
            "6:21 @card class",
            "7:13 $theme variable.reactive",
            "9:4 text keyword",
        ]
    );
}

#[test]
fn the_legend_is_adopted_into_an_advertised_one_and_tokens_follow_it() {
    let mut legend = json!({
        "tokenTypes": ["comment", "variable", "keyword"],
        "tokenModifiers": ["declaration", "reactive"],
    });
    let adopted = AdoptedLegend::adopt(&mut legend).unwrap();
    assert_eq!(
        legend,
        json!({
            "tokenTypes": ["comment", "variable", "keyword", "function", "class", "property"],
            "tokenModifiers": ["declaration", "reactive", "handle"],
        })
    );
    let mut handle =
        semantic_tokens("[logic]\nlet open = signal(false);\n[view]\nrow toggled:open\n")
            .pop()
            .unwrap();
    adopted.translate(&mut handle);
    assert_eq!(
        (handle.token_type, handle.token_modifiers_bitset),
        (1, 0b110)
    );
}

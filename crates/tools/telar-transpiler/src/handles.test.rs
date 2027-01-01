use super::*;

/// The text of every handle `src` names bare in markup, with its 0-based line.
fn handles(src: &str) -> Vec<(u32, &str)> {
    bare_handles(src)
        .into_iter()
        .map(|range| (src[..range.start].matches('\n').count() as u32, &src[range]))
        .collect()
}

fn binding_at(src: &str, line: u32, cursor: usize) -> Option<Binding> {
    occurrence_at(src, line, cursor).map(|occurrence| occurrence.binding)
}

/// Every place the binding at `line`:`cursor` is named, as `line:byte`, and the text each names.
fn named(src: &str, line: u32, cursor: usize) -> Vec<String> {
    let lines: Vec<&str> = src.lines().collect();
    let binding = binding_at(src, line, cursor).expect("a binding under the cursor");
    occurrences_of(src, &binding)
        .into_iter()
        .map(|occurrence| {
            let text = &lines[occurrence.line as usize][occurrence.name()];
            format!("{}:{} {text}", occurrence.line, occurrence.name().start)
        })
        .collect()
}

#[test]
fn a_logic_binding_is_a_handle_by_its_constructor_or_its_written_type() {
    let src = "\
[logic]
let open = signal::<bool>(false);
let twice = memo(move || 2);
let selected: Binding<bool> = props
    .selected;
let shade = Reactive::of(move || 1);
let total = memo(move || open.get() as u8);
let line: telar::RwSignal<Option<u8>> = make();
let maybe: Option<Memo<u8>> = None;
let plain: Vec<u8> = Vec::new();
let reactive_name = 5;
[view]
row a:open b:twice c:selected d:shade e:total f:line g:maybe h:plain i:reactive_name
";
    let names: Vec<&str> = handles(src).into_iter().map(|(_, text)| text).collect();
    assert_eq!(
        names,
        vec![
            "open", "twice", "selected", "shade", "total", "line", "maybe"
        ]
    );
}

#[test]
fn a_handle_is_one_however_many_lines_declare_it() {
    let src = "\
[logic]
pub struct Props {
    #[props(into)] pub shown:
        Reactive<bool>, pub picked: RwSignal<
        u8,
    >,
}
let open: RwSignal<bool>
    = make();
let twice =
    memo(move || 2);
let (
    open_at,
    plain,
) = pair();
[view]
row a:open b:twice c:props.shown d:props.picked e:plain
";
    let names: Vec<&str> = handles(src).into_iter().map(|(_, text)| text).collect();
    assert_eq!(names, vec!["open", "twice", "props.shown", "props.picked"]);
}

#[test]
fn a_prop_is_a_handle_by_its_declared_type_and_only_in_the_component_views() {
    let src = "\
[logic]
pub struct Props {
    /// What the row says.
    #[props(into)]
    pub label: Reactive<String>,
    pub note: Option<Reactive<String>>,
    pub checked: telar::Binding<bool>,
    pub side: Side = Side::Below,
    pub style: Style,
}
[view]
row a:props.label b:props.note c:props.checked d:props.side e:props.style f:(props.label.clone())
[view \"part\"]
text props.label
[preview \"A\"]
row a:props.label
";
    assert_eq!(
        handles(src),
        vec![
            (11, "props.label"),
            (11, "props.note"),
            (11, "props.checked"),
            (11, "props.label"),
            (13, "props.label"),
        ]
    );
}

#[test]
fn a_props_struct_with_no_fields_takes_none_of_the_structs_after_it() {
    for declared in [
        "pub struct Props;",
        "pub struct Props {}",
        "pub struct Props(u8);",
    ] {
        let src = format!(
            "[logic]\n{declared}\nstruct Row {{\n    label: Reactive<String>,\n}}\n[view]\ntext props.label\n"
        );
        assert_eq!(handles(&src), vec![], "{declared}");
    }
}

#[test]
fn a_prop_is_found_whichever_way_its_struct_is_laid_out() {
    for declared in [
        "pub struct Props { pub label: Reactive<String> }",
        "pub struct Props<T>\nwhere\n    T: Clone, // {\n{\n    pub label: Reactive<T>,\n}",
    ] {
        let src = format!("[logic]\n{declared}\n[view]\ntext props.label\n");
        let view = src.lines().count() as u32 - 1;
        assert_eq!(handles(&src), vec![(view, "props.label")], "{declared}");
    }
}

#[test]
fn a_name_the_view_binds_to_a_value_hides_a_handle_of_the_same_name() {
    let src = "\
[logic]
let open = signal(false);
[view]
col
    if let Some(open) = maybe()
        checkbox selected:open
    else
        checkbox selected:open
    match mode()
        Mode::Open(open)
            checkbox selected:open
        _
            checkbox selected:open
    checkbox selected:open
    let open = 1;
    checkbox selected:open
";
    let lines: Vec<u32> = handles(src).into_iter().map(|(line, _)| line).collect();
    assert_eq!(lines, vec![7, 12, 13]);
}

#[test]
fn a_name_a_loop_or_a_branch_reads_is_named_by_its_pattern_its_key_its_guard_and_its_body() {
    let src = "\
[view]
col
    for (at, todo) in $todos key todo.id
        checkbox label:$todo.label at:at
    if let Some(note) = $note
        text \"{$note}\"
    match $mode as mode key mode.is_some()
        Some(mode) if mode > 1
            text \"{$mode}\"
";
    assert_eq!(
        named(src, 3, 24),
        vec!["2:13 todo", "2:33 todo", "3:24 todo"]
    );
    assert_eq!(named(src, 5, 16), vec!["4:16 note", "5:16 note"]);
    assert_eq!(
        named(src, 8, 20),
        vec!["7:13 mode", "7:22 mode", "8:20 mode"]
    );
    assert_eq!(
        handles(src),
        vec![(2, "at"), (2, "todo"), (3, "at"), (4, "note"), (7, "mode")]
    );
}

#[test]
fn a_word_that_opens_a_clause_is_not_the_handle_of_its_name() {
    let src = "[logic]\nlet swap = signal(0);\nlet key = signal(0);\n[view]\ncol\n    match $swap key $key swap\n        _\n            text \"x\"\n";
    assert_eq!(handles(src), []);
}

#[test]
fn a_view_let_of_a_reactive_constructor_binds_a_handle_from_its_own_name_on() {
    let src = "[view]\ncol\n    let doubled = memo(move || $count * 2);\n    text value:doubled\n";
    assert_eq!(handles(src), vec![(2, "doubled"), (3, "doubled")]);
}

/// A closure's parameter has the type the compiler gives it, which the document does not state, so it is never taken for a handle on its own.
#[test]
fn a_closure_parameter_is_not_a_handle() {
    let src = "[view]\nslider on_change:(|value| apply(value))\n";
    assert_eq!(handles(src), vec![]);
}

#[test]
fn a_logic_signal_is_named_by_its_declaration_its_rust_uses_its_reads_and_its_handles() {
    let src = "[logic]\nlet agree = signal(false);\nlet shown = settings.agree;\n[view]\ncol\n    checkbox selected:agree on_toggle:(|| agree.set(true))\n    text \"{$agree} agree\"\n    box agree:1 label.agree\n";
    let expected = vec!["1:4 agree", "5:22 agree", "5:42 agree", "6:12 agree"];
    assert_eq!(named(src, 1, 5), expected, "from the declaration");
    assert_eq!(named(src, 5, 23), expected, "from a handle");
    assert_eq!(named(src, 6, 11), expected, "from the `$` of a read");
    assert_eq!(binding_at(src, 7, 9), None, "an attribute key is no name");
    assert_eq!(binding_at(src, 2, 22), None, "a field is no name");
}

#[test]
fn the_rust_before_any_header_binds_as_logic_does() {
    let src = "let open = signal(false);\n[view]\nrow toggled:open\n";
    assert_eq!(named(src, 2, 13), vec!["0:4 open", "2:12 open"]);
    assert_eq!(handles(src), vec![(2, "open")]);
}

#[test]
fn a_typed_let_is_named_wherever_its_handle_is() {
    let src = "[logic]\nlet selected: Binding<bool> = make();\n[view]\ncheckbox selected:selected label:\"x\"\n        on_toggle:(|| selected.set(true))\n";
    assert_eq!(
        named(src, 3, 19),
        vec!["1:4 selected", "3:18 selected", "4:22 selected"]
    );
}

#[test]
fn a_prop_handle_is_named_by_its_declaration_its_rust_uses_its_reads_and_its_handles() {
    let src = "[logic]\npub struct Props {\n    pub label: Reactive<String>,\n}\nlet shown = props.label.clone();\n[view]\ncol\n    chip label:props.label\n    text \"{$props.label}\"\n";
    let expected = vec!["2:8 label", "4:18 label", "7:21 label", "8:18 label"];
    assert_eq!(named(src, 7, 16), expected, "from `props.` of a handle");
    assert_eq!(named(src, 2, 9), expected, "from the declaration");
    assert_eq!(named(src, 8, 12), expected, "from a read");
    let binding = binding_at(src, 7, 16).unwrap();
    assert_eq!(binding.origin, Origin::Prop);
}

#[test]
fn a_keyless_loop_row_is_named_within_its_loop_only() {
    let src = "[logic]\nlet todos = signal(Vec::new());\nlet todo = signal(0);\n[view]\ncol\n    for todo in $todos\n        row done:todo\n        text \"{$todo}\"\n    row done:todo\n";
    assert_eq!(
        named(src, 6, 18),
        vec!["5:8 todo", "6:17 todo", "7:16 todo"]
    );
    assert_eq!(
        named(src, 8, 14),
        vec!["2:4 todo", "8:13 todo"],
        "the logic signal outside the loop"
    );
    assert_eq!(binding_at(src, 6, 18).unwrap().origin, Origin::Markup(5));
}

const PREVIEWS: &str = "[logic]\nlet on = signal(false);\n[view]\ncol\n    text \"{$on}\"\n[preview \"A\" signals(on:true) controls(on:toggle)]\ncol\n    text \"{$on}\"\n    toggle on:on\n[preview \"B\" signals(other:1) args(tone:Tone::Ink)]\ncol\n    text \"{$on}\"\n    chip tone:tone\n";

#[test]
fn a_signal_is_named_in_its_header_and_its_own_body() {
    let expected = vec!["5:21 on", "5:39 on", "7:12 on", "8:14 on"];
    assert_eq!(named(PREVIEWS, 7, 13), expected);
    assert_eq!(named(PREVIEWS, 5, 22), expected, "from the declaration");
}

#[test]
fn a_preview_sees_neither_the_logic_nor_the_props_of_the_component() {
    assert_eq!(named(PREVIEWS, 4, 13), vec!["1:4 on", "4:12 on"]);
    assert_eq!(binding_at(PREVIEWS, 11, 12), None);
}

#[test]
fn an_arg_the_body_holds_as_a_value_is_named_as_one() {
    let binding = binding_at(PREVIEWS, 12, 15).unwrap();
    assert_eq!(binding.holds, Holds::Value);
    assert_eq!(named(PREVIEWS, 12, 15), vec!["9:35 tone", "12:14 tone"]);
}

/// A named view's name is the file's, and what it is handed is its own body's.
#[test]
fn a_named_view_is_named_by_its_header_and_its_placements_and_its_values_in_its_body() {
    let src = "\
[logic]
let card = signal(1);
[view]
col
    view card with:(\"a\", card)
    view card with:(\"b\", card)
    text \"{label}\"
[view \"card\" with:(label: &'static str, value: RwSignal<u8>)]
row
    text \"{label} {$value}\"
";
    assert_eq!(named(src, 4, 10), ["4:9 card", "5:9 card", "7:7 card"]);
    assert_eq!(named(src, 1, 5), ["1:4 card", "4:25 card", "5:25 card"]);
    assert_eq!(named(src, 9, 13), ["7:19 label", "9:11 label"]);
    assert_eq!(named(src, 9, 20), ["7:40 value", "9:20 value"]);
    assert_eq!(readable_at(src, 9), ["card", "value"]);
    assert_eq!(binding_at(src, 6, 12), None);
}

#[test]
fn a_dollar_reads_what_is_in_scope_where_it_is_written() {
    let src = "[logic]\nlet count = signal(0);\nlet name = \"x\";\n[view]\ncol\n    for row in $rows\n        text \"{$row}\"\n    text \"x\"\n[preview \"A\" signals(agree:false) args(tone:Tone::Ink)]\ncheckbox selected:$agree\n";
    assert_eq!(readable_at(src, 6), vec!["count", "row"]);
    assert_eq!(readable_at(src, 7), vec!["count"]);
    assert_eq!(readable_at(src, 9), vec!["agree"]);
}

#[test]
fn a_handle_is_found_by_its_bytes_past_text_of_any_width_and_either_line_ending() {
    let src = "[logic]\r\nlet open = signal(false);\r\n[view]\r\ncol\r\n    // ¿Está abierto? 日本\r\n    dialog title:\"¿Sí?\" open:open\r\n";
    assert_eq!(handles(src), vec![(5, "open")]);
}

#[test]
fn the_code_of_a_text_names_its_bindings_past_the_strings_it_holds() {
    let src = "[logic]\nlet open = signal(1);\nlet other = signal(1);\n[view]\ntext \"{f(\"open } open\", $open)} open {g('\"', other)}\" a:open\n";
    assert_eq!(named(src, 1, 4), ["1:4 open", "4:25 open", "4:56 open"]);
    assert_eq!(named(src, 2, 4), ["2:4 other", "4:45 other"]);
}

use super::*;

/// Each stretch as `line text Kind`.
fn shown(source: &str, highlights: Vec<Highlight>) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    highlights
        .into_iter()
        .map(|highlight| {
            let text = &lines[highlight.line as usize][highlight.bytes];
            format!("{} {text} {:?}", highlight.line, highlight.kind)
        })
        .collect()
}

fn rsx(source: &str) -> Vec<String> {
    shown(source, highlight_rsx(source))
}

fn rust(source: &str) -> Vec<String> {
    shown(source, highlight_rust(source))
}

#[test]
fn the_words_that_open_a_clause_are_keywords_and_a_name_spelled_like_one_is_not() {
    let source = "[view]\nfor key in keys key key.id\n    row\nmatch $key as k key swap swap\n    _\n        row\nmatch swap\n    _\n        row\n";
    let words: Vec<String> = rsx(source)
        .into_iter()
        .filter(|shown| shown.ends_with("Keyword"))
        .collect();
    assert_eq!(
        words,
        [
            "1 in Keyword",
            "1 key Keyword",
            "3 as Keyword",
            "3 key Keyword",
            "3 swap Keyword",
        ]
    );
}

#[test]
fn each_zone_of_a_component_is_read_as_what_is_written_there() {
    let source = "\
[logic]
/// Counts.
let count = signal(0);
[style]
@card: pad:8
[view]
col @card gap:4 fill:$theme.surface
    // the total
    if $count > 0
        text \"{$props.label} {count}\" lines:1 ellipsis
    else
        tag tone:danger label:t\"empty\"
[preview \"Default\"]
counter
";
    assert_eq!(
        rsx(source),
        [
            "0 [logic] Header",
            "1 /// Counts. Comment",
            "2 let Keyword",
            "2 signal Function",
            "2 0 Number",
            "3 [style] Header",
            "4 @card Class",
            "4 pad Attribute",
            "4 8 Number",
            "5 [view] Header",
            "6 col Tag",
            "6 @card Class",
            "6 gap Attribute",
            "6 4 Number",
            "6 fill Attribute",
            "6 $theme Read",
            "7 // the total Comment",
            "8 if ControlFlow",
            "8 $count Read",
            "8 0 Number",
            "9 text Tag",
            "9 \"{ String",
            "9 $props.label Read",
            "9 } { String",
            "9 }\" String",
            "9 lines Attribute",
            "9 1 Number",
            "9 ellipsis Attribute",
            "10 else ControlFlow",
            "11 tag Tag",
            "11 tone Attribute",
            "11 label Attribute",
            "11 t\"empty\" String",
            "12 [preview \"Default\"] Header",
            "13 counter Tag",
        ]
    );
}

#[test]
fn a_value_s_rust_runs_on_over_the_lines_its_brackets_hold_open() {
    let source = "\
[view]
text \"x\" a11y_label:(match $mode {
        Some(Mode::Dark) => \"dark\",
        _ => String::new(),
    }) wrap
";
    assert_eq!(
        rsx(source),
        [
            "0 [view] Header",
            "1 text Tag",
            "1 \"x\" String",
            "1 a11y_label Attribute",
            "1 match Keyword",
            "1 $mode Read",
            "2 Some Function",
            "2 Mode Type",
            "2 Dark Type",
            "2 \"dark\" String",
            "3 String Type",
            "3 new Function",
            "4 wrap Attribute",
        ]
    );
}

#[test]
fn neither_a_match_arm_nor_a_continuation_line_opens_with_a_tag() {
    let source = "\
[view]
match $mode
    None
        row gap:4
                align:center
";
    assert_eq!(
        rsx(source),
        [
            "0 [view] Header",
            "1 match ControlFlow",
            "1 $mode Read",
            "2 None Type",
            "3 row Tag",
            "3 gap Attribute",
            "3 4 Number",
            "4 align Attribute",
        ]
    );
}

#[test]
fn a_unit_and_a_percentage_belong_to_their_number_and_a_directive_s_list_reads_as_attributes() {
    let source = "[view]\nbox width:100% font_size:(1.5 * SCALE)em hover_style(fill:#ff8800) transition(fill 250ms)\n";
    assert_eq!(
        rsx(source),
        [
            "0 [view] Header",
            "1 box Tag",
            "1 width Attribute",
            "1 100% Number",
            "1 font_size Attribute",
            "1 1.5 Number",
            "1 hover_style Attribute",
            "1 fill Attribute",
            "1 #ff8800 Number",
            "1 transition Attribute",
            "1 fill Attribute",
            "1 250ms Number",
        ]
    );
}

#[test]
fn prose_and_a_style_property_read_as_written() {
    let source =
        "[style]\npub @chip\n    radius: 6\n[previews \"Chips\"]\nA chip, with $5 of prose.\n";
    assert_eq!(
        rsx(source),
        [
            "0 [style] Header",
            "1 pub Keyword",
            "1 @chip Class",
            "2 radius Attribute",
            "2 6 Number",
            "3 [previews \"Chips\"] Header",
        ]
    );
}

#[test]
fn rust_keeps_its_literals_comments_and_attributes_whole_across_lines() {
    let source = "#[derive(Clone)]\nfn draw<'a>(s: &'a str) {\n    /* one\n    two */\n    let raw = r#\"a \"quote\"\"#;\n    let c = '\\n';\n    println!(\"{}\", 0x1f + 2.5e3 + t.0);\n}\n";
    assert_eq!(
        rust(source),
        [
            "0 #[derive(Clone)] Attribute",
            "1 fn Keyword",
            "1 draw Function",
            "2 /* one Comment",
            "3     two */ Comment",
            "4 let Keyword",
            "4 r#\"a \"quote\"\"# String",
            "5 let Keyword",
            "5 '\\n' String",
            "6 println! Function",
            "6 \"{}\" String",
            "6 0x1f Number",
            "6 2.5e3 Number",
        ]
    );
}

#[test]
fn an_attribute_opened_inside_another_is_part_of_it_however_many_there_are() {
    assert_eq!(
        rust("#[a(#[b])] let"),
        ["0 #[a(#[b])] Attribute", "0 let Keyword"]
    );

    let open = "#[".repeat(20_000);
    assert_eq!(rust(&open), [format!("0 {open} Attribute")]);
}

const RUST: &str = "\
#![allow(dead_code)]
/* a note
   over two lines */
#[derive(
    Clone,
)]
struct Point {
    x: f32,
}

fn
named(at: Point) -> &'static str {
    let half = 1.5; // half
    let nested = at.x.0;
    r#\"raw
let not = code\"#
}
";

const RSX: &str = "\
[logic]
let count = signal(0);
[style]
@card: pad:8
[view]
match $state
    State::Empty =>
        text \"none\"
    _ =>
        text \"{count}\" tone:(Tone::Ink)
[preview \"Default\"]
counter
";

type Found = Vec<(Range<usize>, SyntaxKind)>;
type Read = fn(&str, usize, &mut SyntaxStep<'_>) -> ControlFlow<()>;

/// What a reading from `from` finds up to each place it tells, with that place.
fn told(source: &str, read: Read, from: usize) -> Vec<(Found, usize)> {
    let mut told = Vec::new();
    let answer = read(source, from, &mut |found, at| {
        told.push((found.to_vec(), at));
        ControlFlow::Continue(())
    });
    assert!(answer.is_continue());
    told
}

#[test]
fn a_reading_started_at_any_place_told_finds_the_rest_as_the_whole_one_does() {
    for (source, read) in [(RUST, read_rust as Read), (RSX, read_rsx)] {
        let whole = told(source, read, 0);
        assert!(whole.len() > 3, "{whole:?}");
        assert_eq!(whole.last().map(|(_, at)| *at), Some(source.len()));
        for (read_so_far, (_, at)) in whole.iter().enumerate() {
            let found = |told: &[(Found, usize)]| -> Found {
                told.iter().flat_map(|(found, _)| found.clone()).collect()
            };
            assert_eq!(
                found(&told(source, read, *at)),
                found(&whole[read_so_far + 1..]),
                "from byte {at}"
            );
        }
    }
}

#[test]
fn a_reading_told_to_stop_finds_nothing_more() {
    for (source, read) in [(RUST, read_rust as Read), (RSX, read_rsx)] {
        let mut steps = 0;
        let answer = read(source, 0, &mut |_, _| {
            steps += 1;
            match steps {
                2 => ControlFlow::Break(()),
                _ => ControlFlow::Continue(()),
            }
        });
        assert!(answer.is_break());
        assert_eq!(steps, 2);
    }
}

#[test]
fn a_text_is_words_around_the_rust_in_its_braces() {
    let source = "[view]\ntext \"a {f(\"}\", '{')} \\\"b\\\" {{c}}\" bold\ntext r\"\\{x(1)}\"\ntext t\"d.{e}\"\ntext \"open {f(\"\nrow\n";
    let found: Vec<String> = rsx(source)
        .into_iter()
        .filter(|shown| !shown.ends_with("Tag") && !shown.ends_with("Header"))
        .collect();
    assert_eq!(
        found,
        [
            r#"1 "a { String"#,
            "1 f Function",
            r#"1 "}" String"#,
            "1 '{' String",
            r#"1 } \"b\" {{c}}" String"#,
            "1 bold Attribute",
            r#"2 r"\{ String"#,
            "2 x Function",
            "2 1 Number",
            r#"2 }" String"#,
            r#"3 t"d.{e}" String"#,
            r#"4 "open { String"#,
            "4 f Function",
            r#"4 " String"#,
        ]
    );
}

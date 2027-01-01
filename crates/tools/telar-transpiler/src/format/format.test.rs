use super::rustfmt::find_rustfmt;
use super::*;

/// `source` as the formatter writes it, or `None` where it does not parse.
pub(super) fn formatted(source: &str) -> Option<String> {
    format_document(source).ok().map(|written| written.source)
}

#[test]
fn normalizes_view_indentation_and_token_order() {
    let src = "[view]\ncol @card\n        text \"Hi\" size:14 color:dark\n        row gap:8\n                btn \"+\" fill:primary on_press:(|| count.update(|n| *n += 1))\n";
    let out = formatted(src).unwrap();
    let expected = "[view]\ncol @card\n    text \"Hi\" size:14 color:dark\n    row gap:8\n        btn \"+\" fill:primary on_press:(|| count.update(|n| *n += 1))\n";
    assert_eq!(out, expected);
}

// Dropping the `key <expr>` clause turns a reactive list into a compile error on the next save. A backslash must be escaped on re-emit, and formatting must be idempotent, or every save mangles the value.
#[test]
fn escapes_string_values_and_is_idempotent() {
    let out = formatted("[view]\ntext r\"a\\b\"\n").unwrap();
    assert!(
        out.contains("\"a\\\\b\""),
        "backslash escaped on re-emit:\n{out}"
    );
    assert_eq!(
        out,
        formatted(&out).unwrap(),
        "re-formatting is a fixed point"
    );
}

#[test]
fn preserves_reactive_for_key_clause() {
    let src = "[view]\ncol\n    for todo in $todos key todo.id\n        text \"{todo.label}\"\n";
    let out = formatted(src).unwrap();
    assert!(
        out.contains("for todo in $todos key todo.id"),
        "the key clause must survive formatting:\n{out}"
    );
}

#[test]
fn preserves_reactive_for_gap_clause() {
    // Round-trips alongside `key`.
    let src = "[view]\nrow\n    for id in $ids key *id gap:6\n        text \"{id}\"\n";
    let out = formatted(src).unwrap();
    assert!(
        out.contains("for id in $ids key *id gap:6"),
        "the gap clause must survive formatting:\n{out}"
    );
    let keyless =
        formatted("[view]\nrow\n    for id in $ids gap:4\n        text \"{id}\"\n").unwrap();
    assert!(
        keyless.contains("for id in $ids gap:4"),
        "a keyless gap clause must survive:\n{keyless}"
    );
}

#[test]
fn inline_style_class_becomes_multiline() {
    let src = "[style]\n@badge: pad_x:6  pad_y:2  radius:6\n";
    let out = formatted(src).unwrap();
    let expected = "[style]\n@badge\n    pad_x: 6\n    pad_y: 2\n    radius: 6\n";
    assert_eq!(out, expected);
}

#[test]
fn preserves_quoted_and_flag_attrs() {
    let src = "[view]\nbtn \"Reset\" ghost label:\"x\" on_press:(|| reset())\n";
    let out = formatted(src).unwrap();
    let expected = "[view]\nbtn \"Reset\" ghost label:\"x\" on_press:(|| reset())\n";
    assert_eq!(out, expected);
}

#[test]
fn if_else_and_for_blocks_reindent() {
    let src = "[view]\ncol\n  if count > 0\n      text \"positive\"\n  else\n      text \"zero\"\n  for item in items\n      text \"{item}\"\n";
    let out = formatted(src).unwrap();
    let expected = "[view]\ncol\n    if count > 0\n        text \"positive\"\n    else\n        text \"zero\"\n    for item in items\n        text \"{item}\"\n";
    assert_eq!(out, expected);
}

#[test]
fn is_idempotent_for_ast_sections() {
    let src = "[style]\n@card\n    width: 240\n\n[view]\ncol @card\n    text \"Hi\" size:14 color:theme.dark\n";
    let once = formatted(src).unwrap();
    let twice = formatted(&once).unwrap();
    assert_eq!(once, twice);
}

/// A value is one token of the AST, so the formatter re-emits it byte for byte — it never reaches inside an expression to wrap, re-space or re-order it, which would move the span a diagnostic points at.
#[test]
fn an_expression_survives_formatting_byte_for_byte() {
    let src = concat!(
        "[view]\n",
        "col gap:(spacing() * 2.0) pad:$theme.gutter\n",
        "    btn \"Save\" on_press:(|| save(&draft, /* keep */ true)) fill:linear(horizontal, $theme.primary, #3d78fa)\n",
    );
    assert_eq!(formatted(src).unwrap(), src);
}

#[test]
fn empty_document_stays_empty() {
    assert_eq!(formatted("").unwrap(), "");
}

#[test]
fn invalid_document_is_left_untouched() {
    assert!(
        formatted("stray text\n[view]\ncol\n").is_none(),
        "a document that does not parse is left exactly as it was"
    );
}

#[test]
fn logic_is_reordered_when_rustfmt_available() {
    if find_rustfmt().is_none() {
        return;
    }
    let src = "[logic]\nuse telar::widgets::Button;\nuse telar::prelude::*;\nlet count = signal(0i32);\n[view]\ncol\n\n[preview \"Default\"]\ncounter\n";
    let out = formatted(src).unwrap();
    let prelude = out.find("use telar::prelude::*;").unwrap();
    let button = out.find("use telar::widgets::Button;").unwrap();
    assert!(prelude < button, "imports should be reordered:\n{out}");
    assert!(out.contains("let count = signal(0i32);"), "{out}");
    assert!(
        out.contains("[preview \"Default\"]"),
        "preview section should survive:\n{out}"
    );
    assert!(out.contains("counter"), "{out}");
}

/// The colon form rejects a closure — it runs to end of line and swallows whatever follows — so re-emitting one with a colon does not merely reformat the file, it breaks the file it just formatted.
#[test]
fn a_move_closure_attribute_keeps_its_parens() {
    let src = "[view]\nicon name:(move || label()) tint:(|| fg()) size:16\n";
    let out = formatted(src).unwrap();
    assert!(
        out.contains("name:(move || label())") && out.contains("tint:(|| fg())"),
        "a closure keeps the parens it needs to hold its spaces:\n{out}"
    );
    assert_eq!(formatted(&out).unwrap(), out, "and it is idempotent");
}

/// An attribute must come back in the form it was written in, because the form is what it means: a `t"…"` re-emitted with a colon becomes one attribute followed by a run of stray flags, and a catalog lookup re-emitted as a plain literal turns into its own key. Both were possible while the spelling was guessed from the text rather than read off the value.
#[test]
fn a_directive_and_a_lookup_survive_a_round_trip() {
    let src = "[view]\nbox transition(fill 250ms ease_out)\n    btn label:t!(\"buttons.save\")\n";
    let out = formatted(src).unwrap();
    assert_eq!(out, src);
    assert_eq!(formatted(&out).unwrap(), out, "and it is idempotent");
}

/// Losing the `virtual` clause would turn a list that builds ten rows into one that builds ten thousand, silently, on the next format.
#[test]
fn a_virtual_for_keeps_its_clause() {
    for clause in [
        "row_height:32",
        "over:rows overscan:80 group:(row.group()) keep:$cursor motion:motion",
    ] {
        let src = format!(
            "[view]\nscroll\n    for row in $rows key row.id virtual {clause}\n        text \"a\"\n"
        );
        let out = formatted(&src).unwrap();
        assert!(
            out.contains(&format!("for row in $rows key row.id virtual {clause}\n")),
            "the clause comes back:\n{out}"
        );
        assert_eq!(formatted(&out).unwrap(), out, "and it is idempotent");
    }
}

/// Both `for` clauses change behavior, so neither may be lost on a round trip: `key` decides what reconciles, and `gap` is what the transparent fragment spaces its items by.
#[test]
fn a_for_keeps_its_key_and_gap_clauses() {
    let src = "[view]\ncol\n    for x in $items key x.id gap:8\n        text \"a\"\n";
    let out = formatted(src).unwrap();
    assert!(
        out.contains("for x in $items key x.id gap:8\n"),
        "both clauses come back:\n{out}"
    );
    assert_eq!(formatted(&out).unwrap(), out, "and it is idempotent");
}

/// A `match` header carries two optional clauses, and both change behavior: dropping `key` silently downgrades reconciliation to the variant, dropping `as` breaks the key that reads the binding.
#[test]
fn a_match_header_survives_a_round_trip() {
    let src = "[view]\ncol\n    match $state as s key s.id()\n        Ready(svg)\n            text \"ok\"\n        _\n            text \"…\"\n";
    let out = formatted(src).unwrap();
    assert!(
        out.contains("match $state as s key s.id()\n"),
        "both clauses come back:\n{out}"
    );
    assert!(
        out.contains("        Ready(svg)\n"),
        "arms keep their indent:\n{out}"
    );
    assert_eq!(formatted(&out).unwrap(), out, "and it is idempotent");
}

/// An `else if` chain parses to a nested `if` inside the else-branch, and re-emitting it as that nesting would rewrite the author's spelling on every format.
#[test]
fn an_else_if_chain_survives_a_round_trip() {
    let src = "[view]\ncol\n    if n > 1\n        text \"many\"\n    else if n > 0\n        text \"one\"\n    else\n        text \"none\"\n";
    let out = formatted(src).unwrap();
    assert!(
        out.contains("    else if n > 0\n"),
        "the chain comes back as a chain:\n{out}"
    );
    assert_eq!(formatted(&out).unwrap(), out, "and is idempotent");
}

#[test]
fn a_prop_with_an_inline_default_is_laid_out_as_any_other_rust() {
    let src = concat!(
        "[logic]\n",
        "use b::B;\nuse a::A;\n",
        "#[derive(Clone,Debug)]\n",
        "pub struct Props<T:Clone=u8>{\n",
        "  /// What it says.\n",
        "  #[props(into,default)] pub text:   Box<dyn Fn()->String>=Box::new(String::new), // why\n",
        "      pub muted : bool=false,\n",
        "  pub(crate) lines: Vec<&'static str> = vec![\"the first of the lines\", \"the second of the lines\", \"the third\"],\n",
        "  pub items:Vec<T>,\n",
        "  pub on_change: Handler = Handler::new(|change|{ if change.is_empty() { return; } told(change) }),\n",
        "  pub query: &'static str = \"select\n     name\"\n",
        "}\n",
        "let  held = 1;\n",
    );
    let expected = concat!(
        "[logic]\n",
        "use a::A;\nuse b::B;\n",
        "#[derive(Clone, Debug)]\n",
        "pub struct Props<T: Clone = u8> {\n",
        "    /// What it says.\n",
        "    #[props(into, default)]\n",
        "    pub text: Box<dyn Fn() -> String> = Box::new(String::new), // why\n",
        "    pub muted: bool = false,\n",
        "    pub(crate) lines: Vec<&'static str> = vec![\n",
        "        \"the first of the lines\",\n",
        "        \"the second of the lines\",\n",
        "        \"the third\",\n",
        "    ],\n",
        "    pub items: Vec<T>,\n",
        "    pub on_change: Handler = Handler::new(|change| {\n",
        "        if change.is_empty() {\n",
        "            return;\n",
        "        }\n",
        "        told(change)\n",
        "    }),\n",
        "    pub query: &'static str = \"select\n     name\",\n",
        "}\n",
        "let held = 1;\n",
    );
    assert_eq!(formatted(src).as_deref(), Some(expected));
    assert_eq!(formatted(expected).as_deref(), Some(expected));
}

/// A zone is read one level in from where it stands, so all of its Rust fills 96 columns, and a default with it.
#[test]
fn a_default_fills_its_line_to_the_last_column() {
    for head in ["pub a: u8", "pub(crate) held: u8", "asked: u8"] {
        let of = |width: usize| {
            let room = width - format!("    {head} = ;").len();
            format!(
                "[logic]\nstruct Props {{\n    {head} = {},\n}}\n",
                "c".repeat(room)
            )
        };
        assert_eq!(formatted(&of(96)), Some(of(96)), "{head}");
        let broken = formatted(&of(97)).expect("it parses");
        assert!(broken.lines().count() > of(97).lines().count(), "{broken}");
    }
}

#[test]
fn a_zone_rustfmt_refuses_keeps_its_text_and_is_told_with_the_reason() {
    let src =
        "[logic]\n\nlet = 1;\n\n[view]\ncol   gap:8\n\n[preview \"A\"]\ncol\n\n[play]\nheld(;\n";
    let written = format_document(src).unwrap();
    assert_eq!(
        written.source,
        src.replace("col   gap", "col gap")
            .replace("[logic]\n\n", "[logic]\n")
    );
    let left: Vec<_> = written
        .left
        .iter()
        .map(|zone| (zone.header, zone.line))
        .collect();
    assert_eq!(left, [("[logic]", 3), ("[play]", 12)]);
    assert!(
        written.left[0].reason.starts_with("expected pattern"),
        "{:?}",
        written.left
    );

    let whole = "[logic]\nlet held = 1;\n\n[view]\ncol\n";
    assert_eq!(format_document(whole).unwrap().left, []);
}

const PREVIEWS_EXAMPLE: &str = r#"[logic]
use crate::checkbox::checkbox;

[previews "Forms/Checkbox" layout:centered matrix:(mode:[light dark] locale:[en ar])]
Use `toggle` for a setting that applies at once.

    An indented line and the blank above it stay as written.

[preview "Default"]
checkbox label:"I agree to the terms"

[preview "Bound" signals(agree:false label:"I agree") args:none]
col gap:8
    checkbox selected:$agree label:$label
    text "agree · {$agree}"

[play]
canvas.click(by_role(Role::CheckBox).named("I agree"))?;
canvas.expect_text("agree · true")?;
"#;

#[test]
fn preview_sections_survive_a_round_trip() {
    let out = formatted(PREVIEWS_EXAMPLE).unwrap();
    assert_eq!(out, PREVIEWS_EXAMPLE, "canonical source is a fixed point");
}

#[test]
fn preview_headers_are_normalized_and_idempotent() {
    let src = "[previews   \"T\"    layout:centered]\n\n\nProse.\n\n\n[preview  \"Bound\"   layout:centered signals(  agree:false   label:r\"a\\b\"  )]\n        box\n            text \"x\"\n[play]\n\n\n[preview \"Name \\\"quoted\\\"\"]\nbox\n";
    let once = formatted(src).unwrap();
    let expected = "[previews \"T\" layout:centered]\nProse.\n\n[preview \"Bound\" signals(agree:false label:\"a\\\\b\") layout:centered]\nbox\n    text \"x\"\n\n[play]\n\n[preview \"Name \\\"quoted\\\"\"]\nbox\n";
    assert_eq!(once, expected);
    assert_eq!(
        formatted(&once).unwrap(),
        once,
        "re-formatting is a fixed point"
    );
}

#[test]
fn a_play_zone_is_formatted_like_logic() {
    if find_rustfmt().is_none() {
        return;
    }
    let src = "[preview \"A\"]\nbox\n\n[play]\ncanvas.click( by_role(Role::Button) )?;\n";
    let out = formatted(src).unwrap();
    assert!(
        out.ends_with("[play]\ncanvas.click(by_role(Role::Button))?;\n"),
        "rustfmt reaches the play zone:\n{out}"
    );
    assert_eq!(formatted(&out).unwrap(), out);
}

/// Class imports come first, as written in Rust, and a shared class keeps its `pub`.
#[test]
fn style_imports_and_pub_classes_round_trip() {
    let src = "[style]\nuse   crate::styles::{ mono , line as rule };\nuse super::shared::*;\npub   @card\n        gap: 4\n@local: gap:2\n[view]\ncol @card\n";
    let out = formatted(src).unwrap();
    let expected = "[style]\nuse crate::styles::{mono, line as rule};\nuse super::shared::*;\n\npub @card\n    gap: 4\n\n@local\n    gap: 2\n\n[view]\ncol @card\n";
    assert_eq!(out, expected);
    assert_eq!(out, formatted(&out).unwrap());
}

#[test]
fn a_match_keeps_the_swap_it_ends_in() {
    let src = "[view]\nmatch $form as f key f.side swap\n    _\n        text \"a\"\n";
    let out = formatted(src).unwrap();
    assert!(out.contains("match $form as f key f.side swap\n"), "{out}");
}

/// A measured list's options all change what is built, so the formatter keeps each of them, in the order the parser reads them.
#[test]
fn a_measured_virtual_for_keeps_its_options() {
    let src = "[view]\nscroll\n    for row in $rows key row.id gap:0 virtual estimated_height:48 overscan:200 rows:handle copies:\"{row.id}\\t{row.name}\"\n        text \"a\"\n";
    let out = formatted(src).unwrap();
    assert!(
        out.contains(
            "for row in $rows key row.id gap:0 virtual estimated_height:48 overscan:200 rows:handle copies:\"{row.id}\\t{row.name}\"\n"
        ),
        "every option comes back:\n{out}"
    );
    assert_eq!(formatted(&out).unwrap(), out, "and it is idempotent");
}

#[test]
fn continuation_lines_keep_their_split_two_levels_in() {
    let src = concat!(
        "[view]\n",
        "col\n",
        "  row role:button toggled:$selected\n",
        "      on_press:(move || flip(selected))\n",
        "      align:center   gap:4\n",
        "    glyph size:2\n",
        "    text \"a\"\n",
    );
    let expected = concat!(
        "[view]\n",
        "col\n",
        "    row role:button toggled:$selected\n",
        "            on_press:(move || flip(selected))\n",
        "            align:center gap:4\n",
        "        glyph size:2\n",
        "        text \"a\"\n",
    );
    let out = formatted(src).unwrap();
    assert_eq!(out, expected);
    assert_eq!(formatted(&out).unwrap(), out, "a fixed point");
}

#[test]
fn a_header_opened_bare_keeps_every_attribute_on_its_line() {
    let src = "[view]\nbox\n    fill:accent\n    hover_style(fill:$theme.accent_hover) wide\n    text \"a\"\n";
    let expected = "[view]\nbox\n        fill:accent\n        hover_style(fill:$theme.accent_hover) wide\n    text \"a\"\n";
    assert_eq!(formatted(src).unwrap(), expected);
}

#[test]
fn content_and_classes_on_a_continuation_line_move_to_the_header() {
    let src = "[preview \"Default\"]\nText size:12\n        color:muted @lead \"hi\"\n";
    let expected = "[preview \"Default\"]\nText @lead \"hi\" size:12\n        color:muted\n";
    assert_eq!(formatted(src).unwrap(), expected);
}

#[test]
fn writes_what_a_named_view_is_handed_one_way() {
    let src = "[view]\nview card with:(1, 2)\n\n[view \"card\"   with:( a:u8 ,b :  Vec<(u8, u8)> , )]\nrow\n";
    let expected =
        "[view]\nview card with:(1, 2)\n\n[view \"card\" with:(a: u8, b: Vec<(u8, u8)>)]\nrow\n";
    let once = formatted(src).unwrap();
    assert_eq!(once, expected);
    assert_eq!(formatted(&once).unwrap(), once);
}

#[test]
fn keeps_named_views_after_the_view() {
    let src = "[view]\ncol\n        view card\n\n[view \"card\"]\nrow gap:8\n        text \"Hi\"\n";
    let out = formatted(src).unwrap();
    let expected = "[view]\ncol\n    view card\n\n[view \"card\"]\nrow gap:8\n    text \"Hi\"\n";
    assert_eq!(out, expected);
    assert_eq!(out, formatted(&out).unwrap());
}

#[test]
fn a_preview_s_controls_survive_formatting_after_its_args() {
    let src = "[preview  \"Default\"  controls(opacity:range(0, 1).step(0.01))   signals(opacity:0.4f32) layout:centered]\nslider value:opacity\n";
    let once = formatted(src).unwrap();
    assert_eq!(
        once,
        "[preview \"Default\" signals(opacity:0.4f32) controls(opacity:range(0, 1).step(0.01)) layout:centered]\nslider value:opacity\n"
    );
    assert_eq!(formatted(&once).unwrap(), once);
}

/// A note on its own line above an arm stays above that arm, rather than becoming an arm of its own.
#[test]
fn a_note_above_a_match_arm_stays_above_it() {
    let src = "[view]\ncol\n    match $state\n        Ready(svg)\n            text \"ok\"\n        // Until the picture arrives.\n        _\n            text \"…\"\n";
    let out = formatted(src).unwrap();
    assert!(
        out.contains("        // Until the picture arrives.\n        _\n"),
        "the note stays where it was written:\n{out}"
    );
    assert_eq!(formatted(&out).unwrap(), out, "and it is idempotent");
}

#[test]
fn a_note_after_an_else_stays_there() {
    for src in [
        "[view]\nif $on // shown\n    row\nelse // hidden\n    // why\n    col\n",
        "[view]\nif $on\n    row\nelse // hidden\n    if $off\n        col\n",
    ] {
        assert_eq!(formatted(src).as_deref(), Some(src));
    }
    let close = "[view]\nif $on\n    row\nelse//hidden\n    col\n";
    let apart = close.replace("else//", "else //");
    assert_eq!(formatted(close), Some(apart));
}

#[test]
fn a_looked_up_text_stays_one() {
    let src = "[view]\ntext t\"home.title\" size:12\n";
    assert_eq!(formatted(src).as_deref(), Some(src));
}

#[test]
fn a_text_over_several_lines_keeps_its_own_spaces() {
    let src = "[logic]\nlet query = \"select\n        name\";\n";
    assert_eq!(formatted(src).as_deref(), Some(src));
}

#[test]
fn a_text_over_several_lines_inside_a_macro_is_left_as_it_was_written() {
    for held in [
        "json!({ \"a\": \"one\n  two\" });",
        "let query = sql! { select \"a\n b\" };",
        "let raw = sql! { select r#\"a\n b\"# };",
        "let page = html! { <p>\"one\n  two\"</p> };",
        "#[doc = \"one\n  two\"]\nfn held() {}",
    ] {
        for src in [
            format!("[logic]\n{held}\n\n[view]\ncol\n"),
            format!("[preview \"A\"]\ncol\n\n[play]\n{held}\n"),
        ] {
            assert_eq!(formatted(&src).as_deref(), Some(&*src));
        }
    }
}

#[test]
fn a_brace_too_many_in_the_logic_takes_no_code_away() {
    let src = "[logic]\nlet shown = true;\n}\nfn after() {\n\n[view]\ncol\n";
    assert_eq!(formatted(src).as_deref(), Some(src));
}

#[test]
fn a_quote_in_an_attribute_leaves_the_strings_after_it_alone() {
    for attribute in [
        "#[doc = r#\"a \" b\"#]",
        "#[doc = r\"\\\"]",
        "#[cfg(held = '\"')]",
        "#[cfg(held /* \" */)]",
        "#[doc = c\"a\"]",
    ] {
        let of = |space: &str| {
            format!(
                "[logic]\n{attribute}\nfn held() {{}}\nlet{space}first = \"one ]\n        two\";\nlet last = \"three\n        four\";\n"
            )
        };
        assert_eq!(formatted(&of("  ")), Some(of(" ")));
    }
}

#[test]
fn rust_whose_strings_are_moved_or_spelled_out_is_formatted() {
    let sorted = [
        ("use a;", "use b;"),
        ("pub(crate) use a;", "pub(crate) use b;"),
        (
            "#[allow(unused)]\n    // Why.\n    pub use a;",
            "pub use b;",
        ),
        ("mod a;", "mod b;"),
        ("extern crate a;", "extern crate b;"),
    ];
    for (first, second) in sorted {
        let first = format!("    #[cfg(feature = \"a\")]\n    {first}\n");
        let second = format!("    #[cfg(feature = \"b\")]\n    {second}\n");
        let held = |uses: String| format!("[logic]\nmod held {{\n{uses}}}\n");
        assert_eq!(
            formatted(&held(format!("{second}{first}"))),
            Some(held(format!("{first}{second}")))
        );
    }

    let named = formatted("[logic]\nextern fn  held() {}\n");
    assert_eq!(
        named.as_deref(),
        Some("[logic]\nextern \"C\" fn held() {}\n")
    );
}

#[test]
fn strings_formatting_would_exchange_keep_each_its_own_spaces() {
    let src = "[logic]\nif held {\n    held! { one => \"x\n            y\", }\n    if deeper {\n    held! { two => \"x\n        y\", }\n    }\n}\n";
    let expected = src.replace("    held! { two", "        held! { two");
    assert_eq!(formatted(src), Some(expected));
}

#[test]
fn code_with_a_note_before_an_operator_stays_where_it_was_written() {
    let src = "[logic]\nlet shown = {\n    held.get()\n        // Or asked for from outside.\n        || asked.get()\n};\n";
    assert_eq!(formatted(src).as_deref(), Some(src));
}

#[test]
fn the_args_of_a_preview_are_written_after_its_live_signals() {
    let src = "[preview \"Mixed\" args(tone:Tone::Ink) signals(agree:false) matrix:themes]\nbox\n";
    assert_eq!(
        formatted(src).as_deref(),
        Some("[preview \"Mixed\" signals(agree:false) args(tone:Tone::Ink) matrix:themes]\nbox\n")
    );
}

/// An author's file from before keeps its meaning through one run, and the run after changes nothing.
#[test]
fn the_code_of_a_text_is_written_plain_and_then_left_alone() {
    for (written, expected) in [
        (r#""{t!(\"key\")}""#, r#""{t!("key")}""#),
        (
            r#""{names.join(\", \")} \"{x}\"""#,
            r#""{names.join(", ")} \"{x}\"""#,
        ),
        (r#""{f(\"a\\nb\", '\\n')}\n""#, r#""{f("a\nb", '\n')}\n""#),
        (r#"r"C:\{f("\d")}""#, r#""C:\\{f("\d")}""#),
        (
            r#""{f("a\"b", r"\d", '\'')}""#,
            r#""{f("a\"b", r"\d", '\'')}""#,
        ),
        (r#""{{\"a\"}}""#, r#""{{\"a\"}}""#),
    ] {
        for (before, after) in [("text ", ""), ("btn label:", " gap:2")] {
            let source = format!("[view]\n{before}{written}{after}\n");
            let once = formatted(&source).unwrap_or_else(|| panic!("{source} is formatted"));
            assert_eq!(once, format!("[view]\n{before}{expected}{after}\n"));
            assert_eq!(formatted(&once).as_deref(), Some(&*once), "{source}");
        }
    }
}

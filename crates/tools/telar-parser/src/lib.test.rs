use super::*;

const SAMPLE: &str = r#"[logic]
use telar::prelude::*;
let count = signal(0i32);
#[derive(Props)]
pub struct Props {
    pub title: &'static str,
}
fn reset() { count.set(0); }

[style]

@card
    width:    240
    pad:      20
    gap:      12
    direction: col
    align:    center

@badge: pad_x:6  pad_y:2  radius:6

[view]

col @card
    text "Count: {count}"   font_size:14  color:dark
    text "Double: {double}" font_size:12  color:muted
    row  gap:8
        btn "Increment"  fill:primary   on_press:(|| count.update(|n| *n += 1))
        btn "Decrement"  outline:danger  on_press:(|| count.update(|n| *n -= 1))
        btn "Reset"      ghost           on_press:(|| reset())
"#;

#[test]
fn parses_logic_zone_verbatim() {
    let doc = parse(SAMPLE).unwrap();
    assert!(
        doc.logic.source.starts_with("use telar::prelude::*;"),
        "the logic zone is copied verbatim: {}",
        doc.logic.source
    );
    assert!(
        doc.logic.source.contains("fn reset() { count.set(0); }"),
        "a later line survived too: {}",
        doc.logic.source
    );
    assert!(
        doc.logic.source.contains("#[derive(Props)]"),
        "an attribute line survived: {}",
        doc.logic.source
    );
    // The section header must not leak into the logic zone.
    assert!(
        !doc.logic.source.contains("[style]"),
        "the section header leaked into the logic zone: {}",
        doc.logic.source
    );
}

#[test]
fn a_file_that_starts_with_a_blank_line_is_read_as_one_that_does_not() {
    let doc = parse("\n\n[logic]\nlet count = signal(0);\n\n[view]\ntext \"{$count}\"\n")
        .expect("the blank lines say nothing");
    assert_eq!(doc.logic.source, "let count = signal(0);");
    assert_eq!(doc.logic.start_line, 4);
    assert_eq!(doc.view.nodes.len(), 1);
}

#[test]
fn closure_attribute_requires_parenthesized_form() {
    // The colon form ran to end of line and swallowed the attributes after it, so it is rejected outright.
    let err = parse("[view]\nbtn \"x\" on_press:|| f() foo:bar\n").unwrap_err();
    assert!(err.message.contains("parenthesize it"), "{}", err.message);
    // The parenthesized form is delimited, so a trailing attribute can follow it on the same line.
    assert!(
        parse("[view]\nbtn \"x\" on_press:(|| f()) foo:bar\n").is_ok(),
        "a parenthesized closure is delimited, so an attribute may follow it"
    );
}

#[test]
fn parses_multiline_style_class() {
    let doc = parse(SAMPLE).unwrap();
    let card = doc
        .style
        .classes
        .iter()
        .find(|c| c.name == "card")
        .expect("card class");
    assert_eq!(card.props.len(), 5);
    assert_eq!(
        card.props[0],
        StyleProp {
            key: "width".into(),
            value: "240".into()
        }
    );
    assert_eq!(
        card.props[3],
        StyleProp {
            key: "direction".into(),
            value: "col".into()
        }
    );
}

#[test]
fn parses_inline_style_class() {
    let doc = parse(SAMPLE).unwrap();
    let badge = doc
        .style
        .classes
        .iter()
        .find(|c| c.name == "badge")
        .expect("badge class");
    assert_eq!(badge.props.len(), 3);
    assert_eq!(badge.props[0].key, "pad_x");
    assert_eq!(badge.props[0].value, "6");
    assert_eq!(badge.props[2].key, "radius");
    assert_eq!(badge.props[2].value, "6");
}

#[test]
fn parses_raw_strings_without_escaping() {
    let doc = parse("[view]\ntext r\"a\\b c\" title:r\"C:\\x\"\n").unwrap();
    let ViewNode::Element(text) = &doc.view.nodes[0] else {
        panic!("text element");
    };
    assert_eq!(
        text.content.as_deref(),
        Some("a\\b c"),
        "raw content keeps the backslash literal"
    );
    let title = text.attributes.iter().find(|a| a.key == "title").unwrap();
    assert_eq!(
        title.value,
        Value::Quoted("C:\\x".to_string()),
        "raw attr value keeps the backslash literal, and reads back as a quoted value"
    );
}

#[test]
fn parses_view_tree_with_indentation() {
    let doc = parse(SAMPLE).unwrap();
    assert_eq!(doc.view.nodes.len(), 1);

    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!("root should be an element");
    };
    assert_eq!(col.tag, "col");
    assert_eq!(col.classes, vec!["card".to_string()]);
    assert_eq!(col.children.len(), 3);

    let ViewNode::Element(text0) = &col.children[0] else {
        panic!("expected text element");
    };
    assert_eq!(text0.tag, "text");
    assert_eq!(text0.content.as_deref(), Some("Count: {count}"));
    assert_eq!(text0.attributes.len(), 2);
    assert_eq!(
        text0.attributes[0],
        Attr {
            key: "font_size".into(),
            value: Value::Expr("14".into()),
            value_start: 0
        }
    );
    assert_eq!(
        text0.attributes[1],
        Attr {
            key: "color".into(),
            value: Value::Expr("dark".into()),
            value_start: 0
        }
    );

    let ViewNode::Element(row) = &col.children[2] else {
        panic!("expected row element");
    };
    assert_eq!(row.tag, "row");
    assert_eq!(
        row.attributes[0],
        Attr {
            key: "gap".into(),
            value: Value::Expr("8".into()),
            value_start: 0
        }
    );
    assert_eq!(row.children.len(), 3);
}

#[test]
fn parses_closure_attribute() {
    let doc = parse(SAMPLE).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::Element(row) = &col.children[2] else {
        panic!();
    };

    let ViewNode::Element(inc) = &row.children[0] else {
        panic!();
    };
    assert_eq!(inc.tag, "btn");
    assert_eq!(inc.content.as_deref(), Some("Increment"));
    assert_eq!(
        inc.attributes[0],
        Attr {
            key: "fill".into(),
            value: Value::Expr("primary".into()),
            value_start: 0
        }
    );
    let on_press = inc.attributes.iter().find(|a| a.key == "on_press").unwrap();
    assert_eq!(
        on_press.value,
        Value::Expr("(|| count.update(|n| *n += 1))".into())
    );
}

#[test]
fn a_parenthesized_value_keeps_its_spaces_and_commas() {
    // `key(…)` is the one form admitting a space at depth 0, so a multi-clause spec survives tokenization and the attributes either side of it still parse.
    let doc = parse(
        "[view]\nbox fill:primary transition(opacity 200ms ease_out, fill 150ms linear) radius:6\n",
    )
    .unwrap();
    let ViewNode::Element(b) = &doc.view.nodes[0] else {
        panic!("root should be an element");
    };
    let fill = b.attributes.iter().find(|a| a.key == "fill").unwrap();
    assert_eq!(fill.value, Value::Expr("primary".into()));
    let transition = b.attributes.iter().find(|a| a.key == "transition").unwrap();
    assert_eq!(
        transition.value,
        Value::Directive("opacity 200ms ease_out, fill 150ms linear".into())
    );
    let radius = b.attributes.iter().find(|a| a.key == "radius").unwrap();
    assert_eq!(radius.value, Value::Expr("6".into()));
}

#[test]
fn colon_value_keeps_spaces_inside_parens() {
    // A computed colon value balances parens, so `fill:chip_fill($snap, id)` is read whole and a following attribute on the same line still parses.
    let doc = parse(
        "[view]\nbox fill:chip_fill($snap, id) radius:6\n    text \"x\" color:text_color($snap, id) font_size:13\n",
    )
    .unwrap();
    let ViewNode::Element(b) = &doc.view.nodes[0] else {
        panic!("root should be an element");
    };
    let fill = b.attributes.iter().find(|a| a.key == "fill").unwrap();
    assert_eq!(fill.value, Value::Expr("chip_fill($snap, id)".into()));
    let radius = b.attributes.iter().find(|a| a.key == "radius").unwrap();
    assert_eq!(
        radius.value,
        Value::Expr("6".into()),
        "the trailing attribute still parses"
    );
    let ViewNode::Element(t) = &b.children[0] else {
        panic!("child should be a text element");
    };
    let color = t.attributes.iter().find(|a| a.key == "color").unwrap();
    assert_eq!(color.value, Value::Expr("text_color($snap, id)".into()));
    let size = t.attributes.iter().find(|a| a.key == "font_size").unwrap();
    assert_eq!(size.value, Value::Expr("13".into()));
}

/// `transition:` was the one key whose colon value ran to end of line, which is also why it needed a bespoke check for the attributes that run swallowed. It obeys the one rule now, so nothing is swallowed and nothing has to be last.
#[test]
fn a_colon_value_ends_at_the_first_space() {
    let doc = parse("[view]\nbox transition:opacity align:center\n").unwrap();
    let ViewNode::Element(b) = &doc.view.nodes[0] else {
        panic!();
    };
    let transition = b.attributes.iter().find(|a| a.key == "transition").unwrap();
    assert_eq!(transition.value, Value::Expr("opacity".into()));
    let align = b.attributes.iter().find(|a| a.key == "align").unwrap();
    assert_eq!(align.value, Value::Expr("center".into()));
}

#[test]
fn parses_flag_attribute() {
    let doc = parse(SAMPLE).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::Element(row) = &col.children[2] else {
        panic!();
    };
    let ViewNode::Element(reset) = &row.children[2] else {
        panic!();
    };
    assert!(
        reset
            .attributes
            .iter()
            .any(|a| a.key == "ghost" && a.value.is_flag()),
        "a bare word is a flag attribute: {:?}",
        reset.attributes
    );
    let on_press = reset
        .attributes
        .iter()
        .find(|a| a.key == "on_press")
        .unwrap();
    assert_eq!(on_press.value, Value::Expr("(|| reset())".into()));
}

#[test]
fn parses_if_else_block() {
    let src = "[logic]\n[view]\ncol\n    if count > 0\n        text \"positive\"\n    else\n        text \"zero\"\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::IfBlock(if_block) = &col.children[0] else {
        panic!("expected if block");
    };
    assert_eq!(if_block.condition, "count > 0");
    assert_eq!(if_block.then_branch.len(), 1);
    let else_branch = if_block.else_branch.as_ref().expect("else branch");
    assert_eq!(else_branch.len(), 1);
}

/// `else if` used to match the plain-`else` check and have the rest of its line thrown away, silently — the branch ran unconditionally and nothing said so. It chains now, and the absence of this test is why the fault survived.
#[test]
fn parses_an_else_if_chain() {
    let src = "[logic]\n[view]\ncol\n    if n > 1\n        text \"many\"\n    else if n > 0\n        text \"one\"\n    else\n        text \"none\"\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::IfBlock(outer) = &col.children[0] else {
        panic!("expected if block");
    };
    assert_eq!(outer.condition, "n > 1");
    let else_branch = outer.else_branch.as_ref().expect("else branch");
    assert_eq!(else_branch.len(), 1, "the chain nests, it does not flatten");
    let ViewNode::IfBlock(inner) = &else_branch[0] else {
        panic!("the else branch holds the chained if");
    };
    assert_eq!(inner.condition, "n > 0");
    assert_eq!(
        inner.else_branch.as_ref().expect("trailing else").len(),
        1,
        "and the trailing else belongs to the innermost if"
    );
    assert_eq!(&src[inner.condition_start..][.."n > 0".len()], "n > 0");
}

#[test]
fn parses_for_block() {
    let src = "[logic]\n[view]\ncol\n    for (i, item) in items.iter().enumerate()\n        text \"{item}\"\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::ForBlock(for_block) = &col.children[0] else {
        panic!("expected for block");
    };
    assert_eq!(for_block.pattern, "(i, item)");
    assert_eq!(for_block.iterable, "items.iter().enumerate()");
    assert_eq!(for_block.body.len(), 1);
    assert_eq!(for_block.key_expr, None);
    assert_eq!(for_block.gap_expr, None);
}

#[test]
fn parses_reactive_for_key_and_gap_clauses() {
    let src =
        "[logic]\n[view]\ncol\n    for item in $items key item.id gap:8\n        text \"{item}\"\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::ForBlock(for_block) = &col.children[0] else {
        panic!("expected for block");
    };
    assert_eq!(for_block.iterable, "$items");
    assert_eq!(for_block.key_expr.as_deref(), Some("item.id"));
    assert_eq!(for_block.gap_expr.as_deref(), Some("8"));
}

#[test]
fn parses_reactive_for_with_gap_but_no_key() {
    let src = "[logic]\n[view]\ncol\n    for item in $items gap:8\n        text \"{item}\"\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::ForBlock(for_block) = &col.children[0] else {
        panic!("expected for block");
    };
    assert_eq!(for_block.iterable, "$items");
    assert_eq!(for_block.key_expr, None);
    assert_eq!(for_block.gap_expr.as_deref(), Some("8"));
}

fn virtual_clause(header: &str) -> Result<VirtualClause, String> {
    let src = format!("[view]\nscroll\n    for row in $rows {header}\n        text \"a\"\n");
    let doc = parse(&src).map_err(|e| e.message)?;
    let ViewNode::Element(scroll) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::ForBlock(block) = &scroll.children[0] else {
        panic!("expected for block");
    };
    Ok(block.virtual_clause.clone().expect("a virtual clause"))
}

#[test]
fn parses_a_fixed_height_virtual_clause() {
    let clause = virtual_clause("key row.id virtual row_height:32").unwrap();
    assert_eq!(clause.row_height.as_deref(), Some("32"));
    assert_eq!(clause.estimated_height, None);
}

#[test]
fn parses_a_measured_virtual_clause_with_its_options() {
    let clause = virtual_clause("virtual estimated_height:48 overscan:200 rows:handle").unwrap();
    assert_eq!(clause.estimated_height.as_deref(), Some("48"));
    assert_eq!(clause.overscan.as_deref(), Some("200"));
    assert_eq!(clause.rows.as_deref(), Some("handle"));
    assert_eq!(clause.row_height, None);
}

#[test]
fn a_virtual_clause_says_what_a_row_copies_as_an_attribute_does() {
    let quoted =
        virtual_clause("virtual row_height:32 copies:\"{row.id}\\t{row.name}\" overscan:9");
    let quoted = quoted.unwrap();
    let words = Value::Quoted("{row.id}\t{row.name}".into());
    assert_eq!(quoted.copies, Some(words));
    assert_eq!(quoted.overscan.as_deref(), Some("9"));
    let expression = virtual_clause("virtual row_height:32 copies:words_of(row, 2)").unwrap();
    assert_eq!(
        expression.copies,
        Some(Value::Expr("words_of(row, 2)".into()))
    );
}

#[test]
fn a_virtual_clause_must_pick_one_height() {
    let both = virtual_clause("virtual row_height:32 estimated_height:48").unwrap_err();
    assert!(both.contains("alternatives"), "{both}");
    let neither = virtual_clause("virtual overscan:10").unwrap_err();
    assert!(neither.contains("needs `row_height:`"), "{neither}");
}

#[test]
fn a_virtual_clause_of_either_height_takes_an_overscan_and_a_handle() {
    for height in ["row_height", "estimated_height"] {
        let clause = virtual_clause(&format!("virtual {height}:48 overscan:200 rows:handle"));
        let clause = clause.unwrap();
        assert_eq!(clause.overscan.as_deref(), Some("200"), "{height}");
        assert_eq!(clause.rows.as_deref(), Some("handle"), "{height}");
    }
}

#[test]
fn a_virtual_clause_says_what_group_a_row_is_in_which_are_kept_and_how_they_come_and_go() {
    let clause = virtual_clause(
        "key row.id virtual row_height:32 group:(row.group()) keep:$cursor motion:(unfolding())",
    )
    .unwrap();
    assert_eq!(clause.group.as_deref(), Some("(row.group())"));
    assert_eq!(clause.keep.as_deref(), Some("$cursor"));
    assert_eq!(clause.motion.as_deref(), Some("(unfolding())"));
}

#[test]
fn a_virtual_clause_over_rows_made_elsewhere_says_its_overscan_and_no_height() {
    let clause = virtual_clause("virtual over:(places.rows()) overscan:80").unwrap();
    assert_eq!(clause.over.as_deref(), Some("(places.rows())"));
    assert_eq!(clause.overscan.as_deref(), Some("80"));

    let unreckoned = virtual_clause("virtual over:rows").unwrap_err();
    assert!(unreckoned.contains("needs an `overscan:`"), "{unreckoned}");
    let both = virtual_clause("virtual over:rows row_height:32 overscan:80").unwrap_err();
    assert!(both.contains("alternatives"), "{both}");
    let handed_back = virtual_clause("virtual over:rows overscan:80 rows:handle").unwrap_err();
    assert!(handed_back.contains("write one of them"), "{handed_back}");
}

#[test]
fn a_virtual_rows_handle_is_named_bare() {
    let err = virtual_clause("virtual estimated_height:48 rows:$handle").unwrap_err();
    assert!(err.contains("written bare: `rows:handle`"), "{err}");
}

#[test]
fn an_unknown_or_repeated_virtual_option_is_refused() {
    let unknown = virtual_clause("virtual row_height:32 height:5").unwrap_err();
    assert!(unknown.contains("unknown option `height:`"), "{unknown}");
    let twice = virtual_clause("virtual estimated_height:1 estimated_height:2").unwrap_err();
    assert!(twice.contains("given twice"), "{twice}");
}

#[test]
fn parses_let_statement_in_view() {
    let src = "[logic]\n[view]\ncol\n    let bar_w = (w - 16.0) / 2.0\n    text \"x\"\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::LetStmt(stmt) = &col.children[0] else {
        panic!("expected let statement");
    };
    assert_eq!(stmt.source, "let bar_w = (w - 16.0) / 2.0");
}

#[test]
fn parses_named_closure_param_attribute() {
    let src = "[logic]\n[view]\nbtn \"x\" on_press:(|ev| handle(ev))\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(btn) = &doc.view.nodes[0] else {
        panic!();
    };
    let on_press = btn.attributes.iter().find(|a| a.key == "on_press").unwrap();
    assert_eq!(on_press.value, Value::Expr("(|ev| handle(ev))".into()));
}

#[test]
fn empty_document_is_valid() {
    let doc = parse("").unwrap();
    assert!(
        doc.logic.source.is_empty(),
        "an empty document has no logic"
    );
    assert!(doc.style.classes.is_empty(), "nor any style class");
    assert!(doc.view.nodes.is_empty(), "nor any view node");
}

#[test]
fn document_without_logic_zone() {
    let src = "[logic]\n[view]\ntext \"hello\"\n";
    let doc = parse(src).unwrap();
    assert!(
        doc.logic.source.is_empty(),
        "an empty [logic] zone parses to no source"
    );
    assert_eq!(doc.view.nodes.len(), 1);
}

#[test]
fn inconsistent_indentation_errors_instead_of_dropping_nodes() {
    let src = "[view]\nbox\n     text \"a\"\n    text \"b\"\n    text \"c\"\n";
    let err = parse(src).unwrap_err();
    assert_eq!(err.line, 4);
    assert!(
        err.message.contains("indentation"),
        "the error must name the cause: {}",
        err.message
    );
}

#[test]
fn consistent_sibling_indentation_keeps_all_children() {
    let src = "[view]\nbox\n    text \"a\"\n    text \"b\"\n    text \"c\"\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(box_el) = &doc.view.nodes[0] else {
        panic!();
    };
    assert_eq!(box_el.children.len(), 3);
}

#[test]
fn view_attribute_bad_hex_errors_but_valid_passes() {
    let err = parse("[view]\nbox fill:#zz\n").unwrap_err();
    assert_eq!(err.line, 2);
    assert!(
        err.message.contains("invalid hex"),
        "the error must name the cause: {}",
        err.message
    );
    assert!(
        parse("[view]\nbox shadow_color:#00000040\n").is_ok(),
        "eight hex digits are a color with alpha"
    );
    assert!(
        parse("[view]\ntext a11y_label:\"#hashtag\"\n").is_ok(),
        "a # inside a string is text, not a color"
    );
}

#[test]
fn style_class_prop_empty_or_bad_hex_errors() {
    let err = parse("[style]\n@card\n    width:\n[view]\ncol\n").unwrap_err();
    assert_eq!(err.line, 3);
    assert!(
        err.message.contains("missing a value"),
        "the error must name the cause: {}",
        err.message
    );
    let err = parse("[style]\n@card: bg:#zz\n[view]\ncol\n").unwrap_err();
    assert_eq!(err.line, 2);
    assert!(
        err.message.contains("invalid hex"),
        "the error must name the cause: {}",
        err.message
    );
}

#[test]
fn invalid_hex_errors_but_valid_hex_parses() {
    for bad in ["#zzz", "#12", "#12345", "#1234567"] {
        let src = format!("[style]\n@card\n    fill: {bad}\n[view]\ncol\n");
        let err = parse(&src).unwrap_err();
        assert!(
            err.message.contains("invalid hex"),
            "expected reject of {bad}"
        );
    }
    // `#abcd` is the four-digit form `Color::from_hex` has always accepted at runtime; rejecting it here made a legal color a parse error.
    for good in ["#abc", "#abcd", "#3d78fa", "#3d78fa80"] {
        let src = format!("[style]\n@card\n    fill: {good}\n[view]\ncol\n");
        assert!(parse(&src).is_ok(), "expected accept of {good}");
    }
}

#[test]
fn control_flow_nodes_carry_their_source_line() {
    let src =
        "[view]\ncol\n    if flag\n        text \"a\"\n    for x in xs\n        text \"{x}\"\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!();
    };
    let ViewNode::IfBlock(if_block) = &col.children[0] else {
        panic!();
    };
    assert_eq!(if_block.line, 3);
    let ViewNode::ForBlock(for_block) = &col.children[1] else {
        panic!();
    };
    assert_eq!(for_block.line, 5);
}

#[test]
fn parses_preview_sections() {
    let src = "[logic]\n[view]\ncol\n    text \"x\"\n\n[preview \"Default\"]\ncounter\n\n[preview \"Tall\" width:360 dark]\nbox\n    text \"hi\"\n";
    let doc = parse(src).unwrap();
    assert_eq!(doc.view.nodes.len(), 1);
    assert_eq!(doc.previews.len(), 2);

    assert_eq!(doc.previews[0].name, "Default");
    assert!(
        doc.previews[0].options.is_empty(),
        "an unqualified preview carries no options"
    );
    let ViewNode::Element(comp) = &doc.previews[0].body[0] else {
        panic!("preview body should be a view element");
    };
    assert_eq!(comp.tag, "counter");

    assert_eq!(doc.previews[1].name, "Tall");
    assert_eq!(
        doc.previews[1].options,
        vec![
            StyleProp {
                key: "width".to_string(),
                value: "360".to_string(),
            },
            StyleProp {
                key: "dark".to_string(),
                value: String::new(),
            },
        ]
    );
    let ViewNode::Element(b) = &doc.previews[1].body[0] else {
        panic!();
    };
    assert_eq!(b.tag, "box");
    assert_eq!(b.children.len(), 1);
}
/// A value whose delimiters are still open at end of line continues onto the next, so a closure can be written where it is used instead of being bound in `[logic]` and referred to by name. Without this a `canvas` could never carry its own drawing, and the only way to place one was the `widget` escape.
#[test]
fn a_value_with_open_delimiters_continues_onto_the_next_line() {
    let src = "[view]\ncol\n    canvas paint:(|rect| {\n        let a = 1;\n        draw(rect, a)\n    }) width:10\n";
    let doc = parse(src).expect("multi-line value parses");
    let ViewNode::Element(col) = &doc.view.nodes[0] else {
        panic!("expected the column");
    };
    let ViewNode::Element(canvas) = &col.children[0] else {
        panic!("expected the canvas");
    };
    let paint = canvas
        .attributes
        .iter()
        .find(|a| a.key == "paint")
        .expect("paint survived the join");
    assert!(
        paint.value.text().contains("let a = 1;") && paint.value.text().contains("draw(rect, a)"),
        "the whole closure is one value: {:?}",
        paint.value.text()
    );
    assert!(
        canvas.attributes.iter().any(|a| a.key == "width"),
        "and an attribute after the closing paren is still an attribute"
    );
}

const PREVIEWS_EXAMPLE: &str = r#"[previews "Forms/Checkbox" layout:centered matrix:themes]
Use `toggle` for a setting that applies at once, a checkbox for one confirmed with a button.

[preview "Default"]
checkbox label:"I agree to the terms"

[preview "Bound" signals(agree:false)]
col gap:8
    checkbox selected:$agree label:"I agree"
    text "agree · {$agree}"

[play]
canvas.click(by_role(Role::CheckBox).named("I agree"))?;
canvas.expect_text("agree · true")?;
"#;

fn parse_err(src: &str) -> ParseError {
    parse(src).expect_err("the document should be refused")
}

#[test]
fn parses_the_previews_meta_args_and_play() {
    let doc = parse(PREVIEWS_EXAMPLE).unwrap();
    assert!(
        doc.view.nodes.is_empty(),
        "a previews-only file has no view"
    );

    let meta = doc.previews_meta.expect("the meta section");
    assert_eq!(meta.title.as_deref(), Some("Forms/Checkbox"));
    assert_eq!(
        meta.options,
        vec![
            StyleProp {
                key: "layout".into(),
                value: "centered".into(),
            },
            StyleProp {
                key: "matrix".into(),
                value: "themes".into(),
            },
        ]
    );
    assert_eq!(
        meta.body,
        "Use `toggle` for a setting that applies at once, a checkbox for one confirmed with a button."
    );
    assert_eq!(meta.line, 1);

    assert_eq!(doc.previews.len(), 2);
    let default = &doc.previews[0];
    assert!(default.args.is_empty() && default.play.is_none());

    let bound = &doc.previews[1];
    assert_eq!(bound.name, "Bound");
    assert!(bound.options.is_empty(), "`signals(…)` is not an option");
    assert_eq!(bound.args.len(), 1);
    assert_eq!(bound.args[0].name, "agree");
    assert_eq!(bound.args[0].default, Value::Expr("false".into()));
    assert!(PREVIEWS_EXAMPLE[bound.args[0].default_start..].starts_with("false)]"));
    let ViewNode::Element(col) = &bound.body[0] else {
        panic!("the variant's body is view markup");
    };
    assert_eq!(col.children.len(), 2);

    let play = bound.play.as_ref().expect("the play zone");
    assert_eq!(play.line, 12);
    assert_eq!(play.start_line, 13);
    assert_eq!(
        play.source,
        "canvas.click(by_role(Role::CheckBox).named(\"I agree\"))?;\ncanvas.expect_text(\"agree · true\")?;"
    );
}

#[test]
fn args_are_read_as_values_beside_the_live_signals() {
    let src = "[preview \"Mixed\" args(tone:Tone::Ink) signals(agree:false) matrix:themes]\nbox\n";
    let doc = parse(src).unwrap();
    let declared: Vec<(&str, ArgKind)> = doc.previews[0]
        .args
        .iter()
        .map(|arg| (arg.name.as_str(), arg.kind))
        .collect();
    assert_eq!(
        declared,
        [("tone", ArgKind::Value), ("agree", ArgKind::Signal)]
    );
    assert!(src[doc.previews[0].args[0].default_start..].starts_with("Tone::Ink)"));
}

#[test]
fn an_args_default_reads_like_an_attribute_value() {
    let src = "[view]\ncol\n\n[preview \"Labels\" signals(label:\"I agree\" count:(1 + 2) tint:#3d78fa) args:none]\nbutton label:$label\n";
    let doc = parse(src).unwrap();
    let preview = &doc.previews[0];
    let defaults: Vec<(&str, &Value)> = preview
        .args
        .iter()
        .map(|arg| (arg.name.as_str(), &arg.default))
        .collect();
    assert_eq!(
        defaults,
        vec![
            ("label", &Value::Quoted("I agree".into())),
            ("count", &Value::Expr("(1 + 2)".into())),
            ("tint", &Value::Expr("#3d78fa".into())),
        ]
    );
    assert!(src[preview.args[0].default_start..].starts_with("I agree\""));
    assert!(src[preview.args[1].default_start..].starts_with("(1 + 2)"));
    assert_eq!(
        preview.options,
        vec![StyleProp {
            key: "args".into(),
            value: "none".into(),
        }],
        "the `args:none` opt-out stays an option"
    );
}

#[test]
fn a_header_option_keeps_the_spaces_inside_its_brackets() {
    let src = "[previews matrix:(mode:[light dark] locale:[en ar]) group:\"A B\"]\n";
    let meta = parse(src).unwrap().previews_meta.unwrap();
    assert_eq!(meta.title, None, "the title is optional");
    assert_eq!(
        meta.options,
        vec![
            StyleProp {
                key: "matrix".into(),
                value: "(mode:[light dark] locale:[en ar])".into(),
            },
            StyleProp {
                key: "group".into(),
                value: "\"A B\"".into(),
            },
        ]
    );
    assert!(meta.body.is_empty());
}

#[test]
fn previews_is_a_header_of_its_own() {
    assert!(is_previews_header("[previews \"Forms/Checkbox\"]"));
    assert!(is_previews_header("[previews]"));
    assert!(!is_preview_header("[previews \"Forms/Checkbox\"]"));
    assert!(!is_previews_header("[preview \"Default\"]"));
    assert!(!is_previews_header("[previewsish]"));
}

#[test]
fn a_preview_file_holds_previews_without_a_view() {
    let src = "[logic]\nuse crate::checkbox::checkbox;\n\n[preview \"Default\"]\ncheckbox\n";
    let doc = parse(src).unwrap();
    assert!(doc.view.nodes.is_empty());
    assert!(doc.previews_meta.is_none());
    assert_eq!(doc.previews.len(), 1);
    assert_eq!(doc.logic.source, "use crate::checkbox::checkbox;");
}

#[test]
fn an_empty_play_zone_is_kept() {
    let doc = parse("[preview \"A\"]\nbox\n[play]\n\n[preview \"B\"]\nbox\n").unwrap();
    let play = doc.previews[0]
        .play
        .as_ref()
        .expect("an empty [play] is still there");
    assert!(play.source.is_empty());
    assert_eq!(play.start_line, 0);
    assert!(doc.previews[1].play.is_none());
}

#[test]
fn misplaced_preview_sections_are_refused() {
    let cases = [
        ("[view]\ncol\n[play]\nlet x = 1;\n", 3, "[play]"),
        (
            "[preview \"A\"]\nbox\n[play]\na();\n[play]\nb();\n",
            5,
            "[play]",
        ),
        ("[preview \"A\"]\nbox\n[previews \"T\"]\n", 3, "[previews]"),
        ("[previews \"T\"]\n[previews \"U\"]\n", 2, "[previews]"),
    ];
    for (src, line, names) in cases {
        let error = parse_err(src);
        assert_eq!(error.line, line, "{src:?}: {}", error.message);
        assert!(error.message.contains(names), "{src:?}: {}", error.message);
    }
}

#[test]
fn an_else_with_no_if_to_take_it_is_refused_rather_than_read_as_an_element() {
    let cases = [
        ("[view]\nif a\n    row\nelse\n    col\nelse\n    box\n", 6),
        ("[view]\ncol\n    else\n        box\n", 3),
        ("[view]\nif a\n    row\n    else if b\n        box\n", 4),
    ];
    for (src, line) in cases {
        let error = parse_err(src);
        assert_eq!(error.line, line, "{src:?}: {}", error.message);
        assert!(error.message.contains("`else`"), "{}", error.message);
    }
}

#[test]
fn a_header_left_open_or_of_no_section_is_refused_rather_than_read_as_an_element() {
    let cases = [
        ("[view]\ncol\n[preview \"A\"\nbox\n", 3, "`[preview`"),
        (
            "[view]\ncol\n[preview \"A \n    text \"b\" grow:1\n",
            3,
            "`[preview`",
        ),
        ("[view]\ncol\n    [play\n", 3, "`[play`"),
        ("[view]\ncol\n\n[script]\nbox\n", 4, "`[script]`"),
    ];
    for (src, line, names) in cases {
        let error = parse_err(src);
        assert_eq!(error.line, line, "{src:?}: {}", error.message);
        assert!(error.message.contains(names), "{src:?}: {}", error.message);
    }
}

#[test]
fn a_section_out_of_its_place_is_refused_rather_than_dropped() {
    let cases = [
        ("[view]\ncol\n[logic]\nlet x = 1;\n", 4, "[logic]"),
        ("[style]\n@a: pad:1\n[logic]\nlet x = 1;\n", 4, "[logic]"),
        ("[view]\ncol\n\n[style]\n@a: pad:1\n", 5, "[style]"),
        (
            "[view]\ncol\n[style]\n\n[preview \"A\"]\nbox\n",
            5,
            "[preview",
        ),
    ];
    for (src, line, names) in cases {
        let error = parse_err(src);
        assert_eq!(error.line, line, "{src:?}: {}", error.message);
        assert!(error.message.contains(names), "{src:?}: {}", error.message);
    }
}

#[test]
fn a_line_that_lines_up_with_nothing_is_refused_in_a_preview_and_in_a_named_view() {
    for header in ["[preview \"A\"]", "[view]\n[view \"part\"]"] {
        let src = format!("{header}\n    row\n  text\n\n[preview \"B\"]\nbox\n");
        let error = parse_err(&src);
        assert_eq!(error.line, 2 + header.lines().count(), "{src:?}");
        assert!(error.message.contains("indentation"), "{}", error.message);
    }
}

#[test]
fn malformed_preview_headers_are_refused() {
    let cases = [
        ("[previews \"T\" signals(a:1)]\n", "belong on a `[preview]`"),
        ("[previews \"T\" args(a:1)]\n", "belong on a `[preview]`"),
        (
            "[preview \"A\" args(a:1 a:2)]\nbox\n",
            "`args(…)` declares `a` twice",
        ),
        (
            "[preview \"A\" signals(a:1) args(a:2)]\nbox\n",
            "either a signal in `signals(…)` or a value in `args(…)`",
        ),
        (
            "[preview \"A\" args(a:1) args(b:2)]\nbox\n",
            "one `args(…)`",
        ),
        (
            "[preview \"A\" values(a:1)]\nbox\n",
            "`values(…)` is spelled `args(…)`",
        ),
        (
            "[preview \"A\" args(v)]\nbox\n",
            "`args(…)` declares `name:default` pairs",
        ),
        ("[preview \"A\" signals(agree)]\nbox\n", "`name:default`"),
        ("[preview \"A\" signals(agree:)]\nbox\n", "needs a default"),
        ("[preview \"A\" signals(a:1 a:2)]\nbox\n", "twice"),
        (
            "[preview \"A\" signals(a:1) signals(b:2)]\nbox\n",
            "one `signals(…)`",
        ),
        ("[preview \"A\" signals(a:(1]\nbox\n", "unterminated"),
        ("[preview \"A\" width(360)]\nbox\n", "`width:(…)`"),
        ("[preview Default]\nbox\n", "quoted name"),
        ("[preview width:360 \"A\"]\nbox\n", "quoted name"),
    ];
    for (src, needle) in cases {
        let error = parse_err(src);
        assert!(error.message.contains(needle), "{src:?}: {}", error.message);
    }
}

#[test]
fn a_line_knows_its_preview_section() {
    let section = |line| find_section_at(PREVIEWS_EXAMPLE, line);
    assert_eq!(section(0), Section::Previews);
    assert_eq!(section(1), Section::Prose);
    assert_eq!(section(3), Section::Preview);
    assert_eq!(section(4), Section::View);
    assert_eq!(section(8), Section::View);
    assert_eq!(section(11), Section::Play);
    assert_eq!(section(12), Section::Play);

    let after_play = "[preview \"A\"]\nbox\n[play]\na();\n[preview \"B\"]\nbox\n";
    assert_eq!(
        find_section_at(after_play, 5),
        Section::View,
        "a preview after a play zone is markup again"
    );
    assert_eq!(section_opened_by("[preview \"B\"]"), Some(Section::View));
    assert_eq!(section_opened_by("[previews]"), Some(Section::Prose));
    assert_eq!(section_opened_by("[play]"), Some(Section::Play));
    assert_eq!(section_opened_by("box"), None);
}

#[test]
fn every_word_that_opens_a_control_flow_line_is_a_keyword() {
    for (word, keyword) in [
        ("if", ControlFlowKeyword::If),
        ("else", ControlFlowKeyword::Else),
        ("for", ControlFlowKeyword::For),
        ("match", ControlFlowKeyword::Match),
        ("let", ControlFlowKeyword::Let),
    ] {
        assert_eq!(ControlFlowKeyword::of(word), Some(keyword), "{word}");
    }
    assert_eq!(ControlFlowKeyword::of("col"), None);
    assert_eq!(ControlFlowKeyword::of("None"), None);
}

#[test]
fn a_match_arm_line_is_a_direct_child_of_the_match_that_is_no_note() {
    let src = "[view]\ncol\n    match mode()\n        // The empty case.\n        None\n            text \"none\"\n            match inner()\n                On\n                    box\n        Some(mode)\n            box\n    text \"after\"\n[preview \"A\"]\nNone\n";
    let arms: Vec<usize> = match_arm_lines(src)
        .into_iter()
        .enumerate()
        .filter_map(|(line, arm)| arm.then_some(line))
        .collect();
    assert_eq!(arms, vec![4, 7, 9]);
}

#[test]
fn a_match_arm_written_with_an_arrow_is_refused_on_its_line_with_its_pattern() {
    for (arm, pattern) in [
        ("Some(x) =>", "Some(x)"),
        ("Some(x) => text \"{x}\"", "Some(x)"),
        ("Some(x) => {", "Some(x)"),
        ("Key::Char('\"')=>", "Key::Char('\"')"),
        ("n if n >= 3 =>", "n if n >= 3"),
    ] {
        let error = parse_err(&format!(
            "[view]\nmatch $chosen\n    None\n        text \"none\"\n    {arm}\n        text \"some\"\n"
        ));
        assert_eq!(error.line, 5, "{arm}");
        assert_eq!(
            error.message,
            format!(
                "an arm is the pattern alone, with what it draws indented under it: write `{pattern}`"
            )
        );
    }
}

#[test]
fn a_match_says_last_that_its_arms_swap() {
    let header = |line: &str| {
        let doc = parse(&format!("[view]\n{line}\n    _\n        text \"x\"\n")).unwrap();
        let ViewNode::MatchBlock(block) = doc.view.nodes[0].clone() else {
            panic!("expected a match block");
        };
        (block.scrutinee, block.binding, block.key_expr, block.swap)
    };
    let text = |text: &str| Some(text.to_string());
    assert_eq!(header("match $form"), ("$form".into(), None, None, false));
    assert_eq!(
        header("match $form swap"),
        ("$form".into(), None, None, true)
    );
    assert_eq!(
        header("match $form as f key f.side swap"),
        ("$form".into(), text("f"), text("f.side"), true)
    );
    assert_eq!(header("match swap"), ("swap".into(), None, None, false));
}

#[test]
fn an_arrow_inside_a_pattern_or_its_guard_is_not_the_arm_s() {
    let doc = parse(
        "[view]\nmatch label()\n    \"a => b\"\n        text \"x\"\n    s if matches!(s, _ => true)\n        text \"y\"\n",
    )
    .unwrap();
    let ViewNode::MatchBlock(block) = &doc.view.nodes[0] else {
        panic!("expected a match block");
    };
    let patterns: Vec<&str> = block.arms.iter().map(|arm| arm.pattern.as_str()).collect();
    assert_eq!(patterns, ["\"a => b\"", "s if matches!(s, _ => true)"]);
}

#[test]
fn every_line_has_the_section_a_lookup_of_it_finds() {
    let sections = line_sections(PREVIEWS_EXAMPLE);
    assert_eq!(sections.len(), PREVIEWS_EXAMPLE.lines().count());
    for (line, section) in sections.into_iter().enumerate() {
        assert_eq!(
            section,
            find_section_at(PREVIEWS_EXAMPLE, line as u32),
            "line {line}"
        );
    }
}

#[test]
fn an_args_default_may_be_a_braced_struct_literal() {
    let src = "[view]\ncol\n\n[preview \"A\" signals(x:Foo{ a: 1 } y:(Bar { b: 2 }) n:2)]\nbox\n";
    let preview = &parse(src).unwrap().previews[0];
    assert_eq!(preview.args.len(), 3);
    assert_eq!(preview.args[0].default, Value::Expr("Foo{ a: 1 }".into()));
    assert_eq!(
        preview.args[1].default,
        Value::Expr("(Bar { b: 2 })".into())
    );
    assert_eq!(preview.args[2].default, Value::Expr("2".into()));
}

#[test]
fn a_header_option_may_hold_braces() {
    let src = "[view]\ncol\n\n[preview \"A\" matrix:{ a b } dark]\nbox\n";
    let preview = &parse(src).unwrap().previews[0];
    let options: Vec<(&str, &str)> = preview
        .options
        .iter()
        .map(|o| (o.key.as_str(), o.value.as_str()))
        .collect();
    assert_eq!(options, vec![("matrix", "{ a b }"), ("dark", "")]);
}

#[test]
fn a_view_attribute_value_with_braces_stays_one_token() {
    let src = "[view]\nbox on_press:(|| f(Foo { a: 1 })) gap:8\n";
    let doc = parse(src).unwrap();
    let ViewNode::Element(el) = &doc.view.nodes[0] else {
        panic!("an element");
    };
    assert_eq!(el.attributes.len(), 2);
}

/// `use` in `[style]` is Rust's own spelling, with class names where Rust has items, and `pub` is what makes a class one to import.
#[test]
fn parses_style_imports_and_pub_classes() {
    let doc = parse(
        "[style]\nuse crate::styles::{mono, line as rule};\nuse super::shared::card;\nuse self::parts::*;\npub @mono: gap:2\n@local\n    gap: 4\n[view]\ncol\n",
    )
    .unwrap();
    let imports = &doc.style.imports;
    assert_eq!(imports.len(), 3);
    assert_eq!(imports[0].module, ["crate", "styles"]);
    assert_eq!(imports[0].line, 2);
    let StyleImportItems::Names(names) = &imports[0].items else {
        panic!("named");
    };
    assert_eq!(names[1].name, "line");
    assert_eq!(names[1].local(), "rule");
    assert_eq!(imports[1].module, ["super", "shared"]);
    assert_eq!(imports[2].items, StyleImportItems::Glob);
    assert!(doc.style.classes[0].public && doc.style.classes[0].name == "mono");
    assert!(!doc.style.classes[1].public);
}

#[test]
fn a_malformed_style_import_is_refused() {
    for (src, why) in [
        ("[style]\nuse crate::styles::mono\n", "ends with `;`"),
        ("[style]\nuse styles::mono;\n", "`crate`, `super` or `self`"),
        ("[style]\nuse crate::styles::{};\n", "names no class"),
        (
            "[style]\npub use crate::styles::mono;\n",
            "write `pub @name`",
        ),
    ] {
        let error = parse(src).expect_err(src);
        assert!(error.message.contains(why), "{src}: {}", error.message);
    }
}

#[test]
fn a_second_content_string_is_an_error_on_its_line() {
    let err = parse("[view]\nbox\n    text \"a\" \"b\"\n").unwrap_err();
    assert_eq!(err.line, 3);
    assert!(err.message.contains("content string"), "{}", err.message);
}

#[test]
fn the_words_of_a_text_in_parentheses_are_refused_with_the_string_to_write() {
    for (header, write) in [
        ("text (name()) bold", r#"text "{name()}""#),
        ("text size:12 (name())", r#"text "{name()}""#),
        ("text (\"Hello\")", r#"text "Hello""#),
        (r#"text (label("a"))"#, r#"text "{label(\"a\")}""#),
        ("span (name())", r#"span "{name()}""#),
        ("text(name())", r#"text "{name()}""#),
        ("text(\"Hi\")", r#"text "Hi""#),
        ("text(t\"greeting\")", r#"text t"greeting""#),
        ("text(name()) size:12", r#"text "{name()}""#),
        ("text ()", r#"text "…""#),
        ("text()", r#"text "…""#),
    ] {
        let error = parse_err(&format!("[view]\nbox\n    {header}\n"));
        assert_eq!(error.line, 3, "{header}");
        let tag = &write[..4];
        assert_eq!(
            error.message,
            format!("the words of a `{tag}` are a string: write `{write}`")
        );
        parse(&format!("[view]\nbox\n    {write}\n")).expect("what it says to write is read");
    }
}

#[test]
fn words_a_string_cannot_hold_are_named_on_the_line_above() {
    for (header, message, written) in [
        (
            r#"text (format!("{:?}", name())) bold"#,
            r#"a `{…}` in the words of a `text` ends at its first `}`: write `let words = format!("{:?}", name())` on the line above, and `text "{words}"`"#,
            "let words = format!(\"{:?}\", name())\n    text \"{words}\" bold",
        ),
        (
            r#"text (format!("{:?}", $x))"#,
            r#"a `{…}` in the words of a `text` ends at its first `}`: write `let words = memo(move || …)` on the line above, of `format!("{:?}", $x)` with `x.get()` for `$x`, and `text "{$words}"`"#,
            "let words = memo(move || format!(\"{:?}\", x.get()))\n    text \"{$words}\"",
        ),
        (
            r#"text "a" (format!("{:?}", name()))"#,
            r#"a `{…}` in the words of a `text` ends at its first `}`: write `let words = format!("{:?}", name())` on the line above, and `{words}` inside the string it has"#,
            "let words = format!(\"{:?}\", name())\n    text \"a{words}\"",
        ),
    ] {
        let error = parse_err(&format!("[view]\nbox\n    {header}\n"));
        assert_eq!(error.message, message, "{header}");
        parse(&format!("[view]\nbox\n    {written}\n")).expect("what it says to write is read");
    }
}

#[test]
fn a_text_that_has_its_string_is_not_told_to_write_one() {
    for header in ["text \"a\" (b)", "text (b) \"a\"", "text(b) \"a\""] {
        let error = parse_err(&format!("[view]\nbox\n    {header}\n"));
        assert_eq!(error.line, 3, "{header}");
        assert_eq!(
            error.message,
            "a `text` takes its words as one string, and this one has it: write `{b}` inside that string, or name the attribute it is the value of, `key:(b)`"
        );
    }
}

#[test]
fn a_value_in_parentheses_with_no_attribute_asks_for_its_name() {
    for header in ["row (gap())", "(gap())"] {
        let error = parse_err(&format!("[view]\nbox\n    {header}\n"));
        assert_eq!(error.line, 3, "{header}");
        assert_eq!(
            error.message,
            "`(gap())` names no attribute: write the one it is the value of, `key:(gap())`"
        );
    }
}

/// An element called like a function, or an attribute on a line of its own that misses its colon: the header alone does not say which, so the answer covers both, and what it says to write for either is read.
#[test]
fn a_header_called_like_a_function_is_told_how_an_element_and_an_attribute_are_written() {
    let error = parse_err("[view]\nbox\n    card(gap())\n");
    assert_eq!(error.line, 3);
    assert_eq!(
        error.message,
        "an element takes no parentheses: name the attribute of `card` it is the value of, `card key:(gap())`, or write `card:(gap())` if `card` is an attribute of the element above"
    );
    parse("[view]\nbox\n    card key:(gap())\n").expect("an element");
    parse("[view]\nbox\n    card:(gap())\n").expect("an attribute of the box");

    let error = parse_err("[view]\nbox\n    card()\n");
    assert_eq!(
        error.message,
        "an element takes no parentheses: write `card` alone"
    );
}

#[test]
fn a_repeated_attribute_key_is_an_error_on_its_line() {
    for header in [
        "text \"a\" size:1 size:2",
        "text \"a\" bold bold",
        "text \"a\" transition(opacity 1s) transition(opacity 2s)",
    ] {
        let err = parse(&format!("[view]\nbox\n    {header}\n")).unwrap_err();
        assert_eq!(err.line, 3, "{header}");
        assert!(err.message.contains("given twice"), "{}", err.message);
    }
}

#[test]
fn named_views_follow_the_view_each_with_its_body() {
    let doc = parse("[view]\ncol\n    view card\n\n[view \"card\"]\nrow\n    text \"Hi\"\n\n[view \"line\"]\ntext \"x\"\n").unwrap();
    let names: Vec<&str> = doc
        .named_views
        .iter()
        .map(|view| view.name.as_str())
        .collect();
    assert_eq!(names, ["card", "line"]);
    assert_eq!(doc.named_views[0].body.len(), 1);
    assert_eq!(doc.view.nodes.len(), 1);
}

#[test]
fn a_named_view_names_the_values_it_is_handed_with_their_types_where_they_are_written() {
    let source = "[view]\nview card with:(1, 2)\n\n[view \"card\" with:(label: &'static str, pick: fn(u8, u8) -> Vec<(u8, u8)>)]\nrow\n";
    let doc = parse(source).unwrap();
    let written: Vec<(&str, &str)> = doc.named_views[0]
        .params
        .iter()
        .map(|param| {
            (
                &source[param.name_start..][..param.name.len()],
                &source[param.ty_start..][..param.ty.len()],
            )
        })
        .collect();
    assert_eq!(
        written,
        [
            ("label", "&'static str"),
            ("pick", "fn(u8, u8) -> Vec<(u8, u8)>")
        ]
    );
}

#[test]
fn what_a_named_view_is_handed_is_a_name_and_a_type_each() {
    for (list, said) in [
        ("with:()", "names no value"),
        ("with:(a)", "write its name and its type"),
        ("with:(a: )", "write its name and its type"),
        ("with:(a: u8, a: u8)", "names `a` twice"),
        ("with:(props: u8)", "the component's own"),
        ("with:a: u8", "a named view is"),
        ("pad:3", "a named view is"),
    ] {
        let source = format!("[view]\nrow\n\n[view \"card\" {list}]\nrow\n");
        let error = parse(&source).unwrap_err();
        assert!(error.message.contains(said), "{list}: {}", error.message);
        assert_eq!(error.line, 4, "{list}");
    }
}

#[test]
fn a_named_view_needs_one_quoted_identifier_and_a_name_of_its_own() {
    for (src, said) in [
        (
            "[view]\ntext \"a\"\n[view \"two words\"]\ntext \"b\"\n",
            "quoted identifier",
        ),
        (
            "[view]\ntext \"a\"\n[view card]\ntext \"b\"\n",
            "quoted identifier",
        ),
        (
            "[view]\ntext \"a\"\n[view \"c\"]\ntext \"b\"\n[view \"c\"]\ntext \"d\"\n",
            "written twice",
        ),
    ] {
        let error = parse(src).unwrap_err();
        assert!(error.message.contains(said), "{src}: {}", error.message);
    }
}

#[test]
fn an_else_with_anything_but_an_if_after_it_is_refused() {
    let error = parse_err("[view]\nif a\n    row\nelse b\n    col\n");
    assert_eq!(error.line, 4);
    assert!(error.message.contains("else"), "{}", error.message);
}

#[test]
fn a_gap_without_a_value_is_refused() {
    let error = parse_err("[view]\nfor row in rows gap:\n    text\n");
    assert_eq!(error.line, 2);
    assert!(error.message.contains("gap:"), "{}", error.message);
}

#[test]
fn an_inline_class_without_a_name_is_refused_as_one_over_lines_is() {
    for src in ["[style]\n@: pad:1\n", "[style]\n@\n    pad: 1\n"] {
        let error = parse_err(src);
        assert_eq!(error.line, 2, "{src:?}");
        assert!(error.message.contains("name"), "{}", error.message);
    }
}

#[test]
fn a_value_left_open_ends_at_its_last_word() {
    let doc = parse("[view]\nrow on_press:(|| go()\n    text\n\n\n").unwrap();
    let ViewNode::Element(row) = &doc.view.nodes[0] else {
        panic!("expected an element");
    };
    assert_eq!(
        row.attributes[0].value,
        Value::Expr("(|| go()\n    text".into())
    );
}

#[test]
fn a_view_after_what_follows_the_view_is_refused_rather_than_read_as_part_of_it() {
    for before in ["[preview \"A\"]", "[view]\n[view \"part\"]"] {
        let error = parse_err(&format!("{before}\nrow\n\n[view]\ncol\n"));
        assert_eq!(error.line, 3 + before.lines().count());
        assert!(error.message.contains("[view]"), "{}", error.message);
    }
}

#[test]
fn a_closure_is_told_from_an_expression_that_holds_one() {
    for closure in [
        "|| go()",
        "move |x| go(x)",
        "(|a, b| f((a, [b])))",
        "( move || { go() } )",
    ] {
        assert!(starts_closure(closure), "{closure}");
        assert!(Value::Expr(closure.into()).is_closure(), "{closure}");
        assert!(!Value::Quoted(closure.into()).is_closure(), "{closure}");
    }
    for other in [
        "go",
        "moved",
        "move_to(|x| x)",
        "(|x| x)(1)",
        "(|x| x)(1).or(y)",
        "",
    ] {
        assert!(!starts_closure(other), "{other}");
        assert!(!Value::Expr(other.into()).is_closure(), "{other}");
    }
}

#[test]
fn attributes_are_equal_by_key_and_value_wherever_they_stand() {
    let attr = |key: &str, value: Value, value_start| Attr {
        key: key.into(),
        value,
        value_start,
    };
    let gap = attr("gap", Value::Expr("8".into()), 0);
    assert_eq!(gap, attr("gap", Value::Expr("8".into()), 40));
    assert_ne!(gap, attr("pad", Value::Expr("8".into()), 0));
    assert_ne!(gap, attr("gap", Value::Quoted("8".into()), 0));
}

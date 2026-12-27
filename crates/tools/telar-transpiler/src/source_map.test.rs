use super::*;

/// The half that was already persisted, unchanged: a `[logic]` line is transpiled 1:1 under a fixed indent, so rustc's columns come back by subtracting it.
#[test]
fn a_logic_span_comes_back_minus_the_indent_the_transpiler_added() {
    let rsx = "[logic]\nlet count = signal(0);\n\n[view]\ncolumn\n";
    let generated = "fn demo() {\n    let count = signal(0);\n}\n";
    let map = SourceMap::new(vec![None, Some(1), None], vec![]);

    let at = generated.find("count").unwrap() as u32;
    let span = map.locate(generated, at, at + 5, rsx).unwrap();
    let start = rsx.find("count").unwrap() as u32;
    assert_eq!(
        span,
        RsxSpan::Exact {
            start,
            end: start + 5
        }
    );
}

/// The half that was not, and the reason this module exists: a verbatim `[view]` expression is the same bytes in both files, so rustc's columns land on it exactly.
#[test]
fn a_verbatim_view_expression_maps_byte_for_byte() {
    let rsx = "[view]\ncol\n    text \"{name}\"\n";
    let generated = "fn c() {\n    text(format!(\"{}\", name))\n}\n";
    let rsx_start = rsx.find("name").unwrap() as u32;
    let gen_start = generated.find("name").unwrap() as u32;
    let map = SourceMap::new(
        vec![],
        vec![ExprSpan {
            rsx_start,
            len: 4,
            gen_start,
        }],
    );

    assert_eq!(
        map.locate(generated, gen_start, gen_start + 4, rsx),
        Some(RsxSpan::Exact {
            start: rsx_start,
            end: rsx_start + 4
        })
    );
}

/// And the case that has to stay wide. A `[view]` line the transpiler rewrote has no column correspondence at all, so the honest answer is the line.
#[test]
fn a_rewritten_view_line_widens_to_the_whole_line() {
    let rsx = "[logic]\nlet x = 1;\n\n[view]\ntext \"hi\"\n";
    let generated = "fn demo() {\n    Text::new(\"hi\")\n}\n";
    let map = SourceMap::new(vec![None, Some(4), None], vec![]);

    let at = generated.find("Text").unwrap() as u32;
    assert_eq!(
        map.locate(generated, at, at + 4, rsx),
        Some(RsxSpan::Line(4))
    );
}

#[test]
fn a_boilerplate_line_maps_to_nothing() {
    let map = SourceMap::new(vec![None], vec![]);
    assert_eq!(map.locate("boilerplate\n", 0, 3, "x\n"), None);
}

/// The sidecar has to carry both halves or the CLI is back to underlining lines.
#[test]
fn both_halves_survive_the_round_trip_through_json() {
    let map = SourceMap::new(
        vec![None, Some(3)],
        vec![ExprSpan {
            rsx_start: 7,
            len: 4,
            gen_start: 21,
        }],
    );
    let back = SourceMap::from_json(&map.to_json()).unwrap();
    assert_eq!(back.lines, vec![None, Some(3)]);
    assert_eq!(back.exprs.len(), 1);
    assert_eq!(
        (
            back.exprs[0].rsx_start,
            back.exprs[0].len,
            back.exprs[0].gen_start
        ),
        (7, 4, 21)
    );
}

/// A multibyte line ahead of the span: the offsets are bytes throughout, so nothing has to agree about what a column is.
#[test]
fn offsets_stay_right_after_a_multibyte_line() {
    let rsx = "[logic]\nlet título = 1;\nlet n = 2;\n";
    let generated = "fn c() {\n    let título = 1;\n    let n = 2;\n}\n";
    let map = SourceMap::new(vec![None, Some(1), Some(2), None], vec![]);

    let at = generated.find("n = 2").unwrap() as u32;
    let start = rsx.find("n = 2").unwrap() as u32;
    assert_eq!(
        map.locate(generated, at, at + 1, rsx),
        Some(RsxSpan::Exact {
            start,
            end: start + 1
        })
    );
}

#[test]
fn a_play_span_comes_back_minus_the_indent_the_transpiler_added() {
    let rsx = "[view]\ncol\n\n[preview \"A\"]\ncol\n\n[play]\ncanvas.click(by_text(\"Go\"))?;\n";
    let generated = "fn play(canvas: &mut Play) {\n    canvas.click(by_text(\"Go\"))?;\n}\n";
    let map = SourceMap::new(vec![None, Some(7), None], vec![]);

    let at = generated.find("by_text").unwrap() as u32;
    let start = rsx.find("by_text").unwrap() as u32;
    assert_eq!(
        map.locate(generated, at, at + 7, rsx),
        Some(RsxSpan::Exact {
            start,
            end: start + 7
        })
    );
}

/// Every name a `[logic]` line holds, wherever the transpiler copies the line to: a `use` it puts an attribute before, an item, a field of `Props` whose default it moves, a statement of the body, a signal it keeps across a reload. A name the generated line does not hold where the author's does widens to the line rather than to other text.
#[test]
fn a_name_on_any_logic_line_comes_back_to_itself() {
    let rsx = "[logic]\nuse kit::{First, second_thing};\npub(crate) use kit::third as fourth;\n\nconst LIMIT: usize = ceiling();\n\n/// What it takes.\npub struct Props {\n    #[props(into)]\n    pub heading: Reactive<Caption>,\n    pub width_kept: Pixels = narrowest(),\n}\n\nlet chosen = signal(starting_at(LIMIT));\nlet shown = {\n    let inner = chosen;\n    wrapped(inner)\n};\n\n[view]\ncol\n    text \"x\"\n";
    let document = telar_parser::parse(rsx).unwrap();
    let imports = crate::style_import::ResolvedImports::unresolvable(&document.style);
    for hot_reload in [false, true] {
        let out = crate::codegen::transpile(crate::codegen::TranspileInput {
            document: &document,
            source: rsx,
            component_name: "demo",
            theme_type: None,
            assets: None,
            prelude: &[],
            library: false,
            hot_reload,
            rsx_path: None,
            imports: &imports,
        })
        .unwrap();
        let map = SourceMap::new(out.source_map, out.expr_spans);
        for name in [
            "First",
            "second_thing",
            "third",
            "fourth",
            "ceiling",
            "heading",
            "Caption",
            "width_kept",
            "Pixels",
            "starting_at",
            "wrapped",
        ] {
            let at = out
                .rust_code
                .find(name)
                .unwrap_or_else(|| panic!("`{name}` is not in:\n{}", out.rust_code));
            let found = map
                .locate(&out.rust_code, at as u32, (at + name.len()) as u32, rsx)
                .unwrap_or_else(|| panic!("`{name}` came from no line"));
            let RsxSpan::Exact { start, end } = found else {
                panic!("`{name}` widened to {found:?} in:\n{}", out.rust_code);
            };
            assert_eq!(&rsx[start as usize..end as usize], name);
        }
        let renamed = out.rust_code.find("DemoProps {").unwrap() as u32;
        assert_eq!(
            map.locate(&out.rust_code, renamed, renamed + 9, rsx),
            Some(RsxSpan::Line(7)),
            "a name the author did not write"
        );
    }
}

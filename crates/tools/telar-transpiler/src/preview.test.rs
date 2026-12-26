use crate::{TranspiledSource, transpile_source};

const PROPS: &str =
    "[logic]\npub struct Props {\n    pub label: String,\n}\n\n[view]\ntext \"x\"\n\n";

fn transpiled(previews: &str) -> TranspiledSource {
    let source = format!("{PROPS}{previews}");
    let out = transpile_source(&source, "checkbox", None, None).expect("the fixture transpiles");
    if let Err(e) = syn::parse_file(&out.rust_code) {
        panic!("generated code does not parse: {e}\n{}", out.rust_code);
    }
    out
}

fn code(previews: &str) -> String {
    transpiled(previews).rust_code
}

/// The 1-based `.rsx` line the generated line holding `needle` maps back to.
fn rsx_line_of(out: &TranspiledSource, needle: &str) -> Option<u32> {
    let line = out
        .rust_code
        .lines()
        .position(|line| line.contains(needle))?;
    out.source_map[line].map(|line| line + 1)
}

/// The `.rsx` line a preview header sits on, past the [`PROPS`] prefix.
fn line_in(previews: &str, header: &str) -> u32 {
    let source = format!("{PROPS}{previews}");
    source
        .lines()
        .position(|line| line.starts_with(header))
        .unwrap() as u32
        + 1
}

#[test]
fn previews_compile_only_where_previews_are_on() {
    let code = code("[preview \"Default\"]\ncheckbox\n");
    let (component, previews) = code
        .split_once("::telar::__previews! {\n")
        .expect("the previews sit in the gate");
    assert!(
        component.contains("pub fn checkbox(props: CheckboxProps"),
        "{code}"
    );
    assert!(previews.contains("pub fn checkbox_preview_0("), "{code}");
    assert!(
        previews.contains("pub const CHECKBOX_PREVIEW_ENTRIES"),
        "{code}"
    );
    assert!(previews.trim_end().ends_with("];\n}"), "{code}");
}

/// The root's literal attributes are what its controls change; a value reading state or a closure is wired as written.
#[test]
fn the_roots_literals_are_read_through_the_args() {
    let code = code(
        "[preview \"Default\"]\ncheckbox label:\"I agree\" size:12 count:3u32 ghost on:true tone:Tone::Calm fill:#ff8800 on_change:(|v| log(v)) width:(1 + 2)\n",
    );
    for (key, value) in [
        ("label", "\"I agree\""),
        ("size", "::telar::__markup::Int(12)"),
        ("count", "3u32"),
        ("ghost", "true"),
        ("on", "true"),
        (
            "fill",
            "Color::rgba(255.0 / 255.0, 136.0 / 255.0, 0.0 / 255.0, 255.0 / 255.0)",
        ),
    ] {
        let read = format!(".{key}(::telar::__preview_arg!(__preview, \"{key}\", {value}))");
        assert!(code.contains(&read), "`{key}` is an arg: {read}\n{code}");
    }
    assert!(
        code.contains(".__forward_tone(::telar::__preview_arg!(__preview, \"tone\", Tone::Calm))"),
        "a path is an arg too, handed to the setter a named value goes to:\n{code}"
    );
    assert!(code.contains(".on_change(move "), "{code}");
    assert!(code.contains(".width(1 + 2)"), "{code}");
    assert!(
        code.contains(".__preview_actions(&actions).build()"),
        "the root logs its callbacks:\n{code}"
    );
    assert!(
        code.contains(
            ".args(&[::telar::preview::ArgSpec::new(\"label\").default(\"\\\"I agree\\\"\"), ::telar::preview::ArgSpec::new(\"size\").default(\"12.0\"), ::telar::preview::ArgSpec::new(\"count\").default(\"3\"), ::telar::preview::ArgSpec::new(\"ghost\").default(\"true\"), ::telar::preview::ArgSpec::new(\"on\").default(\"true\"), ::telar::preview::ArgSpec::new(\"tone\"), ::telar::preview::ArgSpec::new(\"fill\").default(\"#ff8800\")])"
        ),
        "each arg is declared, with the default its literal says:\n{code}"
    );
}

#[test]
fn args_none_keeps_the_roots_literals_fixed() {
    let code = code("[preview \"Fixed\" args:none]\ncheckbox label:\"I agree\"\n");
    assert!(code.contains(".label(\"I agree\")"), "{code}");
    assert!(!code.contains("__preview_arg!"), "{code}");
    assert!(!code.contains(".args(&["), "{code}");
    assert!(
        code.contains(".__preview_actions(&actions)"),
        "it still logs its callbacks:\n{code}"
    );
}

/// Only the root's literals are args: a call nested in a layout is part of what the preview builds around it, though as a call to the component under preview it still logs its callbacks.
#[test]
fn a_root_that_is_no_component_call_reads_no_literals() {
    let code = code(
        "[preview \"Stacked\"]\ncol gap:8\n    checkbox label:\"One\"\n    checkbox label:\"Two\"\n",
    );
    assert!(!code.contains("__preview_arg!"), "{code}");
    assert_eq!(
        code.matches(".__preview_actions(&actions)").count(),
        2,
        "{code}"
    );
    assert!(code.contains(".gap(8.0)"), "{code}");
}

#[test]
fn declared_args_are_live_signals_the_body_reads() {
    let previews = "[preview \"Bound\" signals(agree:false label:\"I agree\" tint:#102030 count:3u32 items:Vec::<u8>::new())]\ncol gap:8\n    checkbox selected:agree label:label\n    text \"agree · {$agree}\"\n";
    let out = transpiled(previews);
    let code = &out.rust_code;
    for (name, default) in [
        ("agree", "false"),
        ("label", "\"I agree\""),
        (
            "tint",
            "Color::rgba(16.0 / 255.0, 32.0 / 255.0, 48.0 / 255.0, 255.0 / 255.0)",
        ),
        ("count", "3u32"),
        ("items", "Vec::<u8>::new()"),
    ] {
        let signal =
            format!("let {name} = ::telar::__preview_signal!(__preview, \"{name}\", {default});");
        assert!(code.contains(&signal), "{signal}\n{code}");
    }
    assert!(
        code.contains(
            ".__forward_selected(::core::clone::Clone::clone(&agree)).__forward_label(label)"
        ),
        "the args are the handles the body names bare:\n{code}"
    );
    assert!(code.contains("agree.get()"), "{code}");
    let header = line_in(previews, "[preview \"Bound\"");
    assert_eq!(rsx_line_of(&out, "let agree ="), Some(header));
    assert!(
        code.contains(".args(&[::telar::preview::ArgSpec::new(\"agree\").binding(::telar::preview::ArgBinding::Live).default(\"false\"), ::telar::preview::ArgSpec::new(\"label\").binding(::telar::preview::ArgBinding::Live).default(\"\\\"I agree\\\"\"), ::telar::preview::ArgSpec::new(\"tint\").binding(::telar::preview::ArgBinding::Live).default(\"#102030\"), ::telar::preview::ArgSpec::new(\"count\").binding(::telar::preview::ArgBinding::Live).default(\"3\"), ::telar::preview::ArgSpec::new(\"items\").binding(::telar::preview::ArgBinding::Live)])"),
        "{code}"
    );
}

#[test]
fn declared_values_are_read_once_per_build() {
    let previews = "[preview \"Valued\" args(agree:false size:Size::Large) signals(open:true)]\ncol gap:8\n    checkbox selected:agree size:size on_change:(move |on| actions.log(\"on_change\", vec![on.to_string()]))\n";
    let out = transpiled(previews);
    let code = &out.rust_code;
    for line in [
        "let actions = __preview.actions();",
        "let agree = ::telar::__preview_arg!(__preview, \"agree\", false);",
        "let size = ::telar::__preview_arg!(__preview, \"size\", Size::Large);",
        "let open = ::telar::__preview_signal!(__preview, \"open\", true);",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
    assert!(!code.contains("agree.get()"), "{code}");
    assert!(
        !code.contains("::telar::__markup::kw::size"),
        "a value is its binding, not a word: {code}"
    );
    assert!(code.contains("actions.log(\"on_change\""), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".args(&[::telar::preview::ArgSpec::new(\"agree\").default(\"false\"), ::telar::preview::ArgSpec::new(\"size\"), ::telar::preview::ArgSpec::new(\"open\").binding(::telar::preview::ArgBinding::Live).default(\"true\")])"),
        "{code}"
    );
}

#[test]
fn a_dollar_on_a_value_or_the_action_log_is_refused_on_the_header() {
    let previews = "[preview \"Sigil\" args(tone:Tone::Ink)]\ncol\n    checkbox label:\"{$tone}\" on_change:(move |_| $actions.log(\"x\", Vec::new()))\n";
    let out = transpiled(previews);
    for (name, or_declare) in [
        ("tone", ", or declare it in `signals(…)` for one"),
        ("actions", ""),
    ] {
        let error = format!(
            "reads `${name}`, but `{name}` holds a plain value rather than a signal: write it bare, `{name}`{or_declare}"
        );
        assert!(out.rust_code.contains(&error), "{error}\n{}", out.rust_code);
        assert_eq!(
            rsx_line_of(&out, &error),
            Some(line_in(previews, "[preview \"Sigil\""))
        );
    }
}

#[test]
fn an_arg_named_like_the_action_log_is_refused() {
    let out = transpiled("[preview \"Clash\" args(actions:1)]\ncol\n");
    assert!(
        out.rust_code
            .contains("declares an arg named `actions`, which is the preview's action log"),
        "{}",
        out.rust_code
    );
}

/// A default written as Rust is copied byte for byte, so an error rustc reports on it lands on the text in the header.
#[test]
fn a_declared_default_maps_back_to_the_header() {
    let previews = "[preview \"Bound\" signals(items:Vec::<u8>::new())]\ncol\n";
    let out = transpiled(previews);
    let source = format!("{PROPS}{previews}");
    let span = out
        .expr_spans
        .iter()
        .find(|span| {
            let start = span.rsx_start as usize;
            &source[start..start + span.len as usize] == "Vec::<u8>::new()"
        })
        .expect("the default is a verbatim span");
    let generated = &out.rust_code[span.gen_start as usize..(span.gen_start + span.len) as usize];
    assert_eq!(generated, "Vec::<u8>::new()");
}

#[test]
fn a_declared_arg_the_root_also_sets_is_refused_on_the_header() {
    let previews = "[preview \"Twice\" signals(label:\"A\")]\ncheckbox label:\"B\"\n";
    let out = transpiled(previews);
    let error = "declares `label` in its header and also sets it as a literal on its root";
    assert!(out.rust_code.contains(error), "{}", out.rust_code);
    assert_eq!(
        rsx_line_of(&out, error),
        Some(line_in(previews, "[preview \"Twice\""))
    );
}

#[test]
fn the_meta_section_titles_every_variant_and_sets_what_they_share() {
    let code = code(
        "[previews \"Forms/Checkbox\" layout:centered tags:[forms] mode:dark]\nA checkbox.\n\n[preview \"Default\"]\ncheckbox\n\n[preview \"Wide\" layout:fullscreen tags:[slow] viewport:390x844 bg:#202020 locale:ar dir:rtl decorator:frames::card fixture:seed]\ncheckbox\n",
    );
    let (first, second) = code.split_once("--checkbox--wide").unwrap();
    let first = first.split_once("CHECKBOX_PREVIEW_ENTRIES").unwrap().1;
    assert!(first.contains(".title(\"Forms/Checkbox\")"), "{first}");
    assert!(first.contains(".docs(\"A checkbox.\")"), "{first}");
    assert!(
        second.contains(".docs(\"A checkbox.\")"),
        "every variant carries the prose:\n{second}"
    );
    assert!(
        first.contains(".layout(::telar::preview::Layout::Centered)"),
        "{first}"
    );
    assert!(first.contains(".mode(\"dark\")"), "{first}");
    assert!(first.contains(".tags(&[\"forms\"])"), "{first}");
    assert!(second.contains(".title(\"Forms/Checkbox\")"), "{second}");
    assert!(
        second.contains(".layout(::telar::preview::Layout::Fullscreen)"),
        "{second}"
    );
    assert!(second.contains(".tags(&[\"forms\", \"slow\"])"), "{second}");
    assert!(second.contains(".viewport(390.0, 844.0)"), "{second}");
    assert!(
        second
            .contains(".bg(Color::rgba(32.0 / 255.0, 32.0 / 255.0, 32.0 / 255.0, 255.0 / 255.0))"),
        "{second}"
    );
    assert!(
        second.contains(".locale(const { &::telar::i18n::locale_tag!(\"ar\") })"),
        "{second}"
    );
    assert!(second.contains(".dir(::telar::Direction::Rtl)"), "{second}");
    assert!(second.contains(".decorator(frames::card)"), "{second}");
    let build = code.split_once("fn checkbox_preview_1").unwrap().1;
    assert!(build.contains("    seed();\n"), "{build}");
}

#[test]
fn a_safe_area_is_asked_for_edge_by_edge_and_a_variant_s_own_wins() {
    let code = code(
        "[previews \"Overlays/Sheet\" safe_area:47,0,34,0]\n\n[preview \"Notched\"]\ncheckbox\n\n[preview \"Landscape\" safe_area:0,47,21,47]\ncheckbox\n",
    );
    let (first, second) = code.split_once("--checkbox--landscape").unwrap();
    assert!(
        first.contains(".safe_area(::telar::Insets::new(47.0, 0.0, 34.0, 0.0))"),
        "{first}"
    );
    assert!(
        second.contains(".safe_area(::telar::Insets::new(0.0, 47.0, 21.0, 47.0))"),
        "{second}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_matrix_is_named_or_written_out() {
    let code = code(
        "[preview \"Themes\" matrix:themes]\ncheckbox\n\n[preview \"Grid\" signals(agree:false) matrix:(mode:[light dark] locale:[en \"ar\"] dir:[ltr rtl] viewport:[390x844 phone] size:[12 16] label:[\"Save\" Primary] agree:[true false])]\ncheckbox size:12 label:\"Save\" selected:$agree\n",
    );
    assert!(
        code.contains(".matrix(::telar::preview::Matrix::Named(\"themes\"))"),
        "{code}"
    );
    assert!(
        code.contains(".matrix(::telar::preview::Matrix::Axes(&[::telar::preview::Axis::Mode(&[\"light\", \"dark\"]), ::telar::preview::Axis::Locale(const { &[::telar::i18n::locale_tag!(\"en\"), ::telar::i18n::locale_tag!(\"ar\")] }), ::telar::preview::Axis::Dir(&[::telar::Direction::Ltr, ::telar::Direction::Rtl]), ::telar::preview::Axis::Viewport(&[\"390x844\", \"phone\"]), ::telar::preview::Axis::Arg(\"size\", &[\"12\", \"16\"]), ::telar::preview::Axis::Arg(\"label\", &[\"\\\"Save\\\"\", \"Primary\"]), ::telar::preview::Axis::Arg(\"agree\", &[\"true\", \"false\"])]))"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn an_axis_written_alone_takes_every_value_it_has() {
    let code = code(
        "[preview \"Every\" signals(agree:false) matrix:(mode locale dir viewport size agree)]\ncheckbox size:regular selected:$agree\n",
    );
    assert!(
        code.contains(".matrix(::telar::preview::Matrix::Axes(&[::telar::preview::Axis::RegisteredModes, ::telar::preview::Axis::CatalogLocales, ::telar::preview::Axis::Dir(&[::telar::Direction::Ltr, ::telar::Direction::Rtl]), ::telar::preview::Axis::ProjectViewports, ::telar::preview::Axis::ArgValues(\"size\"), ::telar::preview::Axis::ArgValues(\"agree\")]))"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

/// Axes written together in parentheses vary side by side, each value a parenthesized pair, a repeated direction allowed where its locale differs.
#[test]
fn axes_written_together_vary_side_by_side() {
    let code = code(
        "[preview \"Paired\" matrix:(mode (dir locale):[(ltr en) (rtl ar) (rtl he)])]\ncheckbox\n",
    );
    assert!(
        code.contains(".matrix(::telar::preview::Matrix::Axes(&[::telar::preview::Axis::RegisteredModes, ::telar::preview::Axis::Together(&[::telar::preview::Axis::Dir(&[::telar::Direction::Ltr, ::telar::Direction::Rtl, ::telar::Direction::Rtl]), ::telar::preview::Axis::Locale(const { &[::telar::i18n::locale_tag!(\"en\"), ::telar::i18n::locale_tag!(\"ar\"), ::telar::i18n::locale_tag!(\"he\")] })])]))"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}
#[test]
fn a_matrix_the_transpiler_cannot_read_is_refused_on_its_header() {
    for (matrix, error) in [
        (
            "matrix:(dir:[up])",
            "`matrix:` axis `dir`: `up` is not ltr or rtl",
        ),
        (
            "matrix:(viewport:[a/b])",
            "`a/b` is not a size like 390x844",
        ),
        (
            "matrix:(control_size:[small large])",
            "`matrix:` axis `control_size` no longer exists: a component takes its own `size` arg",
        ),
        (
            "matrix:(mode:[light light])",
            "lists `light` more than once",
        ),
        ("matrix:(size:[12 a+b])", "`a+b` is not an arg value"),
        (
            "matrix:(locale:[en en_US.UTF-8])",
            "`matrix:` axis `locale`: `en_US.UTF-8` is not a BCP 47 language tag",
        ),
        ("matrix:(mode:[a] mode:[b])", "varies `mode` twice"),
        ("matrix:()", "varies nothing"),
        ("matrix:(mode mode:[a])", "varies `mode` twice"),
        ("matrix:(dir (dir locale):[(ltr en)])", "varies `dir` twice"),
        (
            "matrix:((dir locale):[(ltr en) (rtl)])",
            "`(rtl)` is not one value for each of them in parentheses",
        ),
        (
            "matrix:((dir locale):[(ltr en) (ltr en)])",
            "list `(ltr en)` more than once",
        ),
        ("matrix:((dir):[(ltr)])", "name fewer than two axes"),
        (
            "matrix:((dir locale))",
            "vary together only with their values",
        ),
        (
            "matrix:((dir locale):[(up en)])",
            "`matrix:` axis `dir`: `up` is not ltr or rtl",
        ),
        (
            "matrix:(a-b)",
            "`matrix:` axis `a-b` is neither one of mode, locale, dir, viewport nor an arg name",
        ),
        (
            "matrix:(weight)",
            "varies `weight`, which is neither one of mode, locale, dir, viewport nor an arg of this preview",
        ),
        ("matrix:{x}", "is neither a matrix's name"),
        (
            "matrix:(weight:[1 2])",
            "varies `weight`, which is neither one of mode, locale, dir, viewport nor an arg of this preview",
        ),
    ] {
        let previews = format!("[preview \"Grid\" {matrix}]\ncheckbox size:12\n");
        let out = transpiled(&previews);
        assert!(
            out.rust_code.contains(error),
            "{matrix}: {error}\n{}",
            out.rust_code
        );
        assert_eq!(
            rsx_line_of(&out, error),
            Some(line_in(&previews, "[preview \"Grid\"")),
            "{matrix}"
        );
    }
}

#[test]
fn an_unknown_option_is_refused_on_the_header_that_wrote_it() {
    let previews = "[previews \"Forms\" color:red]\nProse.\n\n[preview \"Default\" widht:360 layout:sideways layout:centered]\ncheckbox\n";
    let out = transpiled(previews);
    let code = &out.rust_code;
    let meta = "[previews] has no option `color`: a preview header takes layout, viewport, bg, mode, locale, dir, safe_area, tags, matrix, decorator, fixture, surface, animate, snapshot, args";
    assert!(code.contains(meta), "{code}");
    assert_eq!(
        rsx_line_of(&out, meta),
        Some(line_in(previews, "[previews"))
    );
    let header = line_in(previews, "[preview \"Default\"");
    for error in [
        "[preview \\\"Default\\\"] has no option `widht`",
        "`layout:sideways` is not a layout: write padded, centered or fullscreen",
        "[preview \\\"Default\\\"] sets `layout` twice",
    ] {
        assert!(code.contains(error), "{error}\n{code}");
        assert_eq!(rsx_line_of(&out, error), Some(header), "{error}");
    }
}

#[test]
fn an_option_value_the_transpiler_cannot_read_is_refused() {
    for (option, error) in [
        ("layout", "`layout` needs a value, like `layout:centered`"),
        ("viewport:wide", "`viewport:wide` is not a size"),
        ("bg:surface", "`bg:surface` is not a color"),
        ("dir:up", "`dir:up` is not a direction"),
        (
            "safe_area:47,0,34",
            "`safe_area:47,0,34` is not a safe area",
        ),
        (
            "safe_area:47,0,-1,0",
            "`safe_area:47,0,-1,0` is not a safe area",
        ),
        ("safe_area:notch", "`safe_area:notch` is not a safe area"),
        (
            "locale:english_UK",
            "`locale:english_UK`: `english_UK` is not a BCP 47 language tag",
        ),
        ("args:all", "`args:all` is not an option"),
        ("animate:yes", "`animate` is a flag"),
        ("animate", "`animate` plays a surface's enter transition"),
        (
            "snapshot:middle",
            "`snapshot:middle` is not a moment of a play",
        ),
        ("snapshot:both", "`snapshot:` picks the moments of a play"),
    ] {
        let code = code(&format!("[preview \"Default\" {option}]\ncheckbox\n"));
        assert!(code.contains(error), "{option}: {error}\n{code}");
    }
}

/// The entry carries the preview as written, for the source panel, and where it starts in the file.
#[test]
fn an_entry_carries_its_source_and_where_it_starts() {
    let previews = "[preview \"One\"]\ncheckbox label:\"A\"\n\n[preview \"Two\"]\ncheckbox\n\n[play]\ncanvas.click(by_text(\"A\"))?;\n";
    let out = transpiled(previews);
    let one = "[preview \\\"One\\\"]\\ncheckbox label:\\\"A\\\"";
    let line = line_in(previews, "[preview \"One\"");
    assert!(
        out.rust_code.contains(&format!(
            ".source(\"{one}\", &[::telar::preview::SourceSpan::new(0, 34, {line})])"
        )),
        "{}",
        out.rust_code
    );
    let two = "[preview \\\"Two\\\"]\\ncheckbox\\n\\n[play]\\ncanvas.click(by_text(\\\"A\\\"))?;\"";
    assert!(out.rust_code.contains(two), "{}", out.rust_code);
}

#[test]
fn an_entry_carries_where_its_source_names_a_handle_bare() {
    let previews = "[preview \"One\"]\ncheckbox label:\"A\"\n\n[preview \"Two\" signals(agree:false)]\ncheckbox selected:agree label:\"{$agree}\"\n";
    let code = code(previews);
    let two = "[preview \"Two\" signals(agree:false)]\ncheckbox selected:agree";
    let end = two.len();
    let handles = format!(".source_handles(&[{}..{end}])", end - "agree".len());
    assert_eq!(code.matches(".source_handles(").count(), 1, "{code}");
    assert!(code.contains(&handles), "{code}");
}

#[test]
fn an_entry_describes_its_component_by_the_files_props() {
    let code = code("[preview \"Default\"]\ncol\n");
    assert!(
        code.contains(".props(<CheckboxProps as ::telar::preview::HasPropsSchema>::schema)"),
        "{code}"
    );
}

fn preview_file(component: &str, source: &str) -> String {
    let document = telar_parser::parse(source).expect("the fixture parses");
    let imports = crate::style_import::ResolvedImports::unresolvable(&document.style);
    crate::codegen::preview_file(crate::codegen::TranspileInput {
        document: &document,
        source,
        component_name: component,
        theme_type: None,
        assets: None,
        prelude: &[],
        library: false,
        hot_reload: false,
        rsx_path: None,
        imports: &imports,
    })
    .expect("the fixture transpiles")
    .rust_code
}

/// The page of a built-in tag is written from the table its attributes are checked against, not beside its previews.
#[test]
fn a_preview_file_named_after_a_built_in_tag_describes_the_tag() {
    let code = preview_file("grid", "[preview \"Default\"]\ngrid cols:2\n");
    let doc = crate::builtin_tag_doc("grid").expect("the tag is built in");
    let cols = crate::attr_spec("grid", "cols").expect("a grid takes its columns");
    for said in [
        format!(".builtin(&::telar::preview::BuiltinTag::new(\"grid\", {doc:?}, &["),
        format!(
            "::telar::preview::BuiltinAttribute::new(\"cols\", {:?}, {:?})",
            cols.takes(),
            cols.doc
        ),
    ] {
        assert!(code.contains(&said), "{said}\n{code}");
    }
    assert!(!code.contains(".props("), "{code}");
    let component = preview_file("badge", "[preview \"Default\"]\nbadge\n");
    assert!(!component.contains(".builtin("), "{component}");
}

#[test]
fn a_header_names_the_props_of_a_component_generic_over_a_type() {
    let code = code("[preview \"Default\" props:(CheckboxProps<&'static str>)]\ncol\n");
    assert!(
        code.contains(
            ".props(<CheckboxProps<&'static str> as ::telar::preview::HasPropsSchema>::schema)"
        ),
        "{code}"
    );
}

#[test]
fn every_entry_line_maps_to_its_header() {
    let previews = "[preview \"Default\" layout:centered]\ncheckbox\n";
    let out = transpiled(previews);
    let header = line_in(previews, "[preview \"Default\"");
    for needle in ["PreviewEntry::new(", ".layout(", ".props(", ".source("] {
        assert_eq!(rsx_line_of(&out, needle), Some(header), "{needle}");
    }
}

#[test]
fn a_meta_section_with_no_preview_under_it_is_still_checked() {
    let previews = "[previews \"Forms\" color:red]\nProse.\n";
    let out = transpiled(previews);
    assert!(
        out.rust_code.contains("[previews] has no option `color`"),
        "{}",
        out.rust_code
    );
    assert!(
        !out.rust_code.contains("PREVIEW_ENTRIES"),
        "{}",
        out.rust_code
    );
    assert!(out.preview_names.is_empty());
}

#[test]
fn a_file_without_prose_carries_no_docs() {
    let code = code("[previews \"Forms\"]\n\n[preview \"Default\"]\ncheckbox\n");
    assert!(!code.contains(".docs("), "{code}");
}

const PLAYED: &str = "[preview \"One\"]\ncheckbox label:\"A\"\n\n[play]\ncanvas.click(by_text(\"A\"))?;\n\ncanvas.expect_text(\"A\")?;\n\n[preview \"Two\"]\ncheckbox\n";

#[test]
fn a_play_zone_becomes_a_fn_the_entry_runs() {
    let code = code(PLAYED);
    assert!(
        code.contains("pub fn checkbox_play_0(canvas: &mut ::telar::preview::Play) -> ::telar::preview::PlayResult {"),
        "{code}"
    );
    assert!(
        code.contains(
            "    canvas.click(by_text(\"A\"))?;\n\n    canvas.expect_text(\"A\")?;\n    Ok(())\n}"
        ),
        "{code}"
    );
    assert!(code.contains(".play(checkbox_play_0)"), "{code}");
    assert!(
        !code.contains("checkbox_play_1") && code.matches(".play(").count() == 1,
        "a preview with no play zone gets none:\n{code}"
    );
}

#[test]
fn a_played_preview_names_the_moments_its_snapshots_keep() {
    let code = code(
        "[preview \"One\" snapshot:both]\ncheckbox\n\n[play]\ncanvas.click(by_text(\"A\"))?;\n\n[preview \"Two\"]\ncheckbox\n\n[play]\ncanvas.click(by_text(\"A\"))?;\n",
    );
    assert!(
        code.contains(".snapshot(::telar::preview::SnapshotAt::Both)"),
        "{code}"
    );
    assert_eq!(code.matches(".snapshot(").count(), 1, "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn an_empty_play_zone_emits_nothing() {
    let code = code("[preview \"One\"]\ncheckbox\n\n[play]\n\n");
    assert!(!code.contains("_play_"), "{code}");
}

#[test]
fn every_play_line_maps_to_the_line_that_wrote_it() {
    let out = transpiled(PLAYED);
    let first = line_in(PLAYED, "canvas.click");
    assert_eq!(rsx_line_of(&out, "canvas.click(by_text"), Some(first));
    assert_eq!(rsx_line_of(&out, "canvas.expect_text"), Some(first + 2));
    assert_eq!(rsx_line_of(&out, "Ok(())"), None);
}

#[test]
fn controls_refine_the_control_of_an_arg_or_a_literal_of_the_root() {
    let code = code(
        "[preview \"Default\" signals(opacity:0.4f32) controls(opacity:range(0, 1).step(0.01) size:read_only)]\ncheckbox size:12 selected:(signal(opacity.get() > 0.5))\n",
    );
    assert!(
        code.contains(
            "ArgSpec::new(\"opacity\").binding(::telar::preview::ArgBinding::Live).default(\"0.4\").refine(|control| control.range(0.0f64, 1.0f64).step(0.01f64))"
        ),
        "{code}"
    );
    assert!(
        code.contains(".refine(|_| ::telar::preview::ControlKind::ReadOnly)"),
        "{code}"
    );
}

#[test]
fn controls_naming_no_arg_or_written_outside_the_vocabulary_are_refused_on_their_header() {
    for (controls, error) in [
        (
            "controls(weight:range(0, 1))",
            "`controls(…)` refines `weight`, which is no arg of this preview",
        ),
        (
            "controls(size:range(2, 1))",
            "a range's min is above its max",
        ),
        ("controls(size:step(0))", "a step is above zero"),
        ("controls(size:wide)", "unknown control `wide`"),
        (
            "controls(size:range(0, 1).read_only())",
            "`read_only` replaces the control",
        ),
    ] {
        let previews = format!("[preview \"Grid\" {controls}]\ncheckbox size:12\n");
        let out = transpiled(&previews);
        assert!(
            out.rust_code.contains(error),
            "{controls}: {error}\n{}",
            out.rust_code
        );
        assert_eq!(
            rsx_line_of(&out, error),
            Some(line_in(&previews, "[preview \"Grid\"")),
            "{controls}"
        );
    }
}

#[test]
fn a_matrix_in_brackets_lists_several_grids() {
    let code = code("[preview \"Default\" matrix:[(mode size) themes]]\ncheckbox size:regular\n");
    assert!(
        code.contains(
            "::telar::preview::Matrix::Grids(&[::telar::preview::Grid::Axes(&[::telar::preview::Axis::RegisteredModes, ::telar::preview::Axis::ArgValues(\"size\")]), ::telar::preview::Grid::Named(\"themes\")])"
        ),
        "{code}"
    );
}

#[test]
fn a_matrix_of_no_grid_or_one_varying_no_arg_of_the_preview_is_refused() {
    for (matrix, error) in [
        ("matrix:[]", "`matrix:[]` lists no grid"),
        (
            "matrix:[(mode) (weight)]",
            "varies `weight`, which is neither one of mode, locale, dir, viewport nor an arg of this preview",
        ),
    ] {
        let out = transpiled(&format!("[preview \"Grid\" {matrix}]\ncheckbox size:12\n"));
        assert!(
            out.rust_code.contains(error),
            "{matrix}: {error}\n{}",
            out.rust_code
        );
    }
}

#[test]
fn controls_ask_for_a_slider_by_its_word_at_the_end_of_the_chain() {
    let code = code(
        "[preview \"Default\" signals(opacity:0.4f32) controls(opacity:range(0, 1).step(0.01).slider)]\ncheckbox selected:(signal(opacity.get() > 0.5))\n",
    );
    assert!(
        code.contains(".refine(|control| control.range(0.0f64, 1.0f64).step(0.01f64).slider())"),
        "{code}"
    );
}

#[test]
fn a_header_names_the_props_of_a_component_generic_over_several_types() {
    let code = code("[preview \"Default\" props:(ZoneProps<usize, &'static str>)]\ncol\n");
    assert!(
        code.contains(
            ".props(<ZoneProps<usize, &'static str> as ::telar::preview::HasPropsSchema>::schema)"
        ),
        "{code}"
    );
}

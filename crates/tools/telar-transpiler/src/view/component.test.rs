use crate::{RsxSpan, SourceMap, transpile_source};

fn transpiled(rsx: &str) -> crate::TranspiledSource {
    transpile_source(rsx, "home", None, None).unwrap()
}

#[test]
fn a_bare_word_on_a_component_call_is_the_value_of_that_name_in_kw() {
    let out = transpiled("[view]\nbutton label:\"Go\" size:small variant:(ghost) tone:danger\n");
    assert!(
        out.rust_code.contains(
            ".size(::telar::kw::small).variant(::telar::kw::ghost).tone(::telar::kw::danger)"
        ),
        "{}",
        out.rust_code
    );
}

#[test]
fn a_binding_of_the_file_named_like_a_word_wins() {
    let rsx = "[logic]\nlet small = ControlSize::Large;\nfn ghost() -> Variant { Variant::Soft }\nuse crate::tones::danger;\n\n[view]\ncol\n    let large = ControlSize::Small;\n    button size:small variant:ghost tone:danger\n    button size:large\n    for regular in sizes()\n        button size:regular\n";
    let out = transpiled(rsx);
    for word in ["small", "ghost", "danger", "large", "regular"] {
        assert!(
            !out.rust_code.contains(&format!("::telar::kw::{word}")),
            "`{word}`:\n{}",
            out.rust_code
        );
    }
}

#[test]
fn a_word_on_a_built_in_tag_or_in_a_path_is_not_one() {
    let out = transpiled(
        "[view]\nrow align:center\n    button size:(ControlSize::Small) variant:Variant::Ghost\n",
    );
    assert!(
        !out.rust_code.contains("::telar::kw::"),
        "{}",
        out.rust_code
    );
}

#[test]
fn a_word_no_axis_has_is_rustc_s_error_on_the_word_the_author_wrote() {
    let rsx = "[view]\ncol\n    button label:\"Go\" size:smal\n";
    let out = transpiled(rsx);
    let map = SourceMap::new(out.source_map.clone(), out.expr_spans.clone());
    let word = out.rust_code.find("::telar::kw::smal").unwrap() + "::telar::kw::".len();
    let in_rsx = rsx.find("smal").unwrap() as u32;
    assert_eq!(
        map.locate(&out.rust_code, word as u32, word as u32 + 4, rsx),
        Some(RsxSpan::Exact {
            start: in_rsx,
            end: in_rsx + 4
        })
    );
    let call = out.rust_code.find("::telar::kw::smal").unwrap() as u32;
    assert_eq!(
        map.locate(&out.rust_code, call, call + 17, rsx),
        Some(RsxSpan::Line(2)),
        "a word the prop does not take is rustc's error on the whole value, which lands on the call's line"
    );
}

#[test]
fn a_word_on_a_preview_root_is_an_arg_whose_text_is_the_word() {
    let rsx = "[view]\ntext \"x\"\n\n[preview \"Small\" matrix:(variant:[solid ghost])]\nbutton label:\"Go\" size:small variant:solid\n";
    let out = transpiled(rsx);
    assert!(
        out.rust_code
            .contains("::telar::__preview_arg!(__preview, \"size\", ::telar::kw::"),
        "{}",
        out.rust_code
    );
    assert!(
        out.rust_code
            .contains("::telar::preview::ArgSpec::new(\"size\").default(\"small\")"),
        "{}",
        out.rust_code
    );
    assert!(
        out.rust_code
            .contains("::telar::preview::Axis::Arg(\"variant\", &[\"solid\", \"ghost\"])"),
        "{}",
        out.rust_code
    );
    assert!(
        !out.rust_code.contains("compile_error!"),
        "{}",
        out.rust_code
    );
}

const CALLBACKS: &str = "[logic]\npub struct Props {\n    #[props(some, default)]\n    pub on_toggle: Option<Handler<fn(bool)>>,\n    #[props(default = Handler::from(|| {}))]\n    pub on_press: Handler,\n}\n\nlet count = signal(0u32);\nlet toggled = move |on: bool| count.set(u32::from(on));\nlet save = Handler::from(|| {});\n\n[view]\ncol\n    checkbox label:\"A\" on_toggle:(|on| count.set(u32::from(on)))\n    checkbox label:\"B\" on_toggle:toggled\n    checkbox label:\"C\" on_toggle:props.on_toggle\n    button label:\"D\" on_press:save\n    button label:\"E\" on_press:props.on_press\n    button label:\"F\" on_press:(save.clone())\n";

/// The setter of a callback prop takes a closure and nothing else, so its arguments are inferred from the `Handler` the prop holds.
#[test]
fn a_closure_reaches_a_callback_prop_through_its_own_setter() {
    let out = transpiled(CALLBACKS);
    assert!(
        out.rust_code
            .contains(".on_toggle(move |on| count.set(u32::from(on)))"),
        "{}",
        out.rust_code
    );
}

/// A name may hold a closure, a `Handler` or an `Option` of one, which the markup cannot tell apart, so each goes through `__forward_`: a `[logic]` binding, an optional callback prop and a plain one handed on.
#[test]
fn a_named_callback_reaches_the_prop_through_its_forward_setter() {
    let out = transpiled(CALLBACKS);
    for call in [
        ".label(\"B\").__forward_on_toggle(toggled)",
        ".label(\"C\").__forward_on_toggle(props.on_toggle)",
        ".label(\"D\").__forward_on_press(::core::clone::Clone::clone(&save))",
        ".label(\"E\").__forward_on_press(props.on_press)",
    ] {
        assert!(out.rust_code.contains(call), "{call}:\n{}", out.rust_code);
    }
}

#[test]
fn a_worked_out_callback_reaches_the_prop_through_its_follow_setter() {
    let out = transpiled(CALLBACKS);
    assert!(
        out.rust_code
            .contains(".__follow_on_press({ let save = save.clone(); move || save.clone() })"),
        "{}",
        out.rust_code
    );
}

const OPTIONAL: &str = "[logic]\npub struct Props {\n    #[props(some, into, default)]\n    pub hint: Option<Reactive<String>>,\n}\n\nlet shown: Option<Reactive<String>> = None;\n\n[view]\ncol\n    tooltip text:shown\n        text \"A\"\n    tooltip text:props.hint\n        text \"B\"\n";

/// A name handed to an optional prop may hold the value or an `Option` of it, which the markup cannot tell apart either, so it goes through `__forward_` too, where the prop takes both.
#[test]
fn a_named_option_reaches_an_optional_prop_through_its_forward_setter() {
    let out = transpiled(OPTIONAL);
    for call in [".__forward_text(shown", ".__forward_text(props.hint"] {
        assert!(out.rust_code.contains(call), "{call}:\n{}", out.rust_code);
    }
}

/// A placeholder builds its children as members of the group `member_of:` names, which an overlay inside them leaves behind, and takes it or an ordinary context, never both.
#[test]
fn member_of_builds_the_children_as_members_of_a_group() {
    let props = "pub struct Props {\n    #[props(default)]\n    pub children: Children,\n}\n\nlet group = Group;\n";
    let out = transpiled(&format!(
        "[logic]\n{props}\n[view]\ncol\n    children props.children member_of:group\n"
    ));
    assert!(
        out.rust_code
            .contains("props.children.build_with_membership(group)?"),
        "{}",
        out.rust_code
    );
    let both = transpiled(&format!(
        "[logic]\n{props}\n[view]\ncol\n    children props.children in:group member_of:group\n"
    ));
    assert!(both.rust_code.contains("not both"), "{}", both.rust_code);
}

/// A call's children are a description its prop's type turns into a value, so a `.rsx` writes them knowing nothing of that type: each call is handed to the sink with its props, never called in place.
#[test]
fn the_calls_a_prop_holds_are_handed_to_its_sink() {
    let code =
        transpiled("[view]\ncard\n    button label:\"A\"\n    button label:\"B\"\n").rust_code;
    assert!(code.contains("let __recipe_children = markup("), "{code}");
    for label in ["A", "B"] {
        assert!(
            code.contains(&format!(
                "MarkupCall::call(__m, ButtonProps::props().label(\"{label}\").build(), button)?;"
            )),
            "{code}"
        );
    }
    assert!(
        !code.contains("Children::new") && !code.contains("__children"),
        "{code}"
    );
}

/// A built-in tag is built where it stands, as anywhere else, and handed to the sink already built; what it holds is its own, so a call inside it is called in place.
#[test]
fn a_built_in_tag_among_the_calls_is_handed_over_built() {
    let code = transpiled(
        "[view]\ncard\n    button label:\"A\"\n    text \"note\"\n    row\n        button label:\"C\"\n",
    )
    .rust_code;
    assert!(
        code.contains("MarkupCall::call(__m, ButtonProps::props().label(\"A\").build(), button)?;"),
        "{code}"
    );
    assert!(code.contains("MarkupNode::node(__m, __text_0);"), "{code}");
    assert!(code.contains("MarkupNode::node(__m, __row_0);"), "{code}");
    assert!(
        code.contains("= button(ButtonProps::props().label(\"C\").build())?;"),
        "the row's own call is called where it stands:\n{code}"
    );
    assert_eq!(code.matches("MarkupCall::call(").count(), 1, "{code}");
}

/// The keys a call writes for itself apply to what the component makes, so they travel with the call into the closure that builds it.
#[test]
fn a_calls_own_keys_go_with_it_into_its_build() {
    let code = transpiled("[view]\ncard\n    button label:\"A\" a11y_label:\"Start\"\n").rust_code;
    let call = code
        .find("MarkupCall::call(__m, ButtonProps::props().label(\"A\").build(), move |__props| { let __node_1 = button(__props)?;")
        .unwrap_or_else(|| panic!("the build opens with the component's call:\n{code}"));
    let labelled = code
        .find(".a11y_label(")
        .unwrap_or_else(|| panic!("{code}"));
    assert!(call < labelled, "{code}");
    assert!(code[labelled..].contains("Ok(__node_1)"), "{code}");
}

/// A branch, a loop and a match among a prop's children are each one call to the sink, which decides what a region rebuilds into, with the children each writes handed to the sink it is given.
#[test]
fn control_flow_among_the_calls_is_handed_to_the_sink() {
    let code = transpiled(
        "[logic]\nlet open = signal(true);\nlet rows = signal(vec![Row { id: 1 }]);\nlet mode = signal(Mode::A);\n\n[view]\ncard\n    if $open\n        button label:\"open\"\n    for row in $rows key row.id\n        button label:\"keyed\"\n    for row in $rows\n        button label:\"positional\"\n    match $mode\n        Mode::A\n            button label:\"a\"\n        _\n            text \"other\"\n",
    )
    .rust_code;
    for call in [
        "MarkupFlow::follow(",
        "MarkupEach::each(",
        "|row| row.id,",
        "move |__m, row| {",
        "MarkupPositional::each_positional(",
        "MarkupFlow::choose(",
        "move |__m, __value| {",
    ] {
        assert!(code.contains(call), "`{call}`:\n{code}");
    }
    assert!(
        !code.contains("ReactiveList::") && !code.contains("reads_state"),
        "the sink decides what a region is:\n{code}"
    );
}

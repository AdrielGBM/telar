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

/// The keys a call writes for itself apply to the item the component makes, so the call hands them to the sink apart from the component, for a sink whose holder lays out what it holds to refuse.
#[test]
fn a_calls_own_keys_go_with_it_to_the_sink() {
    let code = transpiled("[view]\ncard\n    button label:\"A\" a11y_label:\"Start\"\n").rust_code;
    let call = code
        .find("MarkupCallKeys::call_with_keys(__m, ButtonProps::props().label(\"A\").build(), button, move |__node_1: Box<dyn LayoutItem>| {")
        .unwrap_or_else(|| panic!("the keys follow the component's call:\n{code}"));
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
        "MarkupFlow::branch(",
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

/// A call written with `shown:` keeps it among its own keys, so content whose holder lays out what it holds refuses the call where it is written.
#[test]
fn a_call_shown_or_not_hands_shown_to_the_sink_with_its_keys() {
    let code = transpiled(
        "[logic]\nlet open = signal(true);\n\n[view]\ncard\n    button label:\"A\" shown:$open\n",
    )
    .rust_code;
    let call = code
        .find("MarkupCallKeys::call_with_keys(__m, ::telar::in_flow(ButtonProps::props()")
        .unwrap_or_else(|| panic!("{code}"));
    assert!(code[call..].contains("__s.shown(__v)"), "{code}");
}

/// A loop over a value that is no reading, with a `key`, is a keyed loop handed to the sink like one over a reading, worked out again from the value whenever it is listed.
#[test]
fn a_keyed_loop_over_a_value_is_handed_to_the_sink_as_a_keyed_loop() {
    let code = transpiled(
        "[logic]\nconst THEMES: [&str; 2] = [\"Light\", \"Dark\"];\n\n[view]\ncard\n    for at in 0..THEMES.len() key *at gap:4\n        button label:(THEMES[at])\n",
    )
    .rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    for call in [
        "MarkupEach::each(",
        "::std::iter::IntoIterator::into_iter(::std::clone::Clone::clone(&(0..THEMES.len()))).collect::<::std::vec::Vec<_>>()",
        "|at| *at,",
        "move |__m, at| {",
        "(4) as f32,",
    ] {
        assert!(code.contains(call), "`{call}`:\n{code}");
    }
    assert!(!code.contains("MarkupFlow::"), "{code}");
}

/// Outside markup content a keyed loop over a value is the reconciled list a loop over a reading is.
#[test]
fn a_keyed_loop_over_a_value_outside_markup_is_a_reconciled_list() {
    let code =
        transpiled("[view]\ncol\n    for at in 0..3 key *at\n        text \"{at}\"\n").rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("fragment(") || code.contains("ReactiveList::new("),
        "{code}"
    );
}

/// A `virtual` loop inside markup content is handed to the sink as its window and its row, never as a list already built, so the content's type windows its rows itself; refused for want of a `scroll`, it is handed over all the same, so a sink that takes no `virtual` loop says so.
#[test]
fn a_virtual_loop_is_handed_to_the_sink_as_its_window_and_its_row() {
    let fixed = transpiled(
        "[logic]\nlet rows = signal(vec![1u32]);\n\n[view]\nscroll\n    card\n        for row in $rows key *row virtual row_height:20\n            text \"{row}\"\n",
    )
    .rust_code;
    assert!(fixed.contains("MarkupVirtual::windowed("), "{fixed}");
    assert!(
        fixed
            .contains("RowWindow::Fixed { viewport: __viewport.clone(), row_height: (20) as f32 }"),
        "{fixed}"
    );
    assert!(!fixed.contains("VirtualList::"), "{fixed}");

    let measured = transpiled(
        "[logic]\nlet rows = signal(vec![1u32]);\n\n[view]\nscroll\n    card\n        for row in $rows virtual estimated_height:20\n            text \"{$row}\"\n",
    )
    .rust_code;
    assert!(
        measured.contains("MarkupVirtualPositional::windowed_positional("),
        "{measured}"
    );
    assert!(
        measured.contains("RowWindow::Measured { rows: __"),
        "{measured}"
    );

    let unscrolled = transpiled(
        "[logic]\nlet rows = signal(vec![1u32]);\n\n[view]\ncard\n    for row in $rows key *row virtual row_height:20\n        text \"{row}\"\n",
    )
    .rust_code;
    assert!(
        unscrolled
            .contains("::core::compile_error!(\"a `virtual` loop needs an enclosing `scroll`"),
        "{unscrolled}"
    );
    assert!(
        unscrolled.contains("MarkupVirtual::windowed("),
        "{unscrolled}"
    );
}

/// A `virtual` loop that is all its content holds is handed over as it is, and one beside anything else first says so, so a holder that windows one loop as all it holds refuses the second where it is written.
#[test]
fn a_virtual_loop_beside_something_else_says_so_to_the_sink() {
    let alone = transpiled(
        "[logic]\nlet rows = signal(vec![1u32]);\n\n[view]\nscroll\n    card\n        // the rows\n        for row in $rows key *row virtual row_height:20\n            text \"{row}\"\n",
    )
    .rust_code;
    assert!(alone.contains("MarkupVirtual::windowed("), "{alone}");
    assert!(!alone.contains("MarkupVirtualBeside::beside("), "{alone}");

    let beside = transpiled(
        "[logic]\nlet rows = signal(vec![1u32]);\n\n[view]\nscroll\n    card\n        button label:\"Title\"\n        for row in $rows key *row virtual row_height:20\n            text \"{row}\"\n",
    )
    .rust_code;
    assert!(
        beside.contains("MarkupVirtualBeside::beside(__m);\n"),
        "{beside}"
    );
}

/// An `if` and a `match` are branches to the sink, and a `for` without a `key` a loop it repeats, so a sink can hold what stands in a branch to rules of its own.
#[test]
fn a_branch_and_a_loop_without_a_key_are_told_apart_to_the_sink() {
    let code = transpiled(
        "[logic]\nlet open = true;\nlet mode = 1;\n\n[view]\ncard\n    if open\n        button label:\"a\"\n    match mode\n        1\n            button label:\"b\"\n        _\n            button label:\"c\"\n    for at in 0..2\n        button label:\"d\"\n",
    )
    .rust_code;
    assert_eq!(code.matches("MarkupFlow::branch(").count(), 2, "{code}");
    assert_eq!(code.matches("MarkupFlow::repeat(").count(), 1, "{code}");
}

/// What only a reconciled loop has is refused on a loop over a value without a `key`: a `gap:`, and `virtual`, which tells rows apart as they come and go.
#[test]
fn a_loop_over_a_value_refuses_what_it_does_not_have() {
    let unkeyed = transpiled(
        "[view]\nscroll\n    card\n        for at in 0..3 gap:4 virtual row_height:20\n            text \"{at}\"\n",
    )
    .rust_code;
    for clause in ["gap", "virtual"] {
        assert!(
            unkeyed.contains(&format!(
                "compile_error!(\"`for … {clause}` has no effect here"
            )),
            "{unkeyed}"
        );
    }
}

/// A loop over a value with a `key` is windowed as a reading is, reading the value's items on each run.
#[test]
fn a_keyed_loop_over_a_value_may_be_virtual() {
    let windowed = transpiled(
        "[logic]\nlet rows = vec![1u32];\n\n[view]\nscroll\n    card\n        for at in rows key *at virtual row_height:20\n            text \"{at}\"\n",
    )
    .rust_code;
    assert!(!windowed.contains("compile_error!"), "{windowed}");
    assert!(windowed.contains("MarkupVirtual::windowed("), "{windowed}");
    assert!(
        windowed
            .contains("::std::iter::IntoIterator::into_iter(::std::clone::Clone::clone(&(rows)))"),
        "{windowed}"
    );
}

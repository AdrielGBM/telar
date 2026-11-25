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

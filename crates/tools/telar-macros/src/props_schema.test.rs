use syn::DeriveInput;

fn expand_str(source: &str) -> syn::Result<String> {
    Ok(crate::props::expand(syn::parse_str::<DeriveInput>(source)?, None)?.to_string())
}

fn schema_of(source: &str) -> String {
    let out = expand_str(source).expect("the struct derives");
    let start = out
        .find(":: telar :: __previews !")
        .unwrap_or_else(|| panic!("no gated schema in: {out}"));
    out[start..].to_owned()
}

fn control_error(control: &str) -> String {
    expand_str(&format!(
        "struct P {{ #[props(control = {control})] value: f32 }}"
    ))
    .expect_err("the control is refused")
    .to_string()
}

#[test]
fn the_schema_impl_is_gated_behind_the_previews_feature() {
    let schema = schema_of("struct LabelProps { text: String }");
    assert!(
        schema.contains(":: telar :: preview :: HasPropsSchema for LabelProps"),
        "{schema}"
    );
}

#[test]
fn struct_and_field_docs_are_unindented_and_joined() {
    let schema = schema_of(
        "/// A label.\n///\n/// Shown once.\nstruct LabelProps {\n    /// The text.\n    ///   Indented.\n    text: String,\n}",
    );
    assert!(
        schema.contains(r#"PropsSchema :: new ("LabelProps" , "A label.\n\nShown once.")"#),
        "{schema}"
    );
    assert!(
        schema.contains(r#". doc ("The text.\n  Indented.")"#),
        "{schema}"
    );
}

#[test]
fn a_props_doc_attribute_wins_over_the_doc_comment() {
    let schema = schema_of(
        "struct LabelProps { /// For rustdoc.\n #[props(doc = \"For the workshop.\")] text: String }",
    );
    assert!(
        schema.contains(r#". doc ("For the workshop.")"#),
        "{schema}"
    );
    assert!(!schema.contains("For rustdoc."), "{schema}");
}

#[test]
fn a_computed_doc_is_spliced_in_by_concat() {
    let schema = schema_of(
        "/// Intro.\n#[doc = include_str!(\"x.md\")]\nstruct LabelProps { text: String }",
    );
    assert!(
        schema.contains(r#":: core :: concat ! ("Intro." , include_str ! ("x.md"))"#),
        "{schema}"
    );
}

#[test]
fn types_and_defaults_are_written_as_source() {
    let schema = schema_of(
        "struct ButtonProps {\n label: Option<Reactive<String>>,\n #[props(into, default = Reactive::of(|| Color::TRANSPARENT))] fill: Reactive<Color>,\n #[props(default, some)] hint: Option<&'static str>,\n}",
    );
    assert!(
        schema.contains(r#"PropField :: new ("label" , "Option<Reactive<String>>""#),
        "{schema}"
    );
    assert!(
        schema.contains(r#"PropDefault :: Expr ("Reactive::of(|| Color::TRANSPARENT)")"#),
        "{schema}"
    );
    assert!(schema.contains(r#""Option<&'static str>""#), "{schema}");
    assert!(schema.contains("PropDefault :: TypeDefault"), "{schema}");
    assert!(schema.contains(". takes_into ()"), "{schema}");
    assert!(schema.contains(". takes_some ()"), "{schema}");
}

#[test]
fn a_required_prop_names_no_default() {
    let schema = schema_of("struct LabelProps { text: String }");
    assert!(!schema.contains("PropDefault"), "{schema}");
}

#[test]
fn a_field_without_an_override_is_probed() {
    let schema = schema_of("struct LabelProps { text: String }");
    assert!(
        schema.contains(":: telar :: __preview_control ! (String)"),
        "{schema}"
    );
    assert!(!schema.contains("refine"), "{schema}");
}

#[test]
fn a_control_override_refines_the_probed_control() {
    let schema = schema_of(
        "struct P { #[props(control = range(0, 100).step(0.5))] value: f32, #[props(control = multiline)] body: String }",
    );
    assert!(
        schema.contains("refine (:: telar :: __preview_control ! (f32)"),
        "{schema}"
    );
    assert!(
        schema.contains("control . range (0f64 , 100f64) . step (0.5f64)"),
        "{schema}"
    );
    assert!(schema.contains("control . multiline ()"), "{schema}");
}

#[test]
fn negative_bounds_are_read() {
    let schema = schema_of("struct P { #[props(control = range(-1, 1.5))] value: f32 }");
    assert!(schema.contains(". range (- 1f64 , 1.5f64)"), "{schema}");
}

#[test]
fn read_only_replaces_the_control() {
    let schema = schema_of("struct P { #[props(control = read_only)] value: f32 }");
    assert!(
        schema.contains(":: telar :: preview :: ControlKind :: ReadOnly"),
        "{schema}"
    );
    assert!(!schema.contains("__preview_control"), "{schema}");
}

#[test]
fn props_attributes_spread_over_several_attributes_all_count() {
    let schema = schema_of(
        "struct P { #[props(into)] #[props(default = 1.0)] #[props(control = range(0, 2))] value: f32 }",
    );
    assert!(schema.contains(". takes_into ()"), "{schema}");
    assert!(
        schema.contains(r#"PropDefault :: Expr ("1.0")"#),
        "{schema}"
    );
    assert!(schema.contains(". range (0f64 , 2f64)"), "{schema}");
}

#[test]
fn an_unknown_control_is_refused_with_the_known_ones() {
    let error = control_error("dial");
    assert!(error.contains("unknown control `dial`"), "{error}");
    assert!(error.contains("`range(min, max)`"), "{error}");
}

#[test]
fn a_malformed_control_is_refused() {
    assert!(control_error("range(1)").contains("`range` takes 2 numbers"));
    assert!(control_error("range(5, 1)").contains("min is above its max"));
    assert!(control_error("step(0)").contains("above zero"));
    assert!(control_error("range(0, MAX)").contains("number literal"));
    assert!(control_error("multiline(3)").contains("takes nothing"));
    assert!(control_error("range(0, 1).read_only()").contains("stands alone"));
    assert!(control_error("\"slider\"").contains("the controls are"));
}

#[test]
fn an_unknown_prop_attribute_lists_the_known_ones() {
    let error = expand_str("struct P { #[props(hidden)] value: f32 }")
        .expect_err("not a prop attribute")
        .to_string();
    assert!(
        error.contains("`retypes`, `doc`, `control`, `excludes` and `fills`"),
        "{error}"
    );
}

#[test]
fn a_props_struct_takes_type_parameters_and_only_defaults_its_builder_can_start_at_and_move_from() {
    for (source, says) in [
        ("struct P<'a> { value: &'a str }", "type parameters only"),
        (
            "struct P<const N: usize> { value: [u8; N] }",
            "type parameters only",
        ),
        (
            "struct P<T = u8> { #[props(retypes)] value: T }",
            "it takes a default too",
        ),
        (
            "struct P<T = u8> { #[props(default)] value: T }",
            "mark the prop whose value says what `T` is `#[props(retypes)]`",
        ),
        (
            "struct P<T: Clone = u8> { #[props(default, retypes)] value: T, more: Vec<T> }",
            "`more` names `T`, which has a default: it takes a default too",
        ),
        (
            "struct P<T: Clone = u8> { #[props(some, into, default, retypes)] value: Option<T> }",
            "drop `some`, `into`, `Reactive` and `Template`",
        ),
        (
            "struct P<T: Clone> { #[props(default, retypes)] value: T }",
            "names exactly one type parameter with a default",
        ),
        (
            "struct P<T: Clone = u8> { #[props(default, retypes)] value: T, #[props(default, excludes(value))] other: bool }",
            "takes part in no exclusion",
        ),
        (
            "struct P<T = u8> where T: Clone { #[props(default, retypes)] value: T }",
            "its bounds go where it is declared",
        ),
    ] {
        let error = expand_str(source).expect_err("refused").to_string();
        assert!(error.contains(says), "{source}: {error}");
    }
    let started = expand_str("struct P<T: Clone = u8> { #[props(default, retypes)] value: T }")
        .expect("a default typing one prop derives");
    assert!(
        started.contains("pub fn props () -> PStart < u8 >"),
        "the builder starts at the default: {started}"
    );
}

#[test]
fn a_prop_whose_type_names_a_parameter_names_no_control() {
    let schema = schema_of("struct P<K: Clone> { key: Option<K>, #[props(default)] count: u32 }");
    assert!(
        schema.contains("HasPropsSchema for P < K >"),
        "one schema for every instance: {schema}"
    );
    assert!(
        schema.contains("PropField :: generic (\"key\" , \"Option<K>\")"),
        "the arg feeding it takes the control its value has: {schema}"
    );
    assert!(
        schema.contains(":: telar :: __preview_control ! (u32)"),
        "a prop of a concrete type keeps its probed control: {schema}"
    );
}
#[test]
fn a_prop_named_after_a_key_the_call_keeps_is_refused() {
    for (source, key, does) in [
        (
            "struct P { lang: String }",
            "lang",
            "says the language of the item the component returns",
        ),
        (
            "struct P { #[props(default)] r#role: String }",
            "role",
            "says what the item the component returns is",
        ),
        (
            "struct P { a11y_label: String }",
            "a11y_label",
            "names the item the component returns",
        ),
        (
            "struct P { slot: String }",
            "slot",
            "hands a child of the call",
        ),
        (
            "struct P { hover_style: String }",
            "hover_style",
            "is refused",
        ),
    ] {
        let error = expand_str(source).expect_err("a kept key").to_string();
        assert!(
            error.starts_with(&format!(
                "a component takes no prop named `{key}`: `{key}:` on a call {does}"
            )),
            "{source}: {error}"
        );
    }
}

#[test]
fn a_part_style_prop_is_the_components_own() {
    expand_str("struct P { #[props(default)] header_style: String }").expect("a part's style");
}

fn actions_of(source: &str) -> (String, String) {
    let out = expand_str(source).expect("the struct derives");
    let gated = out
        .rfind(":: telar :: __previews !")
        .unwrap_or_else(|| panic!("no gated actions in: {out}"));
    let gated = &out[gated..];
    let split = gated
        .find(":: telar :: preview :: PreviewActions for")
        .unwrap_or_else(|| panic!("no PreviewActions impl in: {gated}"));
    (gated[..split].to_owned(), gated[split..].to_owned())
}

fn logs(expansion: &str, prop: &str) -> bool {
    expansion.contains(&format!("__preview_action ! (* log , \"{prop}\""))
}

#[test]
fn the_builder_logs_its_optional_props_and_the_props_log_every_one() {
    let (builder, props) = actions_of(
        "struct PadProps { label: String, #[props(some, default)] on_press: Option<Handler>, #[props(default)] r#type: u8 }",
    );
    assert!(
        builder.contains("impl < S0 > PadPropsBuilder < S0 >"),
        "callable whatever the required props hold: {builder}"
    );
    assert!(
        builder.contains(
            "pub fn __preview_actions (mut self , log : & :: telar :: preview :: ActionLog) -> Self"
        ),
        "{builder}"
    );
    assert!(
        logs(&builder, "on_press") && logs(&builder, "type"),
        "{builder}"
    );
    assert!(!logs(&builder, "label"), "{builder}");
    assert!(
        ["label", "on_press", "type"]
            .iter()
            .all(|prop| logs(&props, prop)),
        "{props}"
    );
}

#[test]
fn a_builder_with_no_optional_prop_leaves_the_log_unused() {
    let (builder, _) = actions_of("struct PadProps { label: String }");
    assert!(
        builder.contains("pub fn __preview_actions (self , _log : & :: telar :: preview :: ActionLog) -> Self { self }"),
        "{builder}"
    );
}

#[test]
fn a_callback_prop_is_refused_what_its_setters_cannot_serve() {
    for (source, says) in [
        (
            "struct P { #[props(some, into, default)] on_toggle: Option<Handler<fn(bool)>> }",
            "drop `into`",
        ),
        (
            "struct P { on_close: Handler }",
            "`on_close` is a callback, which needs a default",
        ),
        (
            "struct P { #[props(some)] on_close: Option<Handler> }",
            "`on_close` is a callback, which needs a default",
        ),
        (
            "struct P { #[props(default)] on_toggle: Option<Handler<fn(bool)>> }",
            "`on_toggle` holds an optional callback, which is `#[props(some, default)]`",
        ),
        (
            "struct P { #[props(some, default)] on_pick: Option<Handler<Picked>> }",
            "as `Handler<fn(…)>`",
        ),
    ] {
        let error = expand_str(source)
            .expect_err("a callback its setters cannot serve")
            .to_string();
        assert!(error.contains(says), "{source}: {error}");
    }
}

#[test]
fn a_callback_prop_with_a_default_derives() {
    for source in [
        "struct P { #[props(some, default)] on_toggle: Option<telar::Handler<fn(bool)>> }",
        "struct P { #[props(default = Handler::from(telar::window::close))] on_close: Handler }",
        "struct P { #[props(some, default)] page_label: Option<Handler<fn(usize) -> String>> }",
    ] {
        expand_str(source).unwrap_or_else(|error| panic!("{source}: {error}"));
    }
}

#[test]
fn an_exclusion_that_cannot_hold_is_an_error_naming_the_prop() {
    for (source, says) in [
        (
            "struct P { #[props(default, excludes(missing))] a: bool }",
            "`missing`, which is not a prop",
        ),
        (
            "struct P { #[props(default, excludes(a))] a: bool }",
            "cannot exclude itself",
        ),
        (
            "struct P { #[props(excludes(b))] a: bool, #[props(default)] b: bool }",
            "`a` is required",
        ),
        (
            "struct P { #[props(default, excludes(b))] a: bool, b: bool }",
            "`b` is required",
        ),
        (
            "struct P { #[props(default, excludes(b, b))] a: bool, #[props(default)] b: bool }",
            "twice",
        ),
        (
            "struct P { #[props(default, excludes(b))] a: bool, #[props(default, excludes(a))] b: bool }",
            "`a` already excludes `b`; state it once",
        ),
    ] {
        let error = expand_str(source).expect_err(source).to_string();
        assert!(error.contains(says), "{source}: {error}");
    }
}

#[test]
fn a_prop_that_cannot_fill_another_is_an_error_naming_it() {
    for (source, says) in [
        (
            "struct P { #[props(some, default, fills(missing))] a: Option<u8> }",
            "`missing`, which is not a prop",
        ),
        (
            "struct P { #[props(some, default, fills(b))] a: Option<u8>, #[props(default)] b: u8 }",
            "`b` has a default",
        ),
        (
            "struct P { #[props(default, fills(b))] a: u8, b: u8 }",
            "declared `#[props(some, default)]`",
        ),
        (
            "struct P { #[props(some, default, fills(c))] a: Option<u8>, #[props(some, default, fills(c))] b: Option<u8>, c: u8 }",
            "another prop fills `c` already",
        ),
    ] {
        let error = expand_str(source).expect_err(source).to_string();
        assert!(error.contains(says), "{source}: {error}");
    }
}

#[test]
fn slider_asks_for_a_ranged_number_to_be_drawn_as_a_slider() {
    let schema = schema_of("struct P { #[props(control = range(0, 1).slider)] value: f32 }");
    assert!(
        schema.contains("control . range (0f64 , 1f64) . slider ()"),
        "{schema}"
    );
}

#[test]
fn a_template_is_held_as_itself() {
    for (source, says) in [
        (
            "struct P { #[props(some, default)] row: Option<Template<u8>> }",
            "`row` holds an optional template",
        ),
        (
            "struct P { #[props(some, default)] row: Option<telar::Template<u8>> }",
            "`row` holds an optional template",
        ),
        (
            "struct P { #[props(into, default)] row: Template<u8> }",
            "`row` is a template",
        ),
    ] {
        let error = expand_str(source).expect_err("refused").to_string();
        assert!(error.starts_with(says), "{source}: {error}");
    }
    let out = expand_str("struct P { #[props(default)] row: Template<u8> }").expect("a template");
    assert!(out.contains("fn __template_row"), "{out}");
}

/// A former prop that is still one, that is named twice, that a call never handed to a prop, or whose replacement is no prop would tell a caller something false.
#[test]
fn a_former_prop_that_says_something_false_is_refused() {
    let refused = |former: &str| {
        expand_str(&format!(
            "#[props(former({former}))] struct SwitchProps {{ #[props(default)] selected: bool }}"
        ))
        .expect_err(former)
        .to_string()
    };
    assert!(refused("selected = \"write it\"").contains("`selected` is a prop of this struct"));
    assert!(refused("on = selected, on = selected").contains("`on` is named twice"));
    assert!(refused("width = selected").contains("a component call keeps `width:`"));
    assert!(refused("on = chosen").contains("`chosen` is not a prop of this struct"));
}

use super::*;

fn expand_str(source: &str) -> syn::Result<String> {
    Ok(expand(syn::parse_str::<DeriveInput>(source)?)?.to_string())
}

/// Every token answered by a field of the same name, which is the shape the boilerplate had.
const FULL: &str = "struct T {
        primary: Color, on_primary: Color, radius: f32, spacing: f32, font_size: f32,
        icon_size: f32, muted: Color, scrollbar: Color, ink: Color, surface: Color,
    surface_alt: Color, border: Color, success: Color, warning: Color, error: Color,
    on_error: Color, info: Color, highlight_low: Color, highlight_med: Color, highlight_high: Color,
}";

#[test]
fn same_named_fields_answer_their_tokens() {
    let out = expand_str(FULL).expect("every token is answered");
    assert!(out.contains("fn primary"), "emits the token methods");
}

/// The regression this derive exists for: a fixed built-in that contradicts the theme around it has to stop the build rather than reach the screen.
#[test]
fn an_unanswered_token_is_a_compile_error() {
    let err = expand_str(&FULL.replace("radius: f32,", "")).expect_err("radius has no answer");
    let message = err.to_string();
    assert!(message.contains("radius"), "names the token: {message}");
    assert!(
        message.contains("#[theme(default(radius))]"),
        "offers the deliberate opt-out: {message}"
    );
}

#[test]
fn a_defaulted_token_is_accepted_and_left_to_the_trait() {
    let out = expand_str(&format!(
        "#[theme(default(radius))] {}",
        FULL.replace("radius: f32,", "")
    ))
    .expect("opting out answers it");
    assert!(
        !out.contains("fn radius ("),
        "no override, so the trait default stands"
    );
}

#[test]
fn an_alias_answers_a_token_the_field_is_not_named_after() {
    let out = expand_str(&FULL.replace(
        "warning: Color, error: Color,",
        "warning: Color, #[token(error)] danger: Color,",
    ))
    .expect("the alias answers `error`");
    assert!(out.contains("self . danger"), "reads the aliased field");
}

#[test]
fn an_expression_answers_a_token_no_field_holds() {
    let out = expand_str(&format!(
        "#[theme(scrollbar = self.muted.dim())] {}",
        FULL.replace("scrollbar: Color,", "")
    ))
    .expect("the expression answers `scrollbar`");
    assert!(out.contains("dim"), "emits the expression");
}

/// The three radius steps derive from `radius`, so silence there is the theme following its own base rather than a built-in contradicting it.
#[test]
fn the_radius_scale_is_not_required() {
    let out = expand_str(FULL).expect("valid");
    assert!(!out.contains("fn radius_md"), "left to derive from radius");
}

/// A metric step is an `f32`; answering one with the color branch would not compile at the call site, which is a long way from the attribute that caused it.
#[test]
fn a_spacing_step_is_typed_as_a_metric() {
    let out = expand_str(&format!("#[theme(spacing_lg = 20.0)] {FULL}")).expect("valid");
    assert!(out.contains("fn spacing_lg (& self) -> f32"), "got: {out}");
}

#[test]
fn a_token_that_does_not_exist_is_rejected() {
    let err =
        expand_str(&format!("#[theme(default(nonesuch))] {FULL}")).expect_err("unknown token name");
    assert!(
        err.to_string().contains("not a ThemeTokens token"),
        "the error must name what went wrong: {}",
        err
    );
}

/// The table the derive and the transpiler share is a mirror of the trait, so a token added to one and not the other is a failing test rather than a derive that cannot answer it or a library whose `$theme` refuses it.
#[test]
fn the_shared_token_table_is_exactly_the_trait() {
    let context =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/theme-core/src/context.rs");
    let source = std::fs::read_to_string(&context).expect("theme-core's context.rs");
    let file = syn::parse_file(&source).expect("context.rs parses");
    let trait_item = file
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Trait(item) if item.ident == "ThemeTokens" => Some(item),
            _ => None,
        })
        .expect("context.rs declares `ThemeTokens`");
    let mut declared: Vec<(String, String)> = trait_item
        .items
        .iter()
        .filter_map(|item| match item {
            syn::TraitItem::Fn(method) if is_question(&method.sig) => {
                let syn::ReturnType::Type(_, ty) = &method.sig.output else {
                    return None;
                };
                Some((method.sig.ident.to_string(), quote::quote!(#ty).to_string()))
            }
            _ => None,
        })
        .collect();
    let mut tabled: Vec<(String, String)> = telar_project::theme_tokens::all()
        .map(|token| {
            let ty = match telar_project::theme_tokens::token_type(token) {
                Some(TokenType::Color) => "Color",
                Some(TokenType::Length) => "f32",
                Some(TokenType::Weight) => "u16",
                Some(TokenType::Declared) => "Declared",
                Some(TokenType::FontFamily) => "FontFamily",
                Some(TokenType::Duration) => "Duration",
                Some(TokenType::Factor) | Some(TokenType::Speed) => "f32",
                Some(TokenType::LoadingMotion) => "LoadingMotion",
                None => "not a token",
            };
            (token.to_string(), ty.to_string())
        })
        .collect();
    declared.sort();
    tabled.sort();
    assert_eq!(tabled, declared);
}

/// A token is a question asked of the theme alone, `fn x(&self) -> T`; a method taking anything more, like `register_extensions`, is not one.
fn is_question(sig: &syn::Signature) -> bool {
    sig.inputs.len() == 1 && !matches!(sig.output, syn::ReturnType::Default)
}

#[test]
fn a_theme_without_extension_fields_registers_none() {
    let out = expand_str(FULL).expect("valid");
    assert!(
        !out.contains("register_extensions"),
        "the trait's empty default stands: {out}"
    );
}

#[test]
fn an_extension_field_is_registered_by_its_value() {
    let out = expand_str(&FULL.replace(
        "border: Color,",
        "border: Color, #[theme(extension)] chips: ChipTokens, #[theme(extension)] charts: ChartTokens,",
    ))
    .expect("valid");
    assert!(
        out.contains(
            "fn register_extensions (& self , extensions : & mut :: telar :: ThemeExtensions)"
        ),
        "got: {out}"
    );
    assert!(out.contains("clone (& self . chips)"), "got: {out}");
    assert!(out.contains("clone (& self . charts)"), "got: {out}");
}

/// An extension field is not a token, so it neither answers one nor stops a same-named token field from answering it.
#[test]
fn an_extension_field_answers_no_token() {
    let out = expand_str(&FULL.replace(
        "border: Color,",
        "border: Color, #[theme(extension)] chips: ChipTokens,",
    ))
    .expect("valid");
    assert!(!out.contains("fn chips"), "got: {out}");
}

#[test]
fn an_unknown_field_option_is_rejected() {
    let err = expand_str(&FULL.replace("border: Color,", "#[theme(extensoin)] border: Color,"))
        .expect_err("a misspelled option");
    assert!(
        err.to_string().contains("#[theme(extension)]"),
        "got: {err}"
    );
}

#[test]
fn a_role_field_answers_with_its_own_type() {
    let out = expand_str(&FULL.replace(
        "border: Color,",
        "border: Color, radius_control: f32, font_weight_strong: u16, overlay: Color,",
    ))
    .expect("valid");
    assert!(
        out.contains("fn radius_control (& self) -> f32"),
        "got: {out}"
    );
    assert!(
        out.contains("fn font_weight_strong (& self) -> u16"),
        "got: {out}"
    );
    assert!(
        out.contains("fn overlay (& self) -> :: telar :: Color"),
        "got: {out}"
    );
}

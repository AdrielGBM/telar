[logic]
fn reading<T: std::fmt::Debug>(value: Option<T>) -> String {
    value.map_or_else(|| "unknown".to_string(), |v| format!("{v:?}"))
}

let scheme = memo(|| reading(telar::use_color_scheme()));
let reduced = memo(|| reading(telar::use_system_reduced_motion()));
let contrast = memo(|| reading(telar::use_system_high_contrast()));
let locales = memo(|| {
    let locales = telar::use_preferred_locales();
    if locales.is_empty() {
        "none reported".to_string()
    } else {
        let spelled: Vec<String> = locales.iter().map(ToString::to_string).collect();
        spelled.join(", ")
    }
});
let negotiated = memo(|| {
    let shipped = [telar::locale_tag!("es"), telar::locale_tag!("en")];
    telar::negotiate_locale(&telar::use_preferred_locales(), &shipped)
        .unwrap_or(&shipped[0])
        .to_string()
});

[view]
col gap:6 font_size:15 color:$theme.ink
    text "color scheme · {$scheme}"
    text "reduced motion · {$reduced}"
    text "high contrast · {$contrast}"
    text "languages · {$locales}"
    text "negotiated against es, en · {$negotiated}" color:$theme.primary

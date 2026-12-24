[logic]
fn scheme_name(scheme: telar::ColorScheme) -> &'static str {
    match scheme {
        telar::ColorScheme::Light => "light",
        telar::ColorScheme::Dark => "dark",
    }
}

let chosen = memo(|| telar::use_scheme_preference().as_str().to_string());

[view]
col gap:8
    text "Chosen: {$chosen} · in use: {scheme_name($scheme)}" font_size:13 color:$theme.ink
    row gap:8 wrap
        button label:"System" variant:ghost on_press:(|_| telar::set_scheme_preference(telar::SchemePreference::System))
        button label:"Light" variant:ghost on_press:(|_| telar::set_scheme_preference(telar::SchemePreference::Light))
        button label:"Dark" variant:ghost on_press:(|_| telar::set_scheme_preference(telar::SchemePreference::Dark))

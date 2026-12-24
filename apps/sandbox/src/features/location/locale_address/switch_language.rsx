[logic]
let active = memo(|| {
    telar::use_locale().map_or_else(|| "none".to_string(), |locale| locale.to_string())
});
let address = memo(|| {
    telar::use_locale().map_or_else(
        || "none".to_string(),
        |locale| telar::address_of(&telar::in_locale(locale)),
    )
});

[view]
col gap:10
    text "{t!(\"greeting\", name = \"Ada\")}" font_size:15 color:$theme.ink
    text "locale · {$active}   ·   address · {$address}" font_size:13 color:$theme.primary
    row gap:8 wrap
        button label:"English" variant:ghost on_press:(|_| telar::set_locale(telar::locale_tag!("en")))
        button label:"Español" variant:ghost on_press:(|_| telar::set_locale(telar::locale_tag!("es")))
        button label:"العربية" variant:ghost on_press:(|_| telar::set_locale(telar::locale_tag!("ar")))

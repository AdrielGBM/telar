[style]
@link_box
    fill: $theme.surface_alt
    radius: 8
    pad_x: 14
    pad_y: 6
    font_size: 14
    color: $theme.primary

[view]
col page_anchor:t!("locale_address.anchor")
    row gap:10 align:center wrap
        box @link_box to:in_locale(locale_tag!("en")) hover_style(fill:$theme.border)
            text "Read in English"
        box @link_box to:in_locale(locale_tag!("es")) hover_style(fill:$theme.border)
            text "Leer en español" lang:"es"

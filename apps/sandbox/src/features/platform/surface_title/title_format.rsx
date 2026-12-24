[logic]
fn bar_rule(parts: &telar::TitleParts<'_>) -> String {
    match parts.page {
        Some(page) => format!("{page} | {}", parts.app),
        None => parts.app.to_string(),
    }
}

let shown = memo(telar::use_surface_title);

[view]
col gap:10
    text "{$shown}" font_size:15 color:$theme.ink
    row gap:8 wrap
        button label:"Page | App" variant:ghost on_press:(|_| telar::set_title_format(bar_rule))
        button label:"Page — App" variant:ghost on_press:(|_| telar::set_title_format(telar::compose_title))

[logic]
let shown = memo(telar::use_surface_title);

[view]
col gap:10
    text "{$shown}" font_size:15 color:$theme.ink
    row gap:8 wrap
        button label:"Name this page" on_press:(|_| telar::set_page_title(Some("Surface title".to_string())))
        button label:"No page title" variant:ghost on_press:(|_| telar::set_page_title(None))
        button label:"Rename the app" variant:ghost on_press:(|_| telar::window::set_title("Telar sandbox"))

[logic]
let open = signal(false);

[view]
col
    button label:"Open the overlay" on_press:(|_| open.set(true))
    if $open
        overlay
            box fill:#00000080 grow:1 align:center justify:center on_press:(|_| open.set(false))
                box fill:$theme.surface stroke:$theme.border radius:12 pad:24 gap:12 on_press:(|_| ())
                    text "Drawn in an overlay" font_size:18 color:$theme.ink
                    text "Above the page and outside any clip. Press the dimmed area to close it." font_size:13 color:$theme.muted
                    button label:"Close" variant:outline on_press:(|_| open.set(false))

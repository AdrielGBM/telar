[logic]
let night = signal(true);

[view]
col gap:8
    col theme:(if $night { crate::core::theme::SandboxTheme::midnight() } else { crate::core::theme::SandboxTheme::pastel() }) fill:$theme.surface pad:14 radius:10 gap:6
        text "Everything under this column reads its own theme" font_size:14 color:$theme.ink
        text "however many children it has, and the theme chosen in the top bar does not reach it." font_size:12 color:$theme.muted
        box fill:$theme.primary radius:8 pad_x:12 pad_y:6
            text "primary" font_size:12 color:$theme.on_primary
    button label:"Switch this one" variant:ghost on_press:(|_| night.toggle())

[logic]
let calm = signal(false);
let reading = memo(move || if calm.get() { "on" } else { "off" }.to_string());

[view]
row gap:12 align:center
    box role:switch toggled:$calm a11y_label:"Reduce motion" fill:(if $calm { $theme.primary } else { $theme.surface_alt }) stroke:$theme.muted radius:14 pad_x:14 pad_y:6 cursor:pointer on_press:(|_| calm.set(!calm.get()))
        text "≈ {$reading}" font_size:13 color:(if $calm { $theme.on_primary } else { $theme.ink })
    text "A reader hears “Reduce motion, switch, {$reading}”" font_size:12 color:$theme.muted

[logic]
let heavy = signal(false);
let weight = move || if heavy.get() { 850.0f32 } else { 250.0 };

[view]
col gap:8 color:$theme.ink
    col gap:8 font_family:"Telar Test, sans_serif"
        text "Telar Test along its wght axis" font_size:22 font_variation:(wght weight()) transition(font_variation 400ms)
        text "Optical size 14" font_size:18 font_variation:(opsz 14)
        text "Optical size 32" font_size:18 font_variation:(opsz 32)
    text "0123456789 with tabular figures" font_size:16 font_features:(tnum)
    button label:"Move the axis" variant:ghost on_press:(|_| heavy.toggle())

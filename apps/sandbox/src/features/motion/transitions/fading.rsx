[logic]
let fade = signal(1.0f32);

[view]
row gap:14 align:center wrap
    box width:130 height:64 fill:$theme.primary radius:12 opacity:$fade align:center justify:center transition(opacity 300ms ease_in_out)
        text "fade" font_size:13 color:$theme.on_primary
    button label:"Toggle the opacity" on_press:(|_| { let v = fade.peek(); fade.set(if v > 0.5 { 0.15 } else { 1.0 }) })

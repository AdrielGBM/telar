[logic]
let pulse = signal(0.0f32);

[view]
col gap:12
    row gap:12 align:center
        button label:"Slide" on_press:(|_| pulse.set(if pulse.get() < 0.5 { 1.0 } else { 0.0 }))
        spinner label:"Working"
    box dir:ltr fill:$theme.surface_alt radius:6 height:12 width:260
        box fill:$theme.primary radius:6 height:12 width:40 translate_x:($pulse * 220.0) transition(translate_x 1200ms ease_in_out)

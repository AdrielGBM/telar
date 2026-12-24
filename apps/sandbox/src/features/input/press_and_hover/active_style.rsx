[logic]
let presses = signal(0i32);

[view]
box fill:$theme.surface_alt stroke:$theme.border radius:10 pad:16 cursor:pointer active_style(fill:$theme.primary) on_press:(|_| $presses += 1)
    text "Hold me down · pressed {$presses} times" font_size:14 color:$theme.ink

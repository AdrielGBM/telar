[logic]
let presses = signal(0i32);

[view]
row gap:12 align:center
    box role:button a11y_label:"Add one" fill:$theme.surface_alt stroke:$theme.border radius:8 pad_x:14 pad_y:8 cursor:pointer on_press:(|_| $presses += 1)
        text "+1" font_size:13 color:$theme.ink
    text "Pressed {$presses} times: Tab to it, then Enter or Space" font_size:12 color:$theme.muted

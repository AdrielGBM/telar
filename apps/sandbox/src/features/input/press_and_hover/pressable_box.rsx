[logic]
let presses = signal(0i32);

[view]
box fill:$theme.surface_alt radius:10 pad:20 align:center justify:center on_press:(|_| $presses += 1)
    text "Press anywhere in this box · {$presses}" font_size:14 color:$theme.ink

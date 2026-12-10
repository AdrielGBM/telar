[logic]
let at_x = signal(0.0f32);
let at_y = signal(0.0f32);

[view]
col gap:10 width:100%
    box fill:$theme.surface_alt stroke:$theme.border radius:10 height:96 width:100% cursor:crosshair on_pointer_move:(|x, y| { at_x.set(x); at_y.set(y) })
    text "x {$at_x.round()} · y {$at_y.round()}" font_size:13 color:$theme.primary

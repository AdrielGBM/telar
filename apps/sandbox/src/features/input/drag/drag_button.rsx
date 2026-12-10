[logic]
let at = signal(0.0f32);

[view]
col gap:10 width:100%
    box fill:$theme.surface_alt stroke:$theme.border radius:10 height:72 width:100% pad:12 cursor:grab drag_button:secondary,auxiliary on_drag:(|x, _y| at.set(x))
        text "Drag me with the right or middle button too" font_size:12 color:$theme.muted
    text "at {$at.round()}" font_size:13 color:$theme.primary

[logic]
let at = signal(0.0f32);
let settled = signal(String::from("nothing yet"));

[view]
col gap:10 width:100%
    box fill:$theme.surface_alt stroke:$theme.border radius:10 height:80 width:100% cursor:grab active_style(fill:$theme.primary) on_drag:(|x, _y| at.set(x)) on_drag_end:(|x, y| settled.set(format!("{x:.0}, {y:.0}")))
    text "dragging at {$at.round()} · settled at {$settled}" font_size:13 color:$theme.muted

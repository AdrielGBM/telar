[logic]
let wheel = signal(0.0f32);
let alt = signal(String::from("no alt-click yet"));

[view]
col gap:10 width:100%
    box fill:$theme.surface_alt stroke:$theme.border radius:10 height:80 width:100% pad:12 on_scroll:(|_dx, dy| wheel.set(wheel.get() + dy)) on_non_primary_press:(|button| alt.set(format!("{button:?}")))
        text "Scroll over me, or click with the right button" font_size:12 color:$theme.muted
    row gap:16
        text "wheel {$wheel.round()}" font_size:13 color:$theme.primary
        text "{$alt}" font_size:13 color:$theme.muted

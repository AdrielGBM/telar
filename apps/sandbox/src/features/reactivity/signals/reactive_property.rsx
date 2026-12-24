[logic]
let count = signal(4i32);
let level = memo(move || (count.get() as f32 / 10.0).clamp(0.18, 1.0));

[view]
col gap:8
    box fill:$theme.primary radius:8 height:36 opacity:$level
    text "opacity = count / 10 = {$level}" font_size:12 color:$theme.muted
    row gap:10
        button label:"Fainter" variant:outline on_press:(|_| count.update(|n| *n = (*n - 1).max(0)))
        button label:"Stronger" on_press:(|_| count.update(|n| *n = (*n + 1).min(10)))

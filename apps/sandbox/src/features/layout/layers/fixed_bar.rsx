[logic]
let shown = signal(false);
let taps = signal(0u32);

[view]
col gap:12
    switch selected:shown label:"Show the bar"
    text "Taps on the bar: {$taps}" font_size:13 color:$theme.muted
    if $shown
        layer justify:end align:center pad:24
            row gap:12 pad_x:16 pad_y:10 radius:12 fill:$theme.surface stroke:$theme.border align:center role:section a11y_label:"Fixed bar"
                text "Fixed over the surface" font_size:13 color:$theme.ink
                button label:"Tap" on_press:(|_| taps.update(|n| *n += 1))

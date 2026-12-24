[logic]
let accent = signal(theme.get().primary);
let alt = signal(false);

[view]
row gap:14 align:center wrap
    col gap:6 align:center
        box width:72 height:72 fill:$accent radius:14 transition(fill 250ms ease-out)
        text "250ms ease-out" font_size:11 color:$theme.muted
    col gap:6 align:center
        box width:72 height:72 fill:$accent radius:14 transition(fill spring(170, 16))
        text "spring(170, 16)" font_size:11 color:$theme.muted
    button label:"Toggle the color" on_press:(|_| { alt.toggle(); accent.set(if alt.get() { $theme.purple } else { $theme.primary }) })

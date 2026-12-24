[logic]
let show = signal(true);

[view]
col gap:10
    button label:"Toggle" on_press:(|_| show.toggle())
    if $show
        row gap:8 align:center pad_y:4
            box fill:$theme.primary radius:4 width:8 height:8
            text "Now you see me" font_size:14 color:$theme.ink
    else
        text "…now you don't" font_size:14 color:$theme.muted

[view]
scroll height:160 width:100%
    col gap:8 pad_x:2 width:100%
        for i in 0..12
            box fill:$theme.surface_alt stroke:$theme.border radius:8 pad_x:14 pad_y:10
                text "Scrollable item {i}" font_size:13 color:$theme.ink

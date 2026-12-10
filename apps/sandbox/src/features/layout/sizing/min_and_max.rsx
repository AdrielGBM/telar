[view]
col gap:16 width:100%
    row gap:10 wrap
        box fill:$theme.purple radius:6 min_width:200 grow:1 height:30
        box fill:$theme.purple radius:6 min_width:200 grow:1 height:30
        box fill:$theme.purple radius:6 min_width:200 grow:1 height:30
    row gap:10 align:start
        box fill:$theme.surface_alt stroke:$theme.border radius:8 min_height:72 width:130 pad:10
            text "short" font_size:12 color:$theme.muted
        box fill:$theme.surface_alt stroke:$theme.border radius:8 min_height:72 width:130 pad:10
            text "long enough to push past the floor on its own" font_size:12 color:$theme.muted

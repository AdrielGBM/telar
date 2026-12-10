[style]
@center
    align: center
    justify: center

@tile
    fill: $theme.surface_alt
    stroke: $theme.border
    radius: 10

[view]
row gap:14 wrap font_size:13 color:$theme.ink text_align:center
    box @center @tile width:150 height:70
        text "@center @tile"
    box @center @tile stroke:$theme.primary width:150 height:70
        text "inline stroke wins"

[style]
@center
    align: center
    justify: center

[view]
row gap:14 wrap font_size:13 text_align:center
    box @center fill:$theme.primary radius:10 width:150 height:70
        text "fill" color:$theme.on_primary
    box @center stroke:$theme.primary stroke_width:2 radius:10 width:150 height:70
        text "stroke" color:$theme.primary
    box @center fill:$theme.surface_alt stroke:$theme.primary stroke_width:2 radius:10 width:150 height:70
        text "fill + stroke" color:$theme.ink

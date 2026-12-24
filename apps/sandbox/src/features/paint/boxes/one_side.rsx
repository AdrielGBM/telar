[style]
@side
    fill: $theme.surface_alt
    stroke: $theme.success
    width: 150
    height: 70
    align: center
    justify: center

[view]
row gap:14 wrap align:center font_size:13 color:$theme.ink text_align:center
    box @side stroke_width:"0 0 2 0"
        text "bottom"
    box @side stroke_width_end:2
        text "end"
    box @side stroke_width:"3 0 1 0"
        text "3 top · 1 bottom"

[style]
@corner
    fill: $theme.primary
    width: 130
    height: 64
    align: center
    justify: center

[view]
row gap:14 wrap align:center font_size:13 color:$theme.on_primary text_align:center
    box @corner radius:"16 16 0 0"
        text "top only"
    box @corner radius:16 radius_bottom:0
        text "radius_bottom:0"
    box @corner radius_start:20
        text "start"

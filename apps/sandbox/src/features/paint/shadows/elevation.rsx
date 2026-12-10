[style]
@card
    fill: $theme.surface
    radius: 10
    width: 150
    height: 76

[view]
box fill:$theme.surface_alt radius:12 pad:24 width:100%
    row gap:20 wrap align:center font_size:12 color:$theme.muted
        col gap:8 align:center
            box @card shadow_y:2 shadow_blur:6 shadow_color:#0000002e
            text "low"
        col gap:8 align:center
            box @card shadow_y:6 shadow_blur:16 shadow_color:#00000033
            text "medium"
        col gap:8 align:center
            box @card shadow_y:12 shadow_blur:28 shadow_color:#0000003d
            text "high"

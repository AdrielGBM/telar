[style]
@spot
    fill: $theme.surface_alt
    stroke: $theme.border
    radius: 8
    pad_x: 14
    pad_y: 10
    font_size: 12
    color: $theme.ink

[view]
row gap:10 wrap
    box @spot cursor:pointer
        text "pointer"
    box @spot cursor:crosshair
        text "crosshair"
    box @spot cursor:grab
        text "grab"
    box @spot cursor:col_resize
        text "col_resize"
    box @spot cursor:not_allowed
        text "not_allowed"

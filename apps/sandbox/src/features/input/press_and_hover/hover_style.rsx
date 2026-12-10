[style]
@tile
    fill: $theme.surface_alt
    radius: 10
    pad: 16
    width: 150
    height: 64
    align: center
    justify: center

[view]
row gap:10 wrap
    box @tile hover_style(fill:$theme.primary)
        text "Fill on hover" font_size:13 color:$theme.ink
    box @tile stroke:$theme.border hover_style(stroke:$theme.primary radius:20)
        text "Stroke and radius" font_size:13 color:$theme.ink

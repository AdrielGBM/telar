[style]
@swatch
    gap: 6
    align: center

@chip
    radius: 10
    width: 100%
    height: 52
    stroke: $theme.border

[view]
grid cols:"fit 120" gap:12 width:100% font_size:12 color:$theme.ink
    col @swatch
        box @chip fill:$theme.ink
        text "ink"
    col @swatch
        box @chip fill:$theme.muted
        text "muted"
    col @swatch
        box @chip fill:$theme.surface
        text "surface"
    col @swatch
        box @chip fill:$theme.surface_alt
        text "surface_alt"
    col @swatch
        box @chip fill:$theme.border
        text "border"
    col @swatch
        box @chip fill:$theme.background
        text "background"

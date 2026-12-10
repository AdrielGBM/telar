[style]
@swatch
    gap: 6
    align: center

@burst
    radius: 10
    width: 100%
    height: 80

[view]
grid cols:"fit 160" gap:12 width:100% font_size:12 color:$theme.muted
    col @swatch
        box @burst fill:radial(70, $theme.cyan, $theme.primary)
        text "radius 70"
    col @swatch
        box @burst fill:radial($theme.warning, $theme.danger)
        text "default radius"
    col @swatch
        box @burst fill:radial(80, $theme.success, $theme.cyan 0.45, $theme.purple)
        text "3 stops, the middle at 0.45"

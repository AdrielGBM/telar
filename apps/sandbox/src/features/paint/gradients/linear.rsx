[style]
@swatch
    gap: 6
    align: center

@band
    radius: 10
    width: 100%
    height: 72

[view]
grid cols:"fit 160" gap:12 width:100% font_size:12 color:$theme.muted
    col @swatch
        box @band fill:linear(horizontal, $theme.danger, $theme.primary)
        text "horizontal"
    col @swatch
        box @band fill:linear($theme.purple, $theme.success)
        text "vertical (the default)"
    col @swatch
        box @band fill:linear(diagonal, $theme.warning, $theme.danger)
        text "diagonal"

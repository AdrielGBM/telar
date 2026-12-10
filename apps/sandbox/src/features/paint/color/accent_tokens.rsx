[style]
@swatch
    gap: 6
    align: center

@chip
    radius: 10
    width: 100%
    height: 52

[view]
grid cols:"fit 120" gap:12 width:100% font_size:12 color:$theme.ink
    col @swatch
        box @chip fill:$theme.primary
        text "primary"
    col @swatch
        box @chip fill:$theme.success
        text "success"
    col @swatch
        box @chip fill:$theme.danger
        text "danger"
    col @swatch
        box @chip fill:$theme.warning
        text "warning"
    col @swatch
        box @chip fill:$theme.purple
        text "purple"
    col @swatch
        box @chip fill:$theme.cyan
        text "cyan"

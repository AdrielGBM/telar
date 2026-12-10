[style]
@backdrop
    fill: linear(horizontal, $theme.primary, $theme.purple, $theme.danger)
    align: center
    justify: center

@swatch
    width: 96
    height: 96
    radius: 10

@mode
    gap: 6
    align: center

[view]
row gap:16 wrap pad:12 font_size:12 color:$theme.muted
    col @mode
        box @backdrop @swatch
            box @swatch fill:$theme.warning blend:normal
        text "normal"
    col @mode
        box @backdrop @swatch
            box @swatch fill:$theme.warning blend:multiply
        text "multiply"
    col @mode
        box @backdrop @swatch
            box @swatch fill:$theme.warning blend:screen
        text "screen"
    col @mode
        box @backdrop @swatch
            box @swatch fill:$theme.warning blend:difference
        text "difference"
    col @mode
        box @backdrop @swatch
            box @swatch fill:$theme.warning blend:color-dodge
        text "color-dodge"

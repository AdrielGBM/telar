[style]
@faded
    fill: $theme.danger
    radius: 10
    width: 120
    height: 72

@level
    gap: 6
    align: center

[view]
col gap:14 width:100% font_size:12 color:$theme.muted
    row gap:14 wrap
        col @level
            box @faded opacity:1.0
            text "1.0"
        col @level
            box @faded opacity:0.6
            text "0.6"
        col @level
            box @faded opacity:0.3
            text "0.3"
        col @level
            box @faded opacity:0.1
            text "0.1"
    col gap:6
        box fill:linear(horizontal, $theme.primary, $theme.purple, $theme.danger) radius:12 height:80 opacity:0.75 pad:12
            box fill:$theme.surface radius:6 width:48 height:24
        text "The gradient and the box on it fade together, at 0.75"

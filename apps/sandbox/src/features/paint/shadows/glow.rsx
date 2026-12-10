[style]
@glowing
    radius: 12
    width: 150
    height: 72
    shadow_y: 8
    shadow_blur: 22

@tone
    gap: 10
    align: center

[view]
row gap:20 wrap pad:12 font_size:12 color:$theme.muted
    col @tone
        box @glowing fill:$theme.primary shadow_color:$theme.primary
        text "primary"
    col @tone
        box @glowing fill:$theme.danger shadow_color:$theme.danger
        text "danger"
    col @tone
        box @glowing fill:$theme.purple shadow_color:$theme.purple
        text "purple"

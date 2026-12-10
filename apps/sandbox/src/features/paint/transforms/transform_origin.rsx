[style]
@tile
    radius: 8
    width: 56
    height: 56

[view]
row gap:56 justify:center pad_y:24 pad_x:48 wrap font_size:11 color:$theme.muted
    col gap:28 align:center
        box @tile fill:$theme.primary scale:1.5
        text "center (the default)"
    col gap:28 align:center
        box @tile fill:$theme.success scale:1.5 transform_origin:start
        text "start"
    col gap:28 align:center
        box @tile fill:$theme.warning scale:1.5 transform_origin:end
        text "end"
    col gap:28 align:center
        box @tile fill:$theme.danger rotate:30 transform_origin:(start end)
        text "(start end)"

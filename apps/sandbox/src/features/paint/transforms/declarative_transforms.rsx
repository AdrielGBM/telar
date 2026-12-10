[style]
@tile
    radius: 8
    width: 56
    height: 56

[view]
row gap:24 justify:center pad_y:16 wrap
    box @tile fill:$theme.primary
    box @tile fill:$theme.success rotate:20
    box @tile fill:$theme.warning scale:1.3
    box @tile fill:$theme.danger rotate:15 scale:0.85
    box @tile fill:$theme.ink rotate:-12 translate_y:-8

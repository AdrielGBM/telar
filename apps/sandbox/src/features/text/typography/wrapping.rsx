[view]
col gap:8 width:100% font_size:14 color:$theme.ink
    text "Text wraps to the width it is given and reports the exact height its lines need, so what follows it is never overlapped: resize the window and watch this paragraph reflow." max_width:520
    box fill:$theme.surface_alt radius:8 pad:8 width:270 clip
        text "This one keeps going instead of wrapping." text_wrap:nowrap

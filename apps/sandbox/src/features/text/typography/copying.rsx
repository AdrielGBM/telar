[view]
col gap:16 width:320 font_size:14 color:$theme.ink selectable
    col font_family:monospace
        row gap:12
            text "1" selectable:false color:$theme.muted
            text "let total = price * count;"
        row gap:12
            text "2" selectable:false color:$theme.muted
            text "draw(total);"
    text
        span "Counted by "
        box copies:"Ada Lovelace" pad_x:4 radius:3 fill:$theme.surface
            text "@ada"
        span " on Monday."

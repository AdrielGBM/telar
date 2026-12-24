[style]
@link_box
    fill: $theme.surface_alt
    radius: 8
    pad_x: 14
    pad_y: 6
    font_size: 14
    color: $theme.primary

[view]
col gap:12 width:100%
    row gap:10 align:center wrap page_anchor:"links-top"
        box @link_box to:page_anchor("links-bottom") hover_style(fill:$theme.border)
            text "Down to the last row"
    scroll height:160 width:100%
        col gap:8 width:100%
            for i in 0..10
                text "Row {i}" font_size:13 color:$theme.muted
            row page_anchor:"links-bottom" gap:10 align:center
                box @link_box to:page_anchor("links-top") hover_style(fill:$theme.border)
                    text "Back to the top"

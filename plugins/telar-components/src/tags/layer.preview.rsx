[previews "Built-in tags/layer" layout:centered viewport:480x320]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:8
    text "The page goes on under it."
    layer justify:end align:center pad:16
        row pad_x:16 pad_y:8 radius:full fill:$theme.surface stroke:$theme.border stroke_width:1
            text "Layer"

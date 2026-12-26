[previews "Built-in tags/grid" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
grid cols:3 gap:8 width:240
    for number in 1..=6
        box height:48 radius:4 fill:$theme.surface_alt align:center justify:center
            text "{number}"

[preview "Columns of their own size"]
grid cols:"1fr 2fr 1fr" gap:8 width:320
    for number in 1..=3
        box height:48 radius:4 fill:$theme.surface_alt align:center justify:center
            text "{number}"

[preview "As many as fit" args(width:320.0)]
grid cols:"fit 96" gap:8 width:width
    for number in 1..=5
        box height:48 radius:4 fill:$theme.surface_alt align:center justify:center
            text "{number}"

[preview "Taking several cells" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
grid cols:3 gap:8 width:240
    box col_span:2 height:48 radius:4 fill:$theme.primary
    box row_span:2 radius:4 fill:$theme.surface_alt
    box height:48 radius:4 fill:$theme.surface_alt
    box height:48 radius:4 fill:$theme.surface_alt

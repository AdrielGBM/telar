[previews "Built-in tags/col" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:8
    text "Column"
    text "One under another"

[preview "Placed across" matrix:(dir)]
col width:200 gap:8 align:end pad:12 radius:8 fill:$theme.surface_alt
    text "Width"
    text "Corner radius"
    text "Opacity"

[preview "Room shared out"]
col width:200 height:200 gap:8
    box height:32 radius:4 fill:$theme.surface_alt
    box grow:1 radius:4 fill:$theme.primary
    box height:32 radius:4 fill:$theme.surface_alt

[preview "Spread along"]
col width:200 height:200 justify:between pad:12 radius:8 fill:$theme.surface_alt
    text "Layers"
    text "Assets"
    text "History"

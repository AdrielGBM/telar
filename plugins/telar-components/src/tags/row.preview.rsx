[previews "Built-in tags/row" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row gap:8
    text "Row"
    text "One beside another"

[preview "Room shared out" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row width:320 height:48 gap:8
    box width:64 radius:4 fill:$theme.surface_alt
    box grow:1 radius:4 fill:$theme.primary
    box width:64 radius:4 fill:$theme.surface_alt

[preview "Spread along"]
row width:320 justify:between align:center pad:12 radius:8 fill:$theme.surface_alt
    text "Opacity"
    text "80%" color:$theme.muted

[preview "Going on in another line" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row width:240 gap:8 wrap
    for name in ["Logo", "Frame 1", "Hero image", "Button", "Icon set"]
        box pad_x:10 pad_y:4 radius:full fill:$theme.surface_alt
            text "{name}"

[logic]
let arrival = signal(0.0f32);

[view]
scroll height:200 width:100%
    col width:100% gap:12
        box height:260 width:100%
            text "Scroll down." font_size:12 color:$theme.muted
        box fill:$theme.primary radius:10 height:80 width:100% opacity:$arrival track_view_progress:arrival view_range:entry align:center justify:center
            text "arrived" font_size:14 color:$theme.on_primary
        box height:120 width:100%

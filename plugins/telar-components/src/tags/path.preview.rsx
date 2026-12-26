[previews "Built-in tags/path" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
path d:"M4 20 L12 4 L20 20 Z" view_box:"0 0 24 24" fill:$theme.primary width:64 height:64 a11y_label:"Path"

[preview "Strokes and their ends"]
row gap:24
    path d:"M4 12 L20 12" view_box:"0 0 24 24" stroke:$theme.ink stroke_width:8 stroke_cap:butt width:64 height:64 a11y:hidden
    path d:"M4 12 L20 12" view_box:"0 0 24 24" stroke:$theme.ink stroke_width:8 stroke_cap:round width:64 height:64 a11y:hidden
    path d:"M4 12 L20 12" view_box:"0 0 24 24" stroke:$theme.ink stroke_width:8 stroke_cap:square width:64 height:64 a11y:hidden

[preview "Dashed"]
path d:"M4 4 H20 V20 H4 Z" view_box:"0 0 24 24" stroke:$theme.primary stroke_width:2 stroke_dash:"6 4" width:96 height:96 a11y_label:"The bounds of the selection"

[preview "Holes"]
row gap:24
    path d:"M2 2 H22 V22 H2 Z M8 8 H16 V16 H8 Z" view_box:"0 0 24 24" fill:$theme.primary fill_rule:nonzero width:64 height:64 a11y:hidden
    path d:"M2 2 H22 V22 H2 Z M8 8 H16 V16 H8 Z" view_box:"0 0 24 24" fill:$theme.primary fill_rule:even_odd width:64 height:64 a11y:hidden

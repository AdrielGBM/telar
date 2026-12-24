[style]
@cell
    fill: $theme.primary
    radius: 6
    height: 44
    align: center
    justify: center

[view]
grid cols:3 gap:10 width:100% font_size:13 color:$theme.on_primary
    box @cell
        text "1"
    box @cell
        text "2"
    box @cell
        text "3"
    box @cell col_span:2
        text "span 2"
    box @cell
        text "5"

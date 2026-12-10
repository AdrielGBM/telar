[view]
scroll height:220 width:100%
    col width:100%
        for section in 0..3
            col width:100%
                box fill:$theme.primary pad_x:12 pad_y:8 sticky inset_top:0
                    text "Section {section}" font_size:13 color:$theme.on_primary
                for i in 0..6
                    box pad_x:12 pad_y:8
                        text "Row {i} of section {section}" font_size:12 color:$theme.ink
        box fill:$theme.surface_alt stroke:$theme.border pad_x:12 pad_y:8 sticky inset_bottom:0
            text "A footer held at the bottom edge until its own place scrolls into view" font_size:12 color:$theme.muted

[style]
@place_link
    fill: $theme.surface
    radius: 6
    pad_x: 10
    pad_y: 4
    font_size: 12
    color: $theme.ink

@place
    width: 100%
    gap: 6
    pad: 12

[view]
scroll height:260 width:100% arrival_margin_top:40
    col width:100%
        row sticky inset_top:0 height:40 width:100% gap:8 pad_x:12 align:center fill:$theme.surface_alt a11y_label:"Bar over the sections"
            box @place_link to:page_anchor("arrival-one") hover_style(fill:$theme.border)
                text "One"
            box @place_link to:page_anchor("arrival-two") hover_style(fill:$theme.border)
                text "Two"
            box @place_link to:page_anchor("arrival-three") hover_style(fill:$theme.border)
                text "Three"
        col @place page_anchor:"arrival-one"
            text "Section one" font_size:13 font_weight:600 color:$theme.ink
            for i in 0..6
                text "Row {i} of section one" font_size:12 color:$theme.muted
        col @place page_anchor:"arrival-two"
            text "Section two" font_size:13 font_weight:600 color:$theme.ink
            for i in 0..6
                text "Row {i} of section two" font_size:12 color:$theme.muted
        col @place page_anchor:"arrival-three"
            text "Section three" font_size:13 font_weight:600 color:$theme.ink
            for i in 0..6
                text "Row {i} of section three" font_size:12 color:$theme.muted

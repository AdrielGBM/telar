[logic]
let pinned = signal(true);
let cut = signal(true);

[view]
col gap:12 width:100%
    row gap:16 wrap
        switch selected:pinned label:"Stage sticks"
        switch selected:cut label:"Strip clips"
    scroll height:200 width:100%
        col width:100% gap:12
            text "Switched off, the stage stays where the flow put it; its inset waits for it to stick again." font_size:12 color:$theme.muted
            col height:600 width:100%
                box fill:$theme.primary radius:10 height:120 width:100% sticky:$pinned inset_top:40 align:center justify:center
                    text "stage" font_size:14 color:$theme.on_primary
            box height:120 width:100%
    box fill:$theme.surface_alt radius:8 width:220 height:40 pad:8 clip:$cut
        row gap:8
            for i in 0..6
                box fill:$theme.primary radius:6 width:60 height:24 shrink:0 align:center justify:center
                    text "{i}" font_size:12 color:$theme.on_primary

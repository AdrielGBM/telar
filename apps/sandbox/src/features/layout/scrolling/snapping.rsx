[logic]
let shown = signal(0usize);

[view]
col gap:8
    scroll width:100% height:120 snap_x:start snapped:shown drag_scrolls wheel_scrolls_sideways a11y_label:"Frames"
        row
            for number in 1..=4
                box width:100% shrink:0 height:120 align:center justify:center fill:$theme.surface_alt
                    text "Frame {number}" color:$theme.ink
    text "At frame {$shown + 1}" font_size:12 color:$theme.muted

[logic]
let first = signal(Rect::default());
let second = signal(Rect::default());
let line = signal(Rect::default());
let tab = signal(0i32);
let marker_x = memo(move || {
    if tab.get() == 0 {
        first.get().x
    } else {
        second.get().x
    }
});
let marker_w = memo(move || {
    if tab.get() == 0 {
        first.get().width
    } else {
        second.get().width
    }
});

[style]
@tab
    fill: $theme.surface_alt
    radius: 8
    pad_x: 16
    pad_y: 8
    font_size: 12
    color: $theme.ink

[view]
col gap:8 width:100%
    row gap:8
        box @tab cursor:pointer track_rect:first on_press:(|_| tab.set(0))
            text "Overview"
        box @tab cursor:pointer track_rect:second on_press:(|_| tab.set(1))
            text "Details"
    box height:3 width:100%
        box fill:$theme.primary radius:2 height:3 absolute track_rect:line translate_x:($marker_x - $line.x) width:$marker_w

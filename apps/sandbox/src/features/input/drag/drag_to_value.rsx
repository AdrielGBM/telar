[logic]
const TRACK: f32 = 280.0;

let value = signal(0.4f32);
let thumb_x = memo(move || value.get() * (TRACK - 14.0));
let percent = memo(move || (value.get() * 100.0).round() as i32);

[view]
col gap:10
    box dir:ltr fill:$theme.surface_alt radius:7 height:14 width:TRACK cursor:grab on_drag:(|x, _y| value.set((x / TRACK).clamp(0.0, 1.0)))
        box fill:$theme.primary radius:7 width:14 height:14 translate_x:$thumb_x
    text "value · {$percent}%" font_size:14 color:$theme.muted

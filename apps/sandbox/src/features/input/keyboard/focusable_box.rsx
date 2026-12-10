[logic]
let focused = signal(false);

[view]
box fill:$theme.surface_alt radius:8 pad:16 focus_style(stroke:$theme.primary) on_focus:(|f| focused.set(f))
    text "Tab to me · focused: {$focused}" font_size:14 color:$theme.ink

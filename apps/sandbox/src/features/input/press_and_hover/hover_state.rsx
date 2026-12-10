[logic]
let hovering = signal(false);

[view]
box fill:$theme.surface_alt radius:10 pad:16 on_hover:(|h| hovering.set(h))
    text "Hover me · hovering: {$hovering}" font_size:14 color:$theme.ink

[logic]
let hovered = signal(false);

[view]
col gap:10 font_size:16 color:$theme.ink
    text "From the font's own metrics" underline
    text "Offset 4 · 2 thick · accent" underline underline_offset:4 decoration_thickness:2 decoration_color:$theme.primary
    text "Offset in em: 0.18em" font_size:24 underline underline_offset:0.18em decoration_thickness:2
    box on_hover:(|h| hovered.set(h)) cursor:pointer
        text "Hover me to underline" color:$theme.primary underline:$hovered underline_offset:4

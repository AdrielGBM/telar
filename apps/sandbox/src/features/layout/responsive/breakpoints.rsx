[logic]
let range = breakpoint("narrow")
    .at(640.0, "medium")
    .at(1024.0, "wide")
    .follow();
let gutter = breakpoint(8.0f32).at(640.0, 16.0).at(1024.0, 28.0).follow();
let tile = breakpoint(SizeDimension::Percent(1.0))
    .at(640.0, SizeDimension::Percent(0.48))
    .at(1024.0, SizeDimension::Percent(0.31))
    .follow();

[view]
col gap:10 width:100%
    text "range · {$range}" font_size:14 color:$theme.primary
    box fill:$theme.surface_alt radius:8 pad:$gutter width:100%
        row wrap gap:12
            for _ in 0..3
                box fill:$theme.cyan radius:6 height:40 width:$tile

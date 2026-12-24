[logic]
let bold = signal(true);
let italic = signal(false);
let styles = memo(move || {
    match (bold.get(), italic.get()) {
        (true, true) => "bold and italic",
        (true, false) => "bold",
        (false, true) => "italic",
        (false, false) => "plain",
    }
    .to_string()
});

[style]
@toggle
    stroke: $theme.border
    radius: 6
    width: 32
    height: 32
    align: center
    justify: center

[view]
row gap:8 align:center
    box @toggle cursor:pointer role:button toggled:$bold a11y_label:"Bold" fill:(if $bold { $theme.primary } else { $theme.surface_alt }) on_press:(|_| bold.set(!bold.get()))
        text "B" font_size:14 font_weight:bold color:(if $bold { $theme.on_primary } else { $theme.ink })
    box @toggle cursor:pointer role:button toggled:$italic a11y_label:"Italic" fill:(if $italic { $theme.primary } else { $theme.surface_alt }) on_press:(|_| italic.set(!italic.get()))
        text "I" font_size:14 font_style:italic color:(if $italic { $theme.on_primary } else { $theme.ink })
    text "The selection is {$styles}" font_size:12 color:$theme.muted

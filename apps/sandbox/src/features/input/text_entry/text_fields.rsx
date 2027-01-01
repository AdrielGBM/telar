[logic]
let name = signal(String::new());
let email = signal(String::new());

[style]
@field
    fill: $theme.surface_alt
    stroke: $theme.muted
    radius: 8
    pad_x: 12
    pad_y: 10
    width: 300
    max_width: 100%

[view]
col gap:10
    box @field
        input value:name font_size:15 color:$theme.ink a11y_label:"Name"
    box @field
        input value:email font_size:15 color:$theme.ink a11y_label:"Email"
    text "Hello, {$name}! ({$email})" font_size:14 color:$theme.muted

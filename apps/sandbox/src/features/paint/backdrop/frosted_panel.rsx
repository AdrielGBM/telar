[logic]
let frosted = signal(true);
let blur = move || if frosted.get() { 20.0f32 } else { 0.0 };

[style]
@stripe
    width: 28
    height: 160

[view]
box height:160 width:100%
    row
        for _ in 0..2
            box @stripe fill:$theme.primary
            box @stripe fill:$theme.warning
            box @stripe fill:$theme.danger
            box @stripe fill:$theme.purple
            box @stripe fill:$theme.success
    box role:button a11y_label:"Toggle the blur" absolute inset_top:30 inset_start:40 width:220 height:100 radius:14 fill:#ffffff59 backdrop_blur:blur() transition(backdrop_blur 250ms) on_press:(|_| frosted.set(!frosted.get())) cursor:pointer align:center justify:center
        text "Tap to toggle the blur" font_size:14 color:#111111

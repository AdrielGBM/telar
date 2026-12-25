[logic]
let stepped = signal(false);
let x = memo(move || if stepped.get() { 176.0 } else { 0.0 });

[view]
row gap:14 align:center wrap
    box dir:ltr width:200 height:24
        box width:24 height:24 fill:$theme.primary radius:6 translate_x:$x transition(translate_x 600ms steps(6, jump_end))
    button label:"Move" on_press:(|_| stepped.toggle())

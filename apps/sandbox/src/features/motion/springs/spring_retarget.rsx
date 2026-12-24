[logic]
let big = signal(false);
let scale = motion::Animated::<f32>::new(1.0, motion::spring(170.0, 12.0));

[view]
row gap:20 align:center
    box width:100 height:100 align:center justify:center
        box fill:$theme.primary radius:12 width:60 height:60 scale:$scale
    button label:"Bounce" on_press:(|_| { big.toggle(); scale.retarget(if big.get() { 1.3 } else { 0.6 }) })

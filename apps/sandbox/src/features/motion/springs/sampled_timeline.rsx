[logic]
let stops = motion::Timeline::<Color>::builder(theme.get().primary)
    .then(
        theme.get().purple,
        std::time::Duration::from_millis(500),
        motion::Easing::Linear,
    )
    .then(
        theme.get().success,
        std::time::Duration::from_millis(500),
        motion::Easing::Linear,
    )
    .build();
let scrub = signal(0.0f32);
let color = memo(move || stops.sample(scrub.get() / 100.0));

[view]
row gap:14 align:center
    box width:56 height:56 fill:$color radius:10
    col gap:6 grow:1
        slider value:scrub range:(0.0..=100.0) step:1 width:220 label:"Timeline progress" label_hidden:true
        text "p = {$scrub / 100.0}" font_size:12 color:$theme.muted

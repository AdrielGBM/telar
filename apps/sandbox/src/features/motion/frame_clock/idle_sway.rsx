[logic]
let running = signal(false);
let time = motion::frame_time_signal_while(move || running.get());
let swing = memo(move || (time.get().as_secs_f32() * std::f32::consts::TAU / 1.6).sin() * 90.0);
let seconds = memo(move || format!("{:.2} s", time.get().as_secs_f32()));
let state = memo(move || {
    if running.get() {
        "reading the clock: frames are requested"
    } else {
        "not reading: the loop is asleep"
    }
});

[view]
col gap:12
    row gap:12 align:center
        button label:"Start" on_press:(|_| running.set(true))
        button label:"Stop" variant:ghost on_press:(|_| running.set(false))
        text "{$seconds}" font_size:15 color:$theme.ink
    box height:24 width:260 align:center
        box fill:$theme.primary radius:12 width:24 height:24 translate_x:$swing
    text "{$state}" font_size:12 color:$theme.muted

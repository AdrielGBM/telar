[logic]
use std::time::Duration;

let volume = signal(30.0_f32);
let sent = signal(Vec::<i64>::new());
let send = Pace::throttle(Duration::from_millis(500))
    .run(AtDisposal::Cancel, move |level: i64| {
        sent.update(|sent| sent.push(level))
    });
effect(move || send.call(volume.get().round() as i64));

[view]
col gap:12
    slider label:"Volume" value:volume min:0 max:100 step:1 width:260
    text "Sent {$sent.len()} times, last {$sent.last().copied().unwrap_or_default()}" font_size:13 color:$theme.muted

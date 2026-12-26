[logic]
let lines = signal(4usize);
let following = signal(true);

[view]
col gap:8
    box role:log a11y_label:"Export log"
        scroll width:100% height:120 follow_end following:following
            col
                for number in 0..lines.get() key *number
                    text "Exported layer {$number + 1}" font_size:12 color:$theme.ink
    row gap:8
        button label:"Export another" on_press:(|_| lines.update(|n| *n += 1))
        button label:"Latest" variant:outline disabled:($following) on_press:(|_| following.set(true))

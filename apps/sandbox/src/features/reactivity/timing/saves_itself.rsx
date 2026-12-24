[logic]
use std::time::Duration;

let title = signal(String::from("Notes"));
let saved = signal(title.peek());
let save = Pace::debounce(Duration::from_millis(500))
    .at_most(Duration::from_secs(5))
    .run(AtDisposal::Run, move |text: String| saved.set(text));

[view]
col gap:12
    text_input label:"Title" value:title width:260 on_change:(|text: String| save.call(text))
    row gap:12 align:center
        button label:"Save now" variant:outline disabled:(!save.is_pending()) on_press:(|_| save.flush())
        if save.is_pending()
            text "Saving…" font_size:13 color:$theme.muted
        else
            text "Saved: {$saved}" font_size:13 color:$theme.muted

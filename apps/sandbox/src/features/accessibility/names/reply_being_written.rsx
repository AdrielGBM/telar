[logic]
use std::time::Duration;

const REPLY: &str =
    "The bridge opened in 1931 and is still the longest of its kind in the country.";

let words = REPLY.split_inclusive(' ').count();
let written = signal(words);
let writing = memo(move || written.get() < words);
let next = signal(None::<Timer>);
effect(move || {
    if writing.get() {
        let count = written.get() + 1;
        next.set(Some(run_after(Duration::from_millis(250), move || {
            written.set(count)
        })));
    }
});

[view]
col gap:12 width:320
    col role:log a11y_label:"Conversation" gap:8 font_size:14 color:$theme.ink
        text "When did the bridge open?" color:$theme.muted
        col silent:$writing
            text "{REPLY.split_inclusive(' ').take($written).collect::<String>()}"
    col role:status a11y_label:(if $writing { "Writing a reply" } else { "The reply is ready" })
    button label:"Write it again" variant:outline disabled:$writing on_press:(move |_| written.set(0))

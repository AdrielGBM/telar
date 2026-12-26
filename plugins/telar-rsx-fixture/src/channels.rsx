[logic]
/// Two values drawn by one named view, in a frame whose heading and row say how much of them is shown.
pub struct Props {
    /// The first value.
    pub hue: RwSignal<f32>,
    /// The second value.
    pub level: RwSignal<f32>,
    /// Whether the heading and the row say more.
    pub detailed: RwSignal<bool>,
}

let hue = props.hue;
let level = props.level;
let detailed = props.detailed;

[view]
frame
    if $detailed
        text "Every channel" slot:"header"
    else
        text "Channels" slot:"header"
    view channel with:("Hue", hue)
    view channel with:("Level", level)
    if $detailed
        text "of {count}" slot:"row" with:count
    match $level > 0.5
        true
            view note with:(String::from("Loud"))
        false
            view note with:String::from("Quiet")

[view "channel" with:(label: &'static str, value: RwSignal<f32>)]
row gap:4
    text "{label}"
    text "{$value}"

[view "note" with:(words: String)]
text "{words}"
text "{words}!"

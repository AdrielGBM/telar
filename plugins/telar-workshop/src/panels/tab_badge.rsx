[logic]
use telar::Tone;
use telar_components::{TagProps, tag};

/// What a panel counts, after the name on its tab; nothing while it counts none.
pub(crate) struct Props {
    #[props(into)]
    pub count: Reactive<Option<usize>>,
    #[props(into, default)]
    pub tone: Reactive<Tone>,
}

let (count, tone) = (props.count, props.tone);

[view]
row
    if let Some(count) = $count
        tag label:($count.to_string()) tone:tone

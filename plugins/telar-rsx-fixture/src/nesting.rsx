[logic]
/// Three boxes of a fixed height, one over another: a container, a `lazy` and a component's content, each holding a box that fills it inside conditions of its own, between a word at its top and one at its bottom.
pub struct Props {
    /// Whether the boxes are filled.
    pub filled: RwSignal<bool>,
    /// What is said of each filling, a line each.
    pub said: RwSignal<Vec<&'static str>>,
}

let (filled, said) = (props.filled, props.said);

[view]
col width:200
    col height:100
        view filling
    lazy when:$filled height:100
        view filling
    frame
        for word in $said key *word
            if $filled
                text "{$word} held"

[view "filling"]
text "Top"
if $filled
    match $said.len()
        0
            box grow:1
        _
            for word in $said key *word
                if !$word.is_empty()
                    text "{$word}"
            box grow:1
text "Bottom"

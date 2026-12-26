[logic]
/// What it holds, beside a label while there is room and under it while there is none.
pub struct Props {
    /// What it holds.
    pub children: Children,
    /// Whether the label stands over it.
    pub narrow: RwSignal<bool>,
}

let content = Movable::of(props.children)?;
let narrow = props.narrow;

[view]
match $narrow swap
    true
        col
            text "Over"
            outlet content grow:1
    false
        row
            text "Beside"
            outlet content grow:1

[logic]
/// A heading over what it holds, then a row built for a number, each handed by the call.
pub struct Props {
    /// What stands over the rest.
    #[props(default)]
    pub header: Children,
    /// What it holds.
    #[props(default)]
    pub children: Children,
    /// What it draws of a number.
    #[props(default)]
    pub row: telar::Template<u32>,
}

[view]
col
    children props.header
    children props.children
    children props.row with:7

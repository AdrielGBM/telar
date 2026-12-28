[logic]
pub struct Props {
    pub pad: f32,
    #[props(default)]
    pub children: Children,
}

[view]
box pad:(props.pad)
    children props.children

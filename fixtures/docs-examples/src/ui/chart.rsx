[logic]
pub struct Props {
    #[props(into)]
    pub data: Reactive<String>,
}

[view]
text "{$props.data}"

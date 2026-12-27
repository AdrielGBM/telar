[logic]
pub struct Props {
    #[props(into)]
    pub copied: Reactive<bool>,
}

[view]
if $props.copied
    icon name:"lucide:check" icon_size:12
else
    icon name:"lucide:copy" icon_size:12

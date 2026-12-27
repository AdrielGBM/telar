[logic]
pub struct Props {
    #[props(into)]
    pub name: Reactive<String>,
}

[view]
activity_item label:t!("chat.typing", name = $props.name) status:WorkStatus::Running

[logic]
use crate::shared::{self, Mark};
use crate::strings;
use telar::{ControlSize, Handler, Press};

/// What acts on an [`attachment`](crate::attachment), at the end of its name: the button that tries a failed one again, while it has failed, the caller's own controls, and the button that removes it, last. Each is a small ghost button named for the file it acts on.
pub(crate) struct Props {
    /// The file's name, which names each button.
    #[props(into)]
    pub name: Reactive<String>,
    /// Whether the attachment has failed, which shows the retry button.
    #[props(into)]
    pub failed: Reactive<bool>,
    /// Runs on the retry button; `None` draws none.
    #[props(some, default)]
    pub on_retry: Option<Handler>,
    /// Runs on the remove button; `None` draws none.
    #[props(some, default)]
    pub on_remove: Option<Handler>,
    /// Whether the buttons are unavailable.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// How large the buttons are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// The caller's own controls, between the two.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let named = |key: &'static str, name: &Reactive<String>| {
    let name = name.clone();
    move || strings::text_with(key, &[("name", &name.get())])
};
let retry_name = named(strings::RETRY_FILE, &props.name);
let remove_name = named(strings::REMOVE_FILE, &props.name);

[view]
row align:center gap:(shared::gap_xs(size))
    if let Some(retry) = props.on_retry.clone()
        if $props.failed
            button icon:Mark::Retry label:(retry_name()) variant:ghost tone:ink size:size disabled:($props.disabled) on_press:(move |_: Press| retry.run())
    children props.children
    if let Some(remove) = props.on_remove.clone()
        button icon:Mark::Close label:(remove_name()) variant:ghost tone:ink size:size disabled:($props.disabled) on_press:(move |_: Press| remove.run())

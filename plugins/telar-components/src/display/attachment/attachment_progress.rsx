[logic]
use crate::strings;

/// How far an [`attachment`](crate::attachment) has uploaded, under its name while it uploads: a thin `progress` across it, named for the file, its caption left to the words the attachment says.
pub(crate) struct Props {
    /// The file's name, which names the bar.
    #[props(into)]
    pub name: Reactive<String>,
    /// How far it has uploaded, from 0.0 to 1.0.
    #[props(into)]
    pub value: Reactive<f32>,
    /// Whether it uploads now, which alone shows the bar.
    #[props(into)]
    pub uploading: Reactive<bool>,
}

let named = {
    let name = props.name.clone();
    move || strings::text_with(strings::UPLOADING_FILE, &[("name", &name.get())])
};

[view]
col
    if $props.uploading
        progress label:(named()) label_hidden value:($props.value) size:small width:100%

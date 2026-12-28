[logic]
use crate::feedback::empty_state::host::EmptyStateHost;
use telar::{Role, RwSignal};

/// The place of what a collection shows while it has nothing: the status it says so in, there all along so a reader hears it as the last row goes, beside what it holds, shown while `nothing` reads true. The status says the title of the empty state shown, and nothing while there is none.
pub(crate) struct Props {
    /// Whether the collection has nothing.
    pub nothing: Reactive<bool>,
    /// The empty state.
    #[props(default)]
    pub children: Children,
}

let words: RwSignal<Option<Reactive<String>>> = signal(None);
let host = EmptyStateHost::new(words);
let said = move || words.get().map(|title| title.get()).unwrap_or_default();

[view]
col align:center justify:center grow:(if $props.nothing { 1.0 } else { 0.0 })
    col absolute role:Role::Status a11y_label:(said())
    if $props.nothing
        col
            children props.children member_of:host

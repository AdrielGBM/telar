//! How a call that sets a prop a component once had is refused: the wording the props derive writes, and what recognizes it in a compiler's message.

/// What opens the refusal of `former`, a prop of `component` that has another name now.
pub(crate) fn is_spelled(former: &str, component: &str) -> String {
    format!("`{former}` of `{component}` is spelled `")
}

/// What opens the refusal of `former`, a prop of `component` that no one prop took the place of.
pub(crate) fn is_no_prop(former: &str, component: &str) -> String {
    format!("`{former}` is no prop of `{component}` any more: ")
}

/// Whether `message` refuses the former prop `key` of `component`, as `#[props(former(…))]` declares it.
pub fn refuses_a_former_prop(message: &str, key: &str, component: &str) -> bool {
    message.starts_with(&is_spelled(key, component))
        || message.starts_with(&is_no_prop(key, component))
}

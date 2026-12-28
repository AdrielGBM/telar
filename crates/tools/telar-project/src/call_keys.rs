//! The keys a component call keeps for itself, so none of them reaches a prop: the transpiler tells a call's own keys from its props by them, and `#[derive(Props)]` refuses a field named after one, which no call could set.

/// The name assistive technology reads for the item a component returns, as for a built-in tag's box.
pub const A11Y_LABEL: &str = "a11y_label";

/// The language of the item a component returns, as for a built-in tag's box.
pub const LANG: &str = "lang";

/// Whether assistive technology skips the item a component returns.
pub const A11Y: &str = "a11y";

/// What the item a component returns is, in words that describe it from outside.
pub const ROLE: &str = "role";

/// Where the keyboard lands as a layer around the item a component returns opens, over where the layer would start it.
pub const AUTOFOCUS: &str = "autofocus";

/// The signal the node of the item a component returns is written into.
pub const TRACK_NODE_ID: &str = "track_node_id";

/// The `Children` or `Template` prop a child of a call is handed through.
pub const SLOT: &str = "slot";

/// Whether a child of a call is handed to the component at all, settled as the call is built.
pub const HANDED: &str = "handed";

/// The value a child of a call is built from, named where the child is handed through a `Template` prop.
pub const WITH: &str = "with";

/// How a call once said its language, refused with the spelling that replaced it.
pub const FORMER_LANG: &str = "a11y_lang";

/// The keys a `box`, `row`, `col` or `grid` paints a state of its own with, refused on a call: a component's states are its own.
pub const STATE_STYLE_KEYS: &[&str] = &[
    "hover_style",
    "active_style",
    "disabled_style",
    "focus_style",
];

/// The keys a call places the item a component returns with: its size, how it grows, shrinks and aligns in what holds it, its margins and where it is positioned. They are laid over the style the item declares, the call's winning; how the component lays out what it holds stays its own.
pub const PLACEMENT_KEYS: &[&str] = &[
    "width",
    "height",
    "min_width",
    "min_height",
    "max_width",
    "max_height",
    "basis",
    "aspect",
    "grow",
    "shrink",
    "align_self",
    "margin_top",
    "margin_bottom",
    "margin_start",
    "margin_end",
    "inset_top",
    "inset_bottom",
    "inset_start",
    "inset_end",
    "absolute",
    "sticky",
    "shown",
];

/// Placement keys once written under another name, each paired with the one name it has now: refused on a call, so a caller still writing one is told the name rather than handed to a prop.
const FORMER_PLACEMENT_KEYS: &[(&str, &str)] = &[
    ("flex_basis", "basis"),
    ("aspect_ratio", "aspect"),
    ("self", "align_self"),
];

/// The placement key to write where `key` is a name one once had, or `None` when it never was.
pub fn former_placement_key(key: &str) -> Option<&'static str> {
    FORMER_PLACEMENT_KEYS
        .iter()
        .find(|(former, _)| *former == key)
        .map(|(_, now)| *now)
}

/// What `key:` on a component call does in place of setting a prop, where the call keeps `key` for itself.
pub fn kept_by_the_call(key: &str) -> Option<&'static str> {
    match key {
        A11Y_LABEL => Some("names the item the component returns for assistive technology"),
        LANG => Some("says the language of the item the component returns"),
        A11Y => Some("says whether assistive technology skips the item the component returns"),
        ROLE => Some("says what the item the component returns is"),
        AUTOFOCUS => Some(
            "lands the keyboard on the item the component returns as a layer around it opens, or with `fallback` starts it there where nothing is marked `autofocus`",
        ),
        TRACK_NODE_ID => Some("writes the node of the item the component returns into a signal"),
        SLOT => {
            Some("hands a child of the call through the `Children` or `Template` prop it names")
        }
        HANDED => Some("says whether a child of the call is handed to the component at all"),
        WITH => Some(
            "names the value a child of the call is built from, handed through a `Template` prop",
        ),
        FORMER_LANG => Some("is refused, as the former spelling of `lang:`"),
        key if PLACEMENT_KEYS.contains(&key) => {
            Some("places the item the component returns, laid over the style it declares")
        }
        key if former_placement_key(key).is_some() => {
            Some("is refused, as the former spelling of a key that places the item")
        }
        key if STATE_STYLE_KEYS.contains(&key) => Some(
            "is refused, since it paints a state of a `box` and a component's states are its own",
        ),
        _ => None,
    }
}

#[cfg(test)]
#[path = "call_keys.test.rs"]
mod tests;

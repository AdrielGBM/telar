[logic]
use std::rc::Rc;

use crate::Picture;
use crate::controls::toggle_group::toggle_group::ToggleGroupContext;
use telar::{Binding, ControlSize, Handler, Variant, use_membership};

/// One item of a [`toggle_group`](crate::toggle_group): a [`button`](crate::button) standing for `value`, pressed while the group holds it. Built outside a group of its value's type, it is a toggle button that keeps its own state.
///
/// Drawn as a button is, in the group's size, and in the group's tone and variant unless it says its own: its label as words, or what its `icon` or its children are in their place, the label then shown in a tooltip and still its name. A row of swatches is items whose children are discs of their colors.
pub struct Props<T: Clone + PartialEq + 'static> {
    /// The value the item stands for, which the group holds while it is pressed.
    pub value: T,
    /// What the item is called: the words drawn on it, or with an `icon` or children the words its tooltip shows, and always its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn in place of the label, as a [`button`](crate::button)'s `icon` is.
    #[props(some, into, default, excludes(children))]
    pub icon: Option<Picture>,
    /// What sits before the label, in the label's ink.
    #[props(default)]
    pub leading: Children,
    /// What sits after the label, in the label's ink.
    #[props(default)]
    pub trailing: Children,
    /// Its own tone, in place of the group's.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// Its own variant, in place of the group's.
    #[props(some, default)]
    pub variant: Option<Variant>,
    /// Whether it cannot be pressed now, besides while its group cannot: drawn muted, and passed over by the arrows.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of its surface, as a [`button`](crate::button)'s `style` does, in place of the group's `item_style`.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// Drawn in place of the label, centered where an icon stands: a disc of the color a swatch offers.
    #[props(default)]
    pub children: Children,
}

let icon = match props.children.is_handed() {
    true => Some(Picture::drawn(props.children.clone())),
    false => props.icon.clone(),
};
let group = use_membership::<ToggleGroupContext<T>>();
if let Some(group) = &group {
    group.join(&props.value);
}
let size = group
    .as_ref()
    .map_or(ControlSize::default(), |group| group.0.size);
let tone = props
    .tone
    .clone()
    .or_else(|| group.as_ref().map(|group| group.0.tone.clone()))
    .unwrap_or_default();
let variant = props
    .variant
    .or_else(|| group.as_ref().map(|group| group.0.variant))
    .unwrap_or_default();
let selected: Binding<bool> = match &group {
    Some(group) => group.binding(props.value.clone()),
    None => signal(false).into(),
};
let on_toggle = group.as_ref().and_then(|group| {
    let on_toggle = group.0.on_toggle.clone()?;
    let value = props.value.clone();
    Some(Handler::from(move |on: bool| {
        on_toggle.run(value.clone(), on)
    }))
});
let disabled = {
    let (own, unavailable) = (
        props.disabled.clone(),
        group.as_ref().map(|group| Rc::clone(&group.0.disabled)),
    );
    move || {
        own.get()
            || unavailable
                .as_ref()
                .is_some_and(|unavailable| unavailable())
    }
};

[view]
button label:(props.label.clone()) icon:icon leading:(props.leading.clone()) trailing:(props.trailing.clone())
        size:size tone:tone variant:variant selected:selected on_toggle:on_toggle disabled:(disabled())
        style:(props.style.clone().or_else(|| group.as_ref().and_then(|group| group.0.item_style.clone())))

[logic]
use crate::layout::sidebar::context::SidebarContext;
use crate::shared::trigger::TriggerContext;
use crate::shared::{IconContent, Mark};
use crate::strings;
use crate::{ButtonProps, button};
use telar::{ConsumedKeys, ControlSize, KeySequence, LayoutStyle, Region, Side, Tone, Variant};

/// The button that opens and folds a [`sidebar`](crate::sidebar): beside the page, or in its drawer on a narrow surface, where it is what opens it. It stands anywhere on the same surface, in the sidebar's own header or in a bar over the page, and takes the [`SidebarContext`] of the sidebar it works.
///
/// It draws a panel at the sidebar's side of the page, turned round where the surface reads from the right, and shows its name and the sidebar's shortcut in a tooltip. A reader hears a button named by its `label`, expanded while the sidebar is open and pointing at its panel. While its sidebar does not fold and stands beside the page, there is nothing for it to do, and it draws nothing.
pub struct Props {
    /// The sidebar it opens and folds.
    pub sidebar: SidebarContext,
    /// What a reader calls it, and its tooltip says. `None` (the default) uses the localized `telar_components.toggle_sidebar` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// What it draws, the whole of its face as any button's `icon` is, so it is replaced rather than left out: content of the caller's ([`IconContent::drawn`]) reads whether the sidebar is open from [`SidebarContext::is_open`]. `None` (the default) is [`Mark::PanelStart`], or [`Mark::PanelEnd`] for a sidebar at the end.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// The keys its tooltip shows. `None` (the default) shows the sidebar's own shortcut; an application that binds the sidebar to keys of its own names them here.
    #[props(some, into, default)]
    pub shortcut: Option<KeySequence>,
    /// How large it is drawn, as [`ControlSize`] works it out.
    #[props(default)]
    pub size: ControlSize,
    /// How it carries its color, as a [`button`](crate::button)'s does.
    pub variant: Variant = Variant::Ghost,
}

let sidebar = props.sidebar;
let opener = TriggerContext::panel(
    Reactive::of(move || sidebar.is_open()),
    move || sidebar.toggle(),
    |_| false,
    || ConsumedKeys::ACTIVATION,
    Reactive::default(),
);
let controls = opener.controls();
let claimed = opener.claimed();
effect(move || {
    let panel = sidebar.panel.get();
    controls.set_if_changed(panel);
});
effect(move || {
    let trigger = claimed.get();
    sidebar.trigger.set_if_changed(trigger);
});
let label = props.label.clone();
let name = Reactive::of(move || match &label {
    Some(label) => label.get(),
    None => strings::text(strings::TOGGLE_SIDEBAR),
});
let (icon, shortcut, size, variant) = (
    props.icon.clone(),
    props.shortcut.clone(),
    props.size,
    props.variant,
);
let face = Children::one(move || {
    let (name, icon) = (name.clone(), icon.clone());
    let shortcut = shortcut.clone();
    let drawn = Region::new(
        LayoutStyle::row(),
        move || {
            let own = sidebar.shortcut.get().map(KeySequence::from);
            (sidebar.side.get(), shortcut.clone().or(own))
        },
        move |(side, shortcut)| {
            let own = match side {
                Side::End => Mark::PanelEnd,
                _ => Mark::PanelStart,
            };
            button(
                ButtonProps::props()
                    .label(name.clone())
                    .icon(icon.clone().unwrap_or_else(|| own.into()))
                    .maybe_shortcut(shortcut)
                    .size(size)
                    .variant(variant)
                    .tone(Tone::Ink)
                    .build(),
            )
        },
    )?;
    Ok(telar::box_item(drawn))
});

[view]
row shrink:0 shown:(sidebar.folds())
    children face member_of:opener

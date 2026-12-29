[logic]
use crate::layout::sidebar::context::{SidebarContext, ToggleSidebar};
use crate::shared::trigger::TriggerContext;
use crate::shared::{IconContent, Mark};
use crate::strings;
use crate::{ButtonProps, button};
use telar::{AnyCommand, ConsumedKeys, ControlSize, LayoutStyle, Region, Side, Tone, Variant};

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
    /// The command a press runs, whose keys its tooltip shows, for an application that opens and folds the sidebar with one of its own. `None` (the default) is the sidebar's, which its `shortcut` runs.
    #[props(some, into, default)]
    pub command: Option<AnyCommand>,
    /// How large it is drawn, as [`ControlSize`] works it out.
    #[props(default)]
    pub size: ControlSize,
    /// How it carries its color, as a [`button`](crate::button)'s does.
    pub variant: Variant = Variant::Ghost,
}

let sidebar = props.sidebar;
let opener = TriggerContext::panel(
    Reactive::of(move || sidebar.is_open()),
    || {},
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
let label = props.label;
let name = Reactive::of(move || match &label {
    Some(label) => label.get(),
    None => strings::text(strings::TOGGLE_SIDEBAR),
});
let (icon, command, size, variant) = (
    props.icon.clone(),
    props.command.clone(),
    props.size,
    props.variant,
);
let face = Children::one(move || {
    let (icon, command) = (icon.clone(), command.clone());
    let drawn = Region::new(
        LayoutStyle::row(),
        move || {
            let own = || ToggleSidebar::of(sidebar).into();
            let command = command.clone().unwrap_or_else(own);
            (sidebar.side.get(), command.keys(), command)
        },
        move |(side, _, command)| {
            let own = match side {
                Side::End => Mark::PanelEnd,
                _ => Mark::PanelStart,
            };
            button(
                ButtonProps::props()
                    .label(name)
                    .icon(icon.clone().unwrap_or_else(|| own.into()))
                    .command(command)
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

//! The inspection panels the overlay and the workshop both mount over an [`Inspection`]: the component inspector with its box model, the accessibility tree with what the checks found, the toggles for the outline and the measure, and the marks they draw over what is inspected.
//!
//! Each is built in the workbench theme from `telar-components` widgets and reads nothing but the [`Inspection`] it is given, so a host places them wherever its chrome has room.

mod accessibility;
mod inspector;
mod marks;
mod tree_menu;

pub use accessibility::accessibility_panel;
pub use inspector::inspector_panel;
pub use marks::inspection_marks;

pub(crate) use accessibility::{READER_ROW, VIOLATIONS_ROW};

use std::hash::Hash;

use telar::{
    AlignItems, Container, LayoutError, LayoutItem, LayoutStyle, Reactive, RwSignal, box_item,
    fragment, on_cleanup,
};
use telar_components::{SwitchProps, switch};

use crate::inspect::Inspection;
use crate::strings::{self, MEASURE, OUTLINE};
use crate::workbench::WORKBENCH_GRID;

/// The switches for the marks drawn over what is inspected: every component's box, and the selected one's size and distances.
pub fn inspection_toggles(inspection: Inspection) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let switches = vec![
        labeled_switch(inspection.outline, OUTLINE)?,
        labeled_switch(inspection.measure, MEASURE)?,
    ];
    Ok(box_item(Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .gap(WORKBENCH_GRID * 2.0),
        switches,
    )?))
}

fn labeled_switch(
    on: RwSignal<bool>,
    label: &'static str,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    switch(
        SwitchProps::props()
            .selected(on)
            .label(Reactive::of(move || strings::text(label)))
            .build(),
    )
}

/// Counts a panel in `mounted` for as long as the scope building it lives.
fn count_mounted(mounted: RwSignal<u32>) {
    mounted.update(|count| *count += 1);
    on_cleanup(move || mounted.update(|count| *count = count.saturating_sub(1)));
}

/// A layer mounted only while `shown` says so, positioned by `style`: see [`layer`].
pub(crate) fn mounted_while(
    style: LayoutStyle,
    shown: impl Fn() -> bool + 'static,
    build: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    layer(
        style,
        move || if shown() { vec![()] } else { Vec::new() },
        |_: &()| (),
        move |()| build(),
    )
}

/// A box positioned by `style` holding what `build` makes of each item `source` reads, rebuilt as `key` changes, which lets the pointer through wherever what it holds does not take it: an empty layer, or the room around what one holds, leaves a press to what lies beneath.
pub(crate) fn layer<Item: 'static, Key: Hash + 'static>(
    style: LayoutStyle,
    source: impl Fn() -> Vec<Item> + 'static,
    key: impl Fn(&Item) -> Key + 'static,
    build: impl Fn(Item) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let held = fragment(source, key, build, 0.0);
    Ok(box_item(
        Container::from_slots(style, vec![held])?.input_transparent(),
    ))
}

/// A number as a measurement reads: whole where it is whole, one decimal where it is not.
pub(crate) fn number(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

#[cfg(test)]
#[path = "panels.test.rs"]
mod tests;

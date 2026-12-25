//! [`marker`]: a component written in Rust that draws an icon it names from Rust, so the fixture bakes and ships an icon no `.rsx` writes.

use telar::{LayoutError, LayoutItem};
use telar_icons::{IconProps, icon};

/// A small square mark.
pub fn marker() -> Result<Box<dyn LayoutItem>, LayoutError> {
    icon(
        IconProps::props()
            .name(telar_icons::icon!("fixture:square"))
            .icon_size(16.0)
            .build(),
    )
}

#[cfg(test)]
#[path = "marker.test.rs"]
mod tests;

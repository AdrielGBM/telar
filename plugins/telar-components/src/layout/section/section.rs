//! [`section`]: a titled block that groups the content nested inside it.

use telar::{Children, Container, LayoutError, LayoutItem, LayoutStyle, Props, Reactive, box_item};

use crate::layout::heading::heading::{HeadingProps, heading};
use crate::shared;
use telar::ControlSize;

/// A titled column: a `heading` above its `children` in a small-gap `flex_column`. High-level sugar; lives in `telar-components`, not the kernel.
#[derive(Props)]
pub struct SectionProps {
    /// The section's heading, over its content.
    #[props(into, default)]
    pub title: Reactive<String>,
    /// Where the title sits in the page's outline: 1 for the page's own title, down to 6; a number outside is the nearest of the two.
    #[props(default = 2, control = range(1, 6))]
    pub heading_level: u8,
    /// The content under the title.
    #[props(default)]
    pub children: Children,
}

/// A titled block grouping the content nested inside it.
pub fn section(props: SectionProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let SectionProps {
        title,
        heading_level,
        children,
    } = props;
    let content = children.build()?;
    let mut column_items: Vec<Box<dyn LayoutItem>> = vec![heading(
        HeadingProps::props()
            .text(title)
            .level(heading_level)
            .build(),
    )?];
    column_items.extend(content);
    let column = || LayoutStyle::column().gap(shared::gap_md(ControlSize::Regular));
    let col = Container::new(column(), column_items)?.styled_by(column);
    Ok(box_item(col))
}

#[cfg(test)]
#[path = "section.test.rs"]
mod tests;

//! What a row of a list draws beside its label, and every row shaped like one draws alike: the column what sits before the label stands in, and the detail after it.

use telar::{
    AlignItems, Children, Container, ControlSize, JustifyContent, LayoutError, LayoutItem,
    LayoutStyle, Reactive, Text, TextWrap, box_item,
};

use crate::shared;

/// What [`row_leading`] draws.
#[derive(telar::Props)]
pub(crate) struct RowLeadingProps {
    /// Whether the column stands, holding what sits before the label or kept empty so the label lines up with the labels of rows that have something there.
    #[props(into)]
    pub kept: Reactive<bool>,
    /// The size of the row: the column is at least an icon of it wide.
    #[props(default)]
    pub size: ControlSize,
    /// What sits before the label: an icon, a spinner.
    #[props(default)]
    pub children: Children,
}

/// The column before a row's label, at least an icon wide and centered on what it holds, standing while `kept` reads true.
pub(crate) fn row_leading(props: RowLeadingProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let RowLeadingProps {
        kept,
        size,
        children,
    } = props;
    let column = move || {
        LayoutStyle::row()
            .min_width(shared::icon_size(size))
            .shown(kept.get())
            .flex_shrink(0.0)
            .align_items(AlignItems::CENTER)
            .justify_content(JustifyContent::CENTER)
    };
    let column = Container::new(column(), children.build()?)?.styled_by(column);
    Ok(box_item(column))
}

/// What [`row_detail`] draws.
#[derive(telar::Props)]
pub(crate) struct RowDetailProps {
    /// The words: a count, a duration, the value a setting holds.
    #[props(into)]
    pub text: Reactive<String>,
    /// The size of the row it is drawn in.
    #[props(default)]
    pub size: ControlSize,
}

/// A row's detail after its label: quiet, at a caption's share of the row's text, on one line and never cut, so the label gives up its room first.
pub(crate) fn row_detail(props: RowDetailProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let RowDetailProps { text, size } = props;
    let detail = Text::declaring(
        move || text.get(),
        LayoutStyle::new().flex_shrink(0.0),
        move |t| shared::quiet(size, t, shared::CAPTION_RATIO).with_text_wrap(TextWrap::NoWrap),
    )?;
    Ok(box_item(detail))
}

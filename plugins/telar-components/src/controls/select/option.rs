use telar::{
    Children, Container, ControlSize, LayoutError, LayoutItem, LayoutStyle, Props, Reactive, Tone,
    box_item, use_membership,
};

use crate::controls::select::select::{Pass, SelectContext};
use crate::layout::list::list::{ItemProps, claimed_item};

/// One choice of a [`select`](crate::select), standing for `value`.
#[derive(Props)]
pub struct OptionProps<T: Clone + PartialEq + 'static> {
    /// The value the option stands for, which the select holds once it is chosen.
    pub value: T,
    /// What the option is called: its row's words, what the select shows once it holds the option's value, and what a reader hears as the select's value then.
    #[props(into)]
    pub label: Reactive<String>,
    /// Other words a select's search field finds the option by, which its label does not say. Never shown.
    #[props(into, default)]
    pub keywords: Reactive<Vec<String>>,
    /// Quiet text at the end of its row: a size, a detail that tells it from the others.
    #[props(some, into, default)]
    pub hint: Option<Reactive<String>>,
    /// Whether it cannot be chosen now: its row is drawn muted, and the keyboard and a tap pass over it.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// What its row's color says: its label, its icon and the washes behind it drawn in a named tone or a color of the caller's. `None` (the default) is the list's own ink and the select's `tone`.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// What sits before the label in its row, in its ink: an `icon`. Every row of the list keeps the column it stands in once one row has something there, so the labels line up.
    #[props(default)]
    pub leading: Children,
}

/// One choice of a [`select`](crate::select): a row of the list the select opens, standing for `value`, drawn at the select's size and chosen by a tap or from the keyboard as the select says. Its select is the nearest one whose value is a `T`; written outside any, it is a plain row of the list it is in.
pub fn option<T: Clone + PartialEq + 'static>(
    props: OptionProps<T>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let OptionProps {
        value,
        label,
        keywords,
        hint,
        disabled,
        tone,
        leading,
    } = props;
    let select = use_membership::<SelectContext<T>>();
    if let Some(select) = select
        .as_ref()
        .filter(|select| select.pass == Pass::Written)
    {
        select.write(value, label);
        return Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?));
    }
    let size = select
        .as_ref()
        .map_or(ControlSize::default(), SelectContext::size);
    let (row, index) = claimed_item(
        ItemProps::props()
            .label(label)
            .keywords(keywords)
            .size(size)
            .disabled(disabled)
            .maybe_tone(tone)
            .leading(leading)
            .maybe_hint(hint)
            .build(),
    )?;
    if let (Some(select), Some(index)) = (select, index) {
        select.list(index, value);
    }
    Ok(row)
}

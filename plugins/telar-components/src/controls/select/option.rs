use telar::{Children, LayoutError, LayoutItem, Props, Reactive, Tone};

use crate::layout::list::list::outside_host;
use crate::shared::rows::RowKey;

/// One choice of a [`select`](crate::select), standing for `value`.
#[derive(Props)]
pub struct OptionProps<T: RowKey> {
    /// The value the option stands for, which the select holds once it is chosen, and what names the option among the select's choices.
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

/// One choice of a [`select`](crate::select) whose value is a `T`, written in its markup: the select lists it from its props, shows its label while it holds its value, and draws it as a row of the list it opens, at the select's size, so it is never built where it is written, and building it anywhere else is refused.
pub fn option<T: RowKey>(_: OptionProps<T>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Err(outside_host("option"))
}

//! [`LabelColumn`]: the column the labels beside their controls stand in, in one [`field_group`](crate::field_group) or in every group handed the same one.

use telar::{Reactive, RwSignal, on_cleanup, signal};

/// The column the labels beside their controls stand in: each takes the width of the widest, so the controls start at the same place.
///
/// A [`field_group`](crate::field_group) lines up its own members in one of its own. A page of several groups hands them all the same one, as `label_column:column`, and the controls of the whole page start together, whatever forms, headings or cards stand between the groups, as long as the groups themselves start at one edge:
///
/// ```text
/// [logic]
/// let column = LabelColumn::new();
///
/// [view]
/// field_group label:"Canvas" label_column:column
///     number_input label:"Grid size" label_placement:(LabelPlacement::Beside) value:grid
/// field_group label:"Export" label_column:column
///     switch label:"Embed the color profile" label_placement:(LabelPlacement::Beside) selected:profile
/// ```
///
/// A copy is the same column.
#[derive(Clone, Copy)]
pub struct LabelColumn {
    labels: RwSignal<Labels>,
}

#[derive(Clone, Default)]
struct Labels {
    said: usize,
    widths: Vec<(usize, Reactive<f32>)>,
}

impl Default for LabelColumn {
    fn default() -> Self {
        Self::new()
    }
}

impl LabelColumn {
    /// A column with no label in it yet, kept while the component that makes it is.
    pub fn new() -> Self {
        Self {
            labels: signal(Labels::default()),
        }
    }

    /// Says the width a label takes on its own, read as it changes. Withdrawn when what is being built is cleaned up.
    pub(crate) fn lines_up(&self, width: impl Fn() -> f32 + 'static) {
        let labels = self.labels;
        let id = labels.peek_with(|labels| labels.said);
        labels.update(|labels| {
            labels.said += 1;
            labels.widths.push((id, Reactive::of(width)));
        });
        on_cleanup(move || labels.update(|labels| labels.widths.retain(|(at, _)| *at != id)));
    }

    /// The width every label in the column takes: the widest of them on its own.
    pub(crate) fn width(&self) -> f32 {
        self.labels.with(|labels| {
            labels
                .widths
                .iter()
                .map(|(_, width)| width.get())
                .fold(0.0, f32::max)
        })
    }
}

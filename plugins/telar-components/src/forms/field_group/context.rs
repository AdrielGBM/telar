//! [`FieldGroupContext`]: the membership a [`field_group`](crate::field_group) gives the controls it holds, which each reads through a [`FieldMember`](crate::FieldMember), and a group inside it reads to know how deep it stands.

use std::cell::Cell;
use std::rc::Rc;

use telar::{Membership, Reactive, RwSignal, on_cleanup, signal};

use crate::forms::form::context::HeldValues;

/// The membership a [`field_group`](crate::field_group) gives the controls it holds, which each reads through a [`FieldMember`](crate::FieldMember) as it builds.
///
/// A member is disabled while the group is, in addition to while it is itself: it takes no press, is skipped by Tab, is announced as disabled and draws muted, as its own `disabled` makes it. A group inside a member of another group is disabled while either is, and stands one [`depth`](Self::depth) further in. What describes the group, its description and its errors, is said of the group itself; a member inside a [`field`](crate::field) of its own is described by that field. A member whose label stands beside it takes the width of the widest such label in the group, so the controls line up.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from a member holds no members of the group.
#[derive(Clone, Membership)]
pub struct FieldGroupContext {
    disabled: Reactive<bool>,
    around: Option<Rc<FieldGroupContext>>,
    held: HeldValues,
    depth: usize,
    labels: RwSignal<Vec<(usize, Reactive<f32>)>>,
    next_label: Rc<Cell<usize>>,
}

impl FieldGroupContext {
    /// The membership for a group disabled while `disabled` reads true, inside `around`, the group the new one is a member of, if any, which disables it too and which it stands one depth inside.
    pub fn new(disabled: Reactive<bool>, around: Option<FieldGroupContext>) -> Self {
        let depth = around.as_ref().map_or(0, |around| around.depth + 1);
        Self {
            disabled,
            around: around.map(Rc::new),
            held: HeldValues::new(),
            depth,
            labels: signal(Vec::new()),
            next_label: Rc::default(),
        }
    }

    /// Whether the group disables its members now.
    pub(crate) fn disabled(&self) -> bool {
        self.disabled.get() || self.around.as_ref().is_some_and(|around| around.disabled())
    }

    /// What the members of the group hold, those of the groups inside it included, each told by the member as it is built.
    pub(crate) fn held(&self) -> &HeldValues {
        &self.held
    }

    /// The group, and every group it stands inside, from the nearest.
    pub(crate) fn and_around(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |group| group.around.as_deref())
    }

    /// How many groups the group stands inside: `0` for one inside no other, `1` for one that is a member of such a group, and so on.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Says the width a member's label beside its control takes on its own, read as it changes, so the controls of the group stand in one column: each such label takes [`label_column`](Self::label_column). Said by a member being built, and withdrawn when it is cleaned up.
    pub(crate) fn lines_up_label(&self, width: impl Fn() -> f32 + 'static) {
        let id = self.next_label.get();
        self.next_label.set(id + 1);
        self.labels
            .update(|labels| labels.push((id, Reactive::of(width))));
        let labels = self.labels;
        on_cleanup(move || labels.update(|labels| labels.retain(|(at, _)| *at != id)));
    }

    /// The width every label beside its control in the group takes: the widest of them on its own.
    pub(crate) fn label_column(&self) -> f32 {
        self.labels.with(|labels| {
            labels
                .iter()
                .map(|(_, width)| width.get())
                .fold(0.0, f32::max)
        })
    }
}

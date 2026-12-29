//! [`FieldGroupContext`]: the membership a [`field_group`](crate::field_group) gives the controls it holds, which each reads through a [`FieldMember`](crate::FieldMember), and a group inside it reads to know how deep it stands.

use telar::{Membership, OwnerCell, Reactive};

use crate::forms::field_group::label_column::LabelColumn;
use crate::forms::form::context::HeldValues;

/// The membership a [`field_group`](crate::field_group) gives the controls it holds, which each reads through a [`FieldMember`](crate::FieldMember) as it builds.
///
/// A member is disabled while the group is, in addition to while it is itself: it takes no press, is skipped by Tab, is announced as disabled and draws muted, as its own `disabled` makes it. A group inside a member of another group is disabled while either is, and stands one [`depth`](Self::depth) further in. What describes the group, its description and its errors, is said of the group itself; a member inside a [`field`](crate::field) of its own is described by that field. A member whose label stands beside it takes the width of the widest such label in the group's [`LabelColumn`], so the controls line up.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from a member holds no members of the group.
#[derive(Clone, Copy, Membership)]
pub struct FieldGroupContext {
    disabled: Reactive<bool>,
    around: Option<OwnerCell<FieldGroupContext>>,
    held: HeldValues,
    depth: usize,
    labels: LabelColumn,
}

impl FieldGroupContext {
    /// The membership for a group disabled while `disabled` reads true, inside `around`, the group the new one is a member of, if any, which disables it too and which it stands one depth inside.
    pub fn new(disabled: Reactive<bool>, around: Option<FieldGroupContext>) -> Self {
        let depth = around.as_ref().map_or(0, |around| around.depth + 1);
        Self {
            disabled,
            around: around.map(OwnerCell::new),
            held: HeldValues::new(),
            depth,
            labels: LabelColumn::new(),
        }
    }

    /// The same group with the labels beside its members' controls in `labels`, a column other groups may share, in place of one of its own.
    pub fn with_label_column(self, labels: LabelColumn) -> Self {
        Self { labels, ..self }
    }

    /// Whether the group disables its members now.
    pub(crate) fn disabled(&self) -> bool {
        self.disabled.get() || self.around.is_some_and(|around| around.get().disabled())
    }

    /// What the members of the group hold, those of the groups inside it included, each told by the member as it is built.
    pub(crate) fn held(&self) -> HeldValues {
        self.held
    }

    /// The group, and every group it stands inside, from the nearest.
    pub(crate) fn and_around(&self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(*self), |group| group.around.map(|around| around.get()))
    }

    /// How many groups the group stands inside: `0` for one inside no other, `1` for one that is a member of such a group, and so on.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// The column the labels beside its members' controls stand in, the group's own or the one it was handed.
    pub(crate) fn labels(&self) -> LabelColumn {
        self.labels
    }
}

//! [`FieldGroupContext`]: the membership a [`field_group`](crate::field_group) gives the controls it holds, through which each reads whether the group disables it, and a group inside it how deep it stands.

use telar::{Membership, Reactive};

/// The membership a [`field_group`](crate::field_group) gives the controls it holds, which each finds with [`use_membership`](telar::use_membership) as it builds.
///
/// A member is disabled while the group is, in addition to while it is itself: it takes no press, is skipped by Tab, is announced as disabled and draws muted, as its own `disabled` makes it. A group inside a member of another group is disabled while either is, and stands one [`depth`](Self::depth) further in. What describes the group, its description and its errors, is said of the group itself; a member inside a [`field`](crate::field) of its own is described by that field.
///
/// Content shown in an overlay is built where no membership is in force, so a menu opened from a member holds no members of the group.
#[derive(Clone)]
pub struct FieldGroupContext {
    disabled: Reactive<bool>,
    depth: usize,
}

impl Membership for FieldGroupContext {}

impl FieldGroupContext {
    /// The membership for a group disabled while `disabled` reads true, inside `around`, the group the new one is a member of, if any, which disables it too and which it stands one depth inside.
    pub fn new(disabled: Reactive<bool>, around: Option<FieldGroupContext>) -> Self {
        let depth = around.as_ref().map_or(0, |around| around.depth + 1);
        Self {
            disabled: Reactive::of(move || {
                disabled.get() || around.as_ref().is_some_and(FieldGroupContext::disabled)
            }),
            depth,
        }
    }

    /// Whether the group disables its members now.
    pub fn disabled(&self) -> bool {
        self.disabled.get()
    }

    /// How many groups the group stands inside: `0` for one inside no other, `1` for one that is a member of such a group, and so on.
    pub fn depth(&self) -> usize {
        self.depth
    }
}

//! Where the bar's command menu stands for the width of the window it is in.

use telar::{Memo, breakpoint};

/// The widest the bar's start group gets, its sidebar opener included, and the widest its end group gets, the window's own controls included, with the bar's padding.
const START_GROUP: f32 = 260.0;
const END_GROUP: f32 = 220.0;
/// The narrowest the command menu's field is worth drawing at: narrower, it cannot show a project's name beside its icon.
pub(crate) const FIND_FIELD_COMFORT: f32 = 200.0;
const BAR_GAP: f32 = 16.0;
/// The narrowest window whose bar keeps the command menu's field centered between its groups, each holding a share as wide as the wider group needs.
pub(crate) const FIND_FIELD_FROM: f32 =
    2.0 * START_GROUP.max(END_GROUP) + 2.0 * BAR_GAP + FIND_FIELD_COMFORT;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FindPlacement {
    /// The command menu's trigger is a field in the middle of the bar.
    Field,
    /// The bar has no room for a field, so the trigger is an icon button among the end group's.
    Button,
}

impl FindPlacement {
    /// The placement for the width of the surface this is called on, re-chosen as that width crosses [`FIND_FIELD_FROM`]. A surface given no size yet is given the field, as a wide one.
    pub(crate) fn follow() -> Memo<Self> {
        breakpoint(Self::Field)
            .at(f32::MIN_POSITIVE, Self::Button)
            .at(FIND_FIELD_FROM, Self::Field)
            .follow()
    }
}

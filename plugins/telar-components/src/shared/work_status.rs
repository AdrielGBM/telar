//! [`WorkStatus`]: how a piece of work stands, and how what is drawn for it looks for each.

use telar::Color;

use crate::shared;

/// How the work a component stands for stands: done, under way, waiting its turn, or failed. An [`activity_item`](crate::activity_item) and a [`card`](crate::card) take it as their `status`.
///
/// Its looks are never its meaning alone: a running item's words shimmer, a failed one's are in the theme's error color and a waiting one's are muted, so its words say it too ("Running tests…", "Failed to run tests", "Waiting for review").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum WorkStatus {
    /// Done, or no work at all: drawn as it is.
    #[default]
    Done,
    /// Under way: its words shimmer as the theme's loading placeholders move, held still where motion is reduced.
    Running,
    /// Waiting its turn: muted.
    Pending,
    /// Failed: in the theme's error color.
    Failed,
}

impl WorkStatus {
    /// Whether the work is under way now.
    pub(crate) fn is_running(self) -> bool {
        self == Self::Running
    }

    /// The ink what is drawn for the work takes, where `around` is the ink of the place it sits in.
    pub(crate) fn ink(self, around: Color) -> Color {
        match self {
            Self::Done | Self::Running => around,
            Self::Pending => shared::muted(),
            Self::Failed => shared::error_ink(),
        }
    }
}

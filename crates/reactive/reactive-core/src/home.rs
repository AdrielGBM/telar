//! [`Home`]: where a callback kept for later was handed over, and so where it runs.

use crate::runtime::{SurfaceHandle, current_surface, enter_surface, is_surface_disposed};

/// The world a callback was handed over in, for running it there whichever one is active when its turn comes.
#[derive(Clone, Copy)]
pub(crate) struct Home {
    pub(crate) surface: Option<SurfaceHandle>,
}

impl Home {
    pub(crate) fn here() -> Self {
        Self {
            surface: current_surface(),
        }
    }

    pub(crate) fn is_gone(self) -> bool {
        is_surface_disposed(self.surface)
    }

    pub(crate) fn run<R>(self, f: impl FnOnce() -> R) -> R {
        enter_surface(self.surface, f)
    }
}

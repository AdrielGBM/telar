//! [`Home`]: where a callback kept for later was handed over, and so where it runs.

use crate::runtime::{
    OwnerId, SurfaceHandle, current_surface, enter_surface, is_surface_disposed, owner_in_force,
    under_owner,
};

/// The world and the owner a callback was handed over in, for running it there whichever ones are active when its turn comes.
#[derive(Clone, Copy)]
pub(crate) struct Home {
    pub(crate) surface: Option<SurfaceHandle>,
    pub(crate) owner: Option<OwnerId>,
}

impl Home {
    pub(crate) fn here() -> Self {
        Self {
            surface: current_surface(),
            owner: owner_in_force(),
        }
    }

    pub(crate) fn is_gone(self) -> bool {
        is_surface_disposed(self.surface)
    }

    /// Runs `f` in the surface and under the owner, or under the surface's root once the owner is gone.
    pub(crate) fn run<R>(self, f: impl FnOnce() -> R) -> R {
        enter_surface(self.surface, || under_owner(self.owner, f))
    }
}

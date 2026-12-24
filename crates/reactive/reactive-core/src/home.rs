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

    /// Runs `f` in the surface, or in the ambient world once that is gone, and under the owner, or under the root of the world it runs in once that is gone or for one detached.
    pub(crate) fn run<R>(self, f: impl FnOnce() -> R) -> R {
        let surface = self.surface.filter(|_| !is_surface_disposed(self.surface));
        enter_surface(surface, || under_owner(self.owner, f))
    }
}

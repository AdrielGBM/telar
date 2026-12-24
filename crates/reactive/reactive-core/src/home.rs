//! [`Home`]: where a callback kept for later was handed over, and so where it runs.

use crate::runtime::{
    OwnerId, SurfaceHandle, enter_surface, home_in_force, is_surface_disposed, under_owner,
};

/// The owner a callback was handed over in and the world that owner stands in, for running it there whichever ones are active when its turn comes.
#[derive(Clone, Copy)]
pub(crate) struct Home {
    pub(crate) surface: Option<SurfaceHandle>,
    pub(crate) owner: Option<OwnerId>,
}

impl Home {
    pub(crate) fn here() -> Self {
        let (surface, owner) = home_in_force();
        Self { surface, owner }
    }

    /// Runs `f` in the surface, or in the ambient world once that is gone, and under the owner, or under the root of the world it runs in once that is gone or for one detached.
    pub(crate) fn run<R>(self, f: impl FnOnce() -> R) -> R {
        let surface = self.surface.filter(|_| !is_surface_disposed(self.surface));
        enter_surface(surface, || under_owner(self.owner, f))
    }
}

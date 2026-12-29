//! [`Home`]: where a callback kept for later was handed over, and so where it runs.

use crate::clock::is_within;
use crate::runtime::{
    OwnerId, SurfaceHandle, enter_surface, home_in_force, is_surface_disposed, under_owner,
};

/// The owner a callback was handed over in and the world that owner stands in, for running it there whichever ones are active when its turn comes.
#[derive(Clone, Copy)]
pub struct Home {
    pub(crate) surface: Option<SurfaceHandle>,
    pub(crate) owner: Option<OwnerId>,
}

impl Home {
    /// The home anything handed over right now has: the owner in force and its own surface, whichever one is active, or for what is [`detached`](crate::detached) no owner and the active surface.
    pub fn here() -> Self {
        let (surface, owner) = home_in_force();
        Self { surface, owner }
    }

    /// Runs `f` in the surface, or in the ambient world once that is gone, and under the owner, or under the root of the world it runs in once that is gone or for one detached.
    pub fn run<R>(self, f: impl FnOnce() -> R) -> R {
        let surface = self.surface.filter(|_| !is_surface_disposed(self.surface));
        enter_surface(surface, || under_owner(self.owner, f))
    }

    /// Whether the surface is `outer` or one inside it, at any depth.
    pub fn is_within(self, outer: SurfaceHandle) -> bool {
        is_within(self.surface, outer)
    }
}

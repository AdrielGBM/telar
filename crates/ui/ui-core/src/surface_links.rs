//! Where the links followed on a surface go: out of it, as an app's do, or to a [`LinkCatcher`] the surface was handed, as a preview's canvas does.
//!
//! Per surface, as its URI schemes are, and stated by whatever makes the surface: a canvas takes [`SurfaceEnv::links`](crate::SurfaceEnv::links), and a nested canvas never takes the setting of the surface it is drawn in.

use std::fmt;
use std::rc::Rc;

use platform_core::{Destination, LinkOpening};
use renderer_core::SurfaceLinks;

/// What following a link on a surface does.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum LinkFollowing {
    /// The link leaves the surface: a route is pushed onto the app's history, an anchor revealed and added to it, a locale switched, an external URI handed to the system.
    #[default]
    Out,
    /// The link stays on the surface: each one followed is handed to the catcher, and nothing is pushed, switched or opened. An anchor a box on the same surface answers to is still revealed there.
    Caught(LinkCatcher),
}

impl LinkFollowing {
    /// Where the links go, as the surface's frame says it.
    pub(crate) fn marked(&self) -> SurfaceLinks {
        match self {
            Self::Out => SurfaceLinks::Out,
            Self::Caught(_) => SurfaceLinks::Caught,
        }
    }
}

/// Takes every link followed on a surface whose [`LinkFollowing`] is [`Caught`](LinkFollowing::Caught).
///
/// Two catchers are equal when they are the same one, cloned.
#[derive(Clone)]
pub struct LinkCatcher(Rc<dyn Fn(&FollowedLink)>);

impl LinkCatcher {
    /// A catcher handing each link followed to `catch`.
    pub fn new(catch: impl Fn(&FollowedLink) + 'static) -> Self {
        Self(Rc::new(catch))
    }

    pub(crate) fn catch(&self, link: &FollowedLink) {
        (self.0)(link);
    }
}

impl PartialEq for LinkCatcher {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for LinkCatcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LinkCatcher(..)")
    }
}

/// A link followed on a surface that catches its links: where it pointed, and how it was asked to go there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowedLink {
    /// Where the link pointed.
    pub destination: Destination,
    /// How the link was asked to open.
    pub opening: LinkOpening,
}

reactive_core::surface_local! {
    /// The active surface's link following.
    slot LINKS: LinkFollowing = LinkFollowing::Out;
    access with_links, with_links_ref;
    context SurfaceLinksContext;
}

pub(crate) fn set_surface_links(links: LinkFollowing) {
    with_links(|held| *held = links);
}

pub(crate) fn surface_links() -> LinkFollowing {
    with_links_ref(LinkFollowing::clone)
}

//! [`Application`]: everything it takes to start an application, whoever starts it.

use platform_core::AppId;

use crate::{App, AppConfig, AppIdentity};

/// An application ready to be started: which one it is, what sets it up, the window it asks for and its root.
///
/// [`telar::app!`](macro@crate::app) declares one as the crate's `application()`, which its `run()` opens and a test hands to a [`Visitor`](https://docs.rs/telar/latest/telar/testing/struct.Visitor.html), so both start the same application: its theme, its languages and its fonts included. An [`App`] on its own is one that sets nothing up and asks for a default window.
pub struct Application<A> {
    identity: AppIdentity,
    start: Box<dyn FnOnce() -> (AppConfig, A)>,
}

impl<A: App> Application<A> {
    /// The application `identity` names, set up by `start`, which answers the window it asks for and its root. `start` runs once, on the thread the application is about to run on.
    pub fn new(identity: AppIdentity, start: impl FnOnce() -> (AppConfig, A) + 'static) -> Self {
        Self {
            identity,
            start: Box::new(start),
        }
    }

    /// Which application it is: the name it keeps its files and preferences under, and the id the system knows it by.
    pub fn identity(&self) -> &AppIdentity {
        &self.identity
    }

    /// Sets the application up, and answers the window it asks for and its root.
    pub fn start(self) -> (AppConfig, A) {
        (self.start)()
    }
}

impl<A: App> From<A> for Application<A> {
    fn from(app: A) -> Self {
        let identity = AppIdentity::new("application", AppId::for_package("application"));
        Self::new(identity, || (AppConfig::default(), app))
    }
}

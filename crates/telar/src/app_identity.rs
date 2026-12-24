//! [`AppIdentity`]: which application a runner starts.

use platform_core::AppId;

/// Which application a runner starts: the package's name, which its directories and stored preferences are kept under and an untitled window shows, and the id the system knows it by.
///
/// [`telar::identity!()`](crate::identity) answers the one the calling package's manifests declare, the same `cargo telar build` packages it under. [`new`](Self::new) names any other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppIdentity {
    name: String,
    id: AppId,
}

impl AppIdentity {
    /// The application kept under `name` and known to the system by `id`.
    pub fn new(name: impl Into<String>, id: AppId) -> Self {
        Self {
            name: name.into(),
            id,
        }
    }

    /// The name its directories and preferences are kept under.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The id its windows belong to unless they name another.
    pub fn id(&self) -> &AppId {
        &self.id
    }
}

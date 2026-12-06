use std::path::PathBuf;

/// Why text names no [`IconId`](crate::IconId).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconIdError {
    /// An id that is not `set:name` in Iconify's alphabet.
    Invalid {
        /// The text that is not an id.
        id: String,
        /// What the id has to look like instead.
        reason: &'static str,
    },
    /// A bare name, written without its set where no default set is configured to read it in.
    MissingSet {
        /// The bare name that was written.
        name: String,
    },
}

impl std::fmt::Display for IconIdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid { id, reason } => write!(f, "`{id}` is not an icon id: {reason}"),
            Self::MissingSet { name } => write!(
                f,
                "`{name}` names no icon set and no default set is configured: write it as `set:name`, like `mdi:{name}`"
            ),
        }
    }
}

impl std::error::Error for IconIdError {}

/// Why an icon could not be resolved. An icon a source simply does not have is not an error: every lookup answers `Ok(None)` for that, so a chain of sources can fall through to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconError {
    /// The id asked for names no icon.
    Id(IconIdError),
    /// A file a source reads that exists and could not be read or parsed.
    Read {
        /// The file that failed.
        path: PathBuf,
        /// The reason it failed.
        message: String,
    },
    /// A provider that failed to answer, or answered with something that is not an Iconify set.
    Fetch {
        /// The URL that failed.
        url: String,
        /// The reason it failed.
        message: String,
    },
}

impl From<IconIdError> for IconError {
    fn from(error: IconIdError) -> Self {
        Self::Id(error)
    }
}

impl std::fmt::Display for IconError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Id(error) => error.fmt(f),
            Self::Read { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Fetch { url, message } => write!(f, "{url}: {message}"),
        }
    }
}

impl std::error::Error for IconError {}

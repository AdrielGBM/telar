//! Where an application's config, cache and data live, resolved per platform.

use std::path::PathBuf;

/// Where an application's config, cache and data live. A backend installs one; app code asks it.
pub trait AppPathsProvider: Send + Sync {
    /// Where the user's settings are kept, or `None` when the platform has no such place.
    fn config_dir(&self) -> Option<PathBuf>;
    /// Where the application's persistent data is kept, or `None` when the platform has no such place.
    fn data_dir(&self) -> Option<PathBuf>;
    /// Where disposable files are kept, or `None` when the platform has no such place.
    fn cache_dir(&self) -> Option<PathBuf>;
    /// Whether what runs here may reach what the system keeps for the person beside its files, such as their keyring. `false` for a test, a preview and anything else that is not the application the person uses, whatever directories it has.
    fn reaches_system(&self) -> bool;

    /// Machine-written state the user never edits. Defaults to [`data_dir`](Self::data_dir), which is where it lives on every platform that does not separate the two.
    fn state_dir(&self) -> Option<PathBuf> {
        self.data_dir()
    }
    /// Session-scoped runtime files — a socket, a lock. `None` where the platform has no such place, which is the caller's cue to pick its own rather than be handed a directory that outlives the session.
    fn runtime_dir(&self) -> Option<PathBuf> {
        None
    }

    /// OS system-font directory to scan for fallback family resolution. `None` on platforms where the renderer's default font discovery suffices (desktop); the platform adapter overrides it where the OS keeps fonts in a fixed location (Android → `/system/fonts`).
    fn system_fonts_dir(&self) -> Option<PathBuf> {
        None
    }
    /// Sans-serif family names to try in priority order, OS/OEM-specific. Empty when default discovery suffices; the platform adapter overrides it (Android OEM font stacks).
    fn sans_serif_candidates(&self) -> Vec<String> {
        Vec::new()
    }
}

/// A provider that reports no directories at all and reaches nothing the system keeps, so nothing it is handed to touches what is the person's.
///
/// Public rather than test-only: a preview window, a headless rasterize and every integration test want the same answer, and each had written its own copy of these three `None`s.
pub struct NoPaths;

impl AppPathsProvider for NoPaths {
    fn config_dir(&self) -> Option<PathBuf> {
        None
    }

    fn data_dir(&self) -> Option<PathBuf> {
        None
    }

    fn cache_dir(&self) -> Option<PathBuf> {
        None
    }

    fn reaches_system(&self) -> bool {
        false
    }
}

#[cfg(test)]
#[path = "paths.test.rs"]
mod tests;

/// The directories the host operating system keeps for a user's applications.
///
/// Lives here rather than in a platform adapter because it is not one platform's answer: every backend that runs as an ordinary process — a windowed app, a terminal app, a tool — wants exactly these, and each having its own copy is one more place for them to drift apart.
#[cfg(feature = "system-paths")]
pub struct SystemPaths;

#[cfg(feature = "system-paths")]
impl AppPathsProvider for SystemPaths {
    fn config_dir(&self) -> Option<PathBuf> {
        dirs::config_dir()
    }

    fn data_dir(&self) -> Option<PathBuf> {
        dirs::data_dir()
    }

    fn cache_dir(&self) -> Option<PathBuf> {
        dirs::cache_dir()
    }

    fn reaches_system(&self) -> bool {
        true
    }

    fn state_dir(&self) -> Option<PathBuf> {
        dirs::state_dir().or_else(dirs::data_dir)
    }

    fn runtime_dir(&self) -> Option<PathBuf> {
        dirs::runtime_dir()
    }
}

/// The directories of [`SystemPaths`] for a run that shows previews: the tool keeps its own state there, and a component shown in it reaches nothing the system keeps for the person.
#[cfg(feature = "system-paths")]
pub struct PreviewPaths;

#[cfg(feature = "system-paths")]
impl AppPathsProvider for PreviewPaths {
    fn config_dir(&self) -> Option<PathBuf> {
        SystemPaths.config_dir()
    }

    fn data_dir(&self) -> Option<PathBuf> {
        SystemPaths.data_dir()
    }

    fn cache_dir(&self) -> Option<PathBuf> {
        SystemPaths.cache_dir()
    }

    fn reaches_system(&self) -> bool {
        false
    }

    fn state_dir(&self) -> Option<PathBuf> {
        SystemPaths.state_dir()
    }

    fn runtime_dir(&self) -> Option<PathBuf> {
        SystemPaths.runtime_dir()
    }
}

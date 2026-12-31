use std::path::{Path, PathBuf};

use telar_protocol::{workshop_channel_file, workshop_server_file};

/// Where the workshops `cargo telar preview` runs for one package can be reached: the window's channel and the page's server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkshopFiles {
    /// The file the window's channel is reached through.
    pub channel: PathBuf,
    /// The file holding the address the page's server answers at.
    pub server: PathBuf,
}

/// The files the workshops of the package at `package_dir` are reached through. `None` when its manifest names no package.
pub fn package_workshop_files(package_dir: &Path) -> Option<WorkshopFiles> {
    let manifest = crate::CargoManifest::read(package_dir)?;
    let package = manifest.package_name()?;
    let workspace_root =
        crate::find_workspace_root(package_dir).unwrap_or_else(|| package_dir.to_path_buf());
    Some(WorkshopFiles {
        channel: workshop_channel_file(&workspace_root, package),
        server: workshop_server_file(&workspace_root, package),
    })
}

#[cfg(test)]
#[path = "workshop.test.rs"]
mod tests;
